//! Exam Time Table parser (dashboard widget). Real structure captured
//! 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`): headers
//! exactly [Exam Date | Slot | CCode | Course | Semester |
//! Regular / Backlog], rows Sem III Regular. The menu also has
//! 'Exam Time Table' and 'Student Exam TimeTable' pages, but their
//! shape was NOT captured — this parser anchors only on the captured
//! dashboard headers and guesses nothing about those pages.
//!
//! Extraction is a generic HTML table walk anchored on the exact
//! header *text* above (normalised for case/punctuation only — no
//! synonym spellings: a `Date`/`Time`/`Course Code`/`Subject`/`Sem`/
//! `Exam Type` header is some other table, never this one). All six
//! columns must print; column order and extra columns (Sr. No.,
//! actions, …) do not matter. Rows after the header (until the table
//! ends or another header row appears) map by column position.
//! Exam Date, Slot, CCode and Regular / Backlog values are required;
//! Course/Semester cells may print blank (`None`, never invented).
//! A recognised header with zero data rows — or the ERP's
//! "No records to display" empty row — is a legitimately empty
//! schedule; a data row missing/blank in a required column is layout
//! drift and fails the whole page, never a partial schedule.
//!
//! When no exact exam header exists anywhere in the body, extraction
//! falls back to the MOCK fixture format (`data-mock-row="exam"` rows,
//! see `parsers::mod` docs) so the invented fixtures keep parsing; a
//! body with neither — e.g. the login page a session expiry returns —
//! fails as an unrecognised layout, never a silent empty schedule.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MockRow, PageBudget, mock_page_attr, mock_rows,
    parse_slot_range,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{ExamRegistrationKind, ExamScheduleData, ExamSlot};

pub const PAGE: &str = "exam_schedule";

/// Most cells materialised from one row. The exam grid prints six
/// columns; a row past this is some other widget's markup, and its
/// extra cells are dropped rather than retained (a required column
/// can only sit within the header's own width, which this bounds).
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_exam_schedule(html: &str, fetched_at_unix: u64) -> ErpResult<ExamScheduleData> {
    let mut budget = PageBudget::new();
    Ok(ExamScheduleData {
        // Page-level semester is only known from the mock fixture
        // attribute; the real widget prints Semester per row, and the
        // row value is never promoted/copied into the page field.
        // The attribute is read only on a mock body: on a real page
        // a stray `data-mock-semester` (a remark, hostile markup)
        // must not file the schedule under an invented term, and a
        // control-bearing value is never a term identity.
        semester: if html.contains("MOCK FIXTURE") {
            mock_page_attr(html, "semester").filter(|value| {
                !value.chars().any(char::is_control)
                    && value.chars().count() <= MAX_TERM_LABEL_CHARS
            })
        } else {
            None
        },
        exams: parse_exam_rows(PAGE, html, "exam", &mut budget)?,
        fetched_at_unix,
    })
}

/// Exam rows from one body (shared with the dashboard widget, whose
/// page carries this table among the other widgets). Real header-
/// anchored table first; mock rows only when no exam header exists.
/// `kind`/`budget` serve the mock fallback (the dashboard threads one
/// budget through every widget kind); real rows are capped by
/// [`MAX_ROWS`] and the body cap instead.
pub(crate) fn parse_exam_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<ExamSlot>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if let Some(exams) = parse_real_table(page, html)? {
        return Ok(exams);
    }
    let mut exams = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        exams.push(parse_mock_row(page, &row)?);
    }
    Ok(exams)
}

fn parse_mock_row(page: &str, row: &MockRow) -> ErpResult<ExamSlot> {
    let slot_label = row.require(page, "slot")?.to_string();
    let (start_min, end_min) = parse_slot_range(&slot_label);
    Ok(ExamSlot {
        date: row.require(page, "date")?.to_string(),
        slot_label,
        start_min,
        end_min,
        course_code: row.require_identity(page, "code")?.to_string(),
        course_name: row.opt_string("course"),
        semester: row.opt_string("semester"),
        // Regular/Backlog is a recon-verified column: absent is drift,
        // not an unknown kind. `Other` is for a printed label the app
        // does not recognise, never for a missing one (`Other("")`
        // would render as a blank kind and hide the drift).
        registration_kind: ExamRegistrationKind::parse(row.require(page, "regular-backlog")?),
    })
}

/// One table cell: rendered text (entities decoded, whitespace
/// collapsed), whether it was a `<th>`, and its clamped `colspan`.
struct Cell {
    text: String,
    header: bool,
    colspan: usize,
    rowspan: usize,
    /// Text exceeded the per-cell cap and was truncated; a truncated
    /// value must never be stored as if it were the printed one.
    oversized: bool,
}

/// Column positions of one recognised exam header.
struct ColumnMap {
    date: usize,
    slot: usize,
    code: usize,
    course: usize,
    semester: usize,
    kind: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Date,
    Slot,
    Code,
    Course,
    Semester,
    Kind,
}

/// Header text reduced to its alphanumeric core, lowercased, so
/// `Regular / Backlog` anchors regardless of spacing/case. Only the
/// six captured header texts map to columns — no synonyms.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn column_for(normalised: &str) -> Option<Column> {
    Some(match normalised {
        "examdate" => Column::Date,
        "slot" => Column::Slot,
        "ccode" => Column::Code,
        "course" => Column::Course,
        "semester" => Column::Semester,
        "regularbacklog" => Column::Kind,
        _ => return None,
    })
}

/// The exam column map for a candidate header row, or `None` when the
/// row does not print all six captured headers (Exam Date, Slot,
/// CCode, Course, Semester, Regular / Backlog) and so is not the
/// exam table's header. A row that
/// names them all but repeats a column is ambiguous — drift, not a
/// guess at which copy is real.
fn header_map(page: &str, cells: &[Cell]) -> Option<ErpResult<ColumnMap>> {
    let mut found: [Vec<usize>; 6] = Default::default();
    for (index, (cell, first)) in expand(cells).iter().enumerate() {
        if !first {
            continue;
        }
        if let Some(column) = column_for(&normalise_header(&cell.text)) {
            let slot = match column {
                Column::Date => 0,
                Column::Slot => 1,
                Column::Code => 2,
                Column::Course => 3,
                Column::Semester => 4,
                Column::Kind => 5,
            };
            if let Some(positions) = found.get_mut(slot) {
                positions.push(index);
            }
        }
    }
    let required = [0, 1, 2, 3, 4, 5];
    if required
        .iter()
        .any(|slot| found.get(*slot).is_none_or(Vec::is_empty))
    {
        return None;
    }
    if found.iter().any(|positions| positions.len() > 1) {
        return Some(Err(ErpError::layout(
            page,
            "exam table header repeats a column — refusing to guess which copy is real",
        )));
    }
    let at = |slot: usize| {
        found
            .get(slot)
            .and_then(|positions| positions.first().copied())
    };
    Some(Ok(ColumnMap {
        date: at(0)?,
        slot: at(1)?,
        code: at(2)?,
        course: at(3)?,
        semester: at(4)?,
        kind: at(5)?,
    }))
}

/// Cells expanded to column positions by `colspan` (a spanned cell
/// occupies each column it covers), bounded so a hostile span cannot
/// multiply retained text without limit.
/// Each cell paired with whether it is the first column it
/// occupies: a spanned value counts once, under its first column —
/// repeating it would let one merged cell satisfy several required
/// columns (date = slot = code = kind) at once.
fn expand(cells: &[Cell]) -> Vec<(&Cell, bool)> {
    let mut expanded = Vec::new();
    for cell in cells {
        for span in 0..cell.colspan.clamp(1, MAX_COLSPAN) {
            if expanded.len() >= MAX_CELLS_PER_ROW * 2 {
                return expanded;
            }
            expanded.push((cell, span == 0));
        }
    }
    expanded
}

/// Streaming state over the body's rows: outside the exam table until
/// its header row anchors it, collecting data rows until the table
/// ends or a different all-`<th>` header row starts another widget.
struct ExamTable<'a> {
    page: &'a str,
    map: Option<ColumnMap>,
    found_header: bool,
    exams: Vec<ExamSlot>,
}

impl ExamTable<'_> {
    fn on_table_end(&mut self) {
        self.map = None;
    }

    fn on_row(&mut self, cells: &[Cell]) -> ErpResult<()> {
        if cells.iter().all(|cell| cell.text.is_empty()) {
            return Ok(());
        }
        // The empty-grid row ("No records to display" spanning the
        // table) is an empty schedule, not an exam dated that.
        if self.map.is_some()
            && cells.len() == 1
            && cells.first().is_some_and(|cell| is_no_records(&cell.text))
        {
            return Ok(());
        }
        if (self.map.is_some() || header_map(self.page, cells).is_some())
            && cells.iter().any(|cell| cell.rowspan != 1)
        {
            return Err(ErpError::layout(
                self.page,
                "exam table carries a rowspan cell — columns would shift",
            ));
        }
        match header_map(self.page, cells) {
            Some(map) => {
                self.map = Some(map?);
                self.found_header = true;
                return Ok(());
            }
            None if self.map.is_none() => return Ok(()),
            None if cells.iter().all(|cell| cell.header) => {
                // Another widget's header inside the same table
                // markup: the exam table is over.
                self.map = None;
                return Ok(());
            }
            None => {}
        }
        let Some(map) = &self.map else {
            return Ok(());
        };
        if self.exams.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                self.page,
                format!("more than {MAX_ROWS} exam rows on one page — refusing unbounded parse"),
            ));
        }
        let expanded = expand(cells);
        let required = |index: usize, column: &str| -> ErpResult<&str> {
            let cell = expanded
                .get(index)
                .and_then(|(cell, first)| first.then_some(*cell))
                .filter(|cell| !cell.text.is_empty());
            match cell {
                Some(cell) if cell.oversized => Err(ErpError::layout(
                    self.page,
                    format!("exam table {column} cell exceeds parser size cap"),
                )),
                Some(cell) if cell.text.chars().any(char::is_control) => Err(ErpError::layout(
                    self.page,
                    format!("exam table {column} cell contains control characters"),
                )),
                Some(cell) => Ok(cell.text.as_str()),
                None => Err(ErpError::layout(
                    self.page,
                    format!("exam table row missing {column} cell"),
                )),
            }
        };
        let optional = |index: Option<usize>, column: &str| -> ErpResult<Option<String>> {
            match index.and_then(|index| {
                expanded
                    .get(index)
                    .and_then(|(cell, first)| first.then_some(*cell))
            }) {
                Some(cell) if cell.oversized && !cell.text.is_empty() => Err(ErpError::layout(
                    self.page,
                    format!("exam table {column} cell exceeds parser size cap"),
                )),
                Some(cell) if cell.text.chars().any(char::is_control) => Err(ErpError::layout(
                    self.page,
                    format!("exam table {column} cell contains control characters"),
                )),
                Some(cell) if !cell.text.is_empty() => Ok(Some(cell.text.clone())),
                _ => Ok(None),
            }
        };
        let slot_label = required(map.slot, "Slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        self.exams.push(ExamSlot {
            // Date text verbatim (trimmed/collapsed only): the parser
            // derives no calendar truth and reformats nothing.
            date: required(map.date, "Exam Date")?.to_string(),
            slot_label,
            start_min,
            end_min,
            course_code: required(map.code, "CCode")?.to_string(),
            course_name: optional(Some(map.course), "Course")?,
            semester: optional(Some(map.semester), "Semester")?,
            registration_kind: ExamRegistrationKind::parse(required(
                map.kind,
                "Regular / Backlog",
            )?),
        });
        Ok(())
    }
}

/// The ERP's exact empty-state wording (22 Dec 2026 capture).
fn is_no_records(text: &str) -> bool {
    normalise_header(text) == "norecordstodisplay"
}

/// Walk the body's table rows in document order, feeding each to
/// [`ExamTable`]. `Ok(None)` when no exam header exists anywhere —
/// the caller then tries the mock format. Comments and raw-text
/// elements (script/style/textarea/title) are text, never rows: a
/// commented-out or scripted table must not invent exams.
fn parse_real_table(page: &str, html: &str) -> ErpResult<Option<Vec<ExamSlot>>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = ExamTable {
        page,
        map: None,
        found_header: false,
        exams: Vec::new(),
    };
    let mut row: Option<Vec<Cell>> = None;
    let mut cell: Option<CellBuilder> = None;
    let mut elem_stack: Vec<(String, bool)> = Vec::new();
    let mut hidden_depth = 0usize;
    let mut index = 0;
    while index < bytes.len() {
        if bytes.get(index) != Some(&b'<') {
            let end = lower
                .get(index..)
                .and_then(|tail| tail.find('<'))
                .map_or(bytes.len(), |offset| index + offset);
            if hidden_depth == 0
                && let (Some(builder), Some(text)) = (&mut cell, html.get(index..end))
            {
                builder.push_text(text);
            }
            index = end;
            continue;
        }
        if lower
            .get(index..)
            .is_some_and(|tail| tail.starts_with("<!--"))
        {
            // Unterminated comment swallows the rest, as in HTML.
            let Some(end) = lower.get(index + 4..).and_then(|tail| tail.find("-->")) else {
                break;
            };
            index += 4 + end + 3;
            continue;
        }
        let Some(tag_end) = tag_end(bytes, index) else {
            break;
        };
        let inner = html.get(index + 1..tag_end).unwrap_or_default();
        let (closing, name) = tag_name(inner);
        if !closing
            && matches!(
                name.as_str(),
                "script" | "style" | "textarea" | "title" | "template" | "noscript"
            )
        {
            // Raw-text content is text until its closing tag; resume
            // at that tag so the loop consumes it as a plain close.
            let needle = format!("</{name}");
            match lower.get(tag_end..).and_then(|tail| tail.find(&needle)) {
                Some(offset) => index = tag_end + offset,
                None => break,
            }
            continue;
        }
        const VOID: [&str; 14] = [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ];
        if closing {
            let was_hidden = hidden_depth > 0;
            if let Some(position) = elem_stack.iter().rposition(|(tag, _)| *tag == name) {
                hidden_depth -= elem_stack
                    .get(position..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|(_, hidden)| *hidden)
                    .count();
                elem_stack.truncate(position);
            }
            if was_hidden {
                index = tag_end + 1;
                continue;
            }
        } else {
            let self_hidden = is_hidden_inner(inner);
            if hidden_depth > 0 || self_hidden {
                if !VOID.contains(&name.as_str()) {
                    if elem_stack.len() >= 512 {
                        return Err(ErpError::layout(
                            PAGE,
                            "element nesting exceeds parser cap",
                        ));
                    }
                    elem_stack.push((name.clone(), self_hidden));
                    if self_hidden {
                        hidden_depth += 1;
                    }
                }
                index = tag_end + 1;
                continue;
            }
            if !VOID.contains(&name.as_str()) {
                if elem_stack.len() >= 512 {
                    return Err(ErpError::layout(
                        PAGE,
                        "element nesting exceeds parser cap",
                    ));
                }
                elem_stack.push((name.clone(), false));
            }
        }
        match (closing, name.as_str()) {
            (false, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                row = Some(Vec::new());
            }
            (true, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
            }
            (false, "td" | "th") => {
                if row.is_none() {
                    row = Some(Vec::new());
                }
                finish_cell(&mut row, &mut cell);
                cell = Some(CellBuilder {
                    text: String::new(),
                    header: name == "th",
                    colspan: parse_colspan(inner),
                    rowspan: parse_rowspan(inner),
                    oversized: false,
                });
            }
            (true, "td" | "th") => finish_cell(&mut row, &mut cell),
            (true, "table") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                table.on_table_end();
            }
            (false, "br" | "div" | "p" | "li") => {
                if let Some(builder) = &mut cell {
                    builder.push_text(" ");
                }
            }
            _ => {}
        }
        index = tag_end + 1;
    }
    finish_cell(&mut row, &mut cell);
    finish_row(&mut table, &mut row)?;
    Ok(table.found_header.then_some(table.exams))
}

struct CellBuilder {
    text: String,
    header: bool,
    colspan: usize,
    rowspan: usize,
    oversized: bool,
}

impl CellBuilder {
    fn push_text(&mut self, raw: &str) {
        if self.oversized {
            return;
        }
        if self.text.len() + raw.len() > MAX_ATTR_VALUE_BYTES {
            self.oversized = true;
            return;
        }
        self.text.push_str(&decode_entities(raw));
    }

    fn finish(self) -> Cell {
        Cell {
            // Rendered text: whitespace runs (including the spaces
            // block tags contributed) collapse to single spaces.
            text: self.text.split_whitespace().collect::<Vec<_>>().join(" "),
            header: self.header,
            colspan: self.colspan,
            rowspan: self.rowspan,
            oversized: self.oversized,
        }
    }
}

fn finish_cell(row: &mut Option<Vec<Cell>>, cell: &mut Option<CellBuilder>) {
    if let Some(builder) = cell.take() {
        let cells = row.get_or_insert_with(Vec::new);
        if cells.len() < MAX_CELLS_PER_ROW {
            cells.push(builder.finish());
        }
    }
}

fn finish_row(table: &mut ExamTable<'_>, row: &mut Option<Vec<Cell>>) -> ErpResult<()> {
    if let Some(cells) = row.take() {
        table.on_row(&cells)?;
    }
    Ok(())
}

/// Offset of the `>` closing the tag starting at `start`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in bytes.get(start..)?.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// `(is_closing, lowercased name)` for a tag's inner text. A stray
/// `<` in text yields an empty name and is ignored by the caller.
fn tag_name(inner: &str) -> (bool, String) {
    let inner = inner.trim_start();
    let (closing, rest) = match inner.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, inner),
    };
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    (closing, name)
}

/// One span attribute from a cell tag: `None` absent, `Some(1..)`
/// as printed, `Some(usize::MAX)` present-but-malformed. The name
/// must sit at an attribute boundary, not inside another name
/// (`data-colspan`) or a quoted value (`title="colspan=9"`).
fn parse_span(inner: &str, attr_name: &str) -> Option<usize> {
    let lower = inner.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    let rest = loop {
        let Some(rel) = lower.get(from..).and_then(|tail| tail.find(attr_name)) else {
            return None;
        };
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after = lower
            .get(pos + attr_name.len()..)
            .unwrap_or_default()
            .trim_start();
        let in_quotes = {
            let mut quote: Option<u8> = None;
            for byte in bytes.get(..pos).unwrap_or_default() {
                match quote {
                    Some(open) if *byte == open => quote = None,
                    Some(_) => {}
                    None if matches!(byte, b'"' | b'\'') => quote = Some(*byte),
                    None => {}
                }
            }
            quote.is_some()
        };
        if before_ok && !in_quotes && after.starts_with('=') {
            break after;
        }
        from = pos + attr_name.len();
    };
    let rest = rest.strip_prefix('=')?;
    let digits: String = rest
        .trim_start()
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    Some(
        digits
            .parse::<usize>()
            .ok()
            .filter(|span| *span > 0)
            .unwrap_or(usize::MAX),
    )
}

fn parse_colspan(inner: &str) -> usize {
    // Malformed colspan is 1; the width checks catch the drift.
    parse_span(inner, "colspan")
        .filter(|span| *span != usize::MAX)
        .unwrap_or(1)
}

fn parse_rowspan(inner: &str) -> usize {
    // Malformed rowspan is spanned, never silently one row.
    parse_span(inner, "rowspan").unwrap_or(1)
}

/// `hidden` attribute / inline hiding style / hiding class.
fn is_hidden_inner(inner: &str) -> bool {
    let lower = inner.to_ascii_lowercase();
    let squashed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    let bytes = lower.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        match quote {
            Some(open) if bytes.get(index) == Some(&open) => quote = None,
            Some(_) => {}
            None if matches!(bytes.get(index), Some(b'"' | b'\'')) => {
                quote = bytes.get(index).copied();
            }
            None => {
                if lower.get(index..index + 6) == Some("hidden")
                    && (index == 0
                        || bytes
                            .get(index - 1)
                            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/'))
                    && bytes.get(index + 6).is_none_or(|b| {
                        b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>')
                    })
                {
                    return true;
                }
            }
        }
        index += 1;
    }
    lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .any(|token| matches!(token, "d-none" | "sr-only" | "visually-hidden"))
}

/// Decode the entities a rendered cell can carry, exactly once
/// (`&amp;lt;` stays the literal text `&lt;`). Unknown entities are
/// kept verbatim rather than dropped.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let decoded = tail
            .get(1..)
            .and_then(|after| {
                after
                    .find(';')
                    .filter(|end| *end <= 10)
                    .map(|end| (after, end))
            })
            .and_then(|(after, end)| {
                let entity = after.get(..end)?;
                let ch = match entity {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => {
                        let code = entity.strip_prefix('#')?;
                        let value = match code.strip_prefix(['x', 'X']) {
                            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                            None => code.parse().ok()?,
                        };
                        char::from_u32(value)?
                    }
                };
                Some((ch, end + 2))
            });
        match decoded {
            Some((ch, consumed)) => {
                out.push(ch);
                rest = tail.get(consumed..).unwrap_or_default();
            }
            None => {
                out.push('&');
                rest = tail.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ExamRegistrationKind;

    #[test]
    fn real_table_anchors_on_header_text_not_layout() {
        let html = "<div class=\"widget\"><table><thead><tr><th>Sr. No.</th>\
                    <th>Regular / Backlog</th><th>CCode</th><th>Slot</th>\
                    <th>Course</th><th>Semester</th><th>Exam Date</th></tr></thead><tbody>\
                    <tr><td>1</td><td>Backlog</td><td>EXM201</td>\
                    <td>Slot 2</td><td>Invented DS</td><td>III</td><td>03-May-2027</td></tr></tbody></table></div>";
        let data = parse_exam_schedule(html, 0).expect("real table parses");
        assert_eq!(data.exams.len(), 1);
        assert_eq!(data.exams[0].course_code, "EXM201");
        assert_eq!(data.exams[0].date, "03-May-2027");
        assert_eq!(
            data.exams[0].registration_kind,
            ExamRegistrationKind::Backlog
        );
        assert_eq!(data.exams[0].course_name.as_deref(), Some("Invented DS"));
        assert_eq!(data.exams[0].semester.as_deref(), Some("III"));
        assert_eq!(data.semester, None);
    }

    #[test]
    fn missing_regular_backlog_is_drift_not_other_empty() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
                    data-slot=\"10:00-13:00\" data-code=\"MOCK301\"></tr>";
        assert!(parse_exam_schedule(html, 0).is_err());
        // A printed but unrecognised label is still kept verbatim.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
                    data-slot=\"10:00-13:00\" data-code=\"MOCK301\" \
                    data-regular-backlog=\"Improvement\"></tr>";
        let data = parse_exam_schedule(html, 0).expect("unknown kind parses");
        assert_eq!(
            data.exams[0].registration_kind,
            ExamRegistrationKind::Other("Improvement".to_string())
        );
    }
    #[test]
    fn spanned_cell_does_not_satisfy_every_column() {
        let html = "<table><tr><th>Exam Date</th><th>Slot</th><th>CCode</th>                    <th>Course</th><th>Semester</th><th>Regular / Backlog</th></tr>                    <tr><td colspan=\"6\">03-May-2027</td></tr></table>";
        assert!(parse_exam_schedule(html, 0).is_err());
        // Template rows are never rendered exams.
        let html = "<template><table><tr><th>Exam Date</th><th>Slot</th>                    <th>CCode</th><th>Course</th><th>Semester</th>                    <th>Regular / Backlog</th></tr></table></template>";
        assert!(parse_exam_schedule(html, 0).is_err());
    }
}
