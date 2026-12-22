//! Holiday Details parser (dashboard widget). Real structure
//! captured 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`):
//! the widget prints NO table — just the heading "Holiday Details"
//! and the empty-state text "No records to display". The non-empty
//! shape was not captured (no holidays were listed), so no header
//! set is claimed as real for it.
//!
//! Empty state is heading-scoped: "No records to display" counts as
//! an empty holiday list only inside the Holiday Details widget —
//! after its visible heading and before the next widget heading.
//! The same text under another widget (the dashboard's Notifications
//! widget prints it too) is never read as holidays. A body with no
//! Holiday Details heading, no holiday table and no mock marker is
//! unrecognised layout, never a silent empty list.
//!
//! If a table does print (non-empty state, shape uncaptured), the
//! walk anchors only on the literal `Holiday` + `Date` headers
//! (`Day` optional) — guessed synonyms (`Occasion`, `Festival`,
//! `Title`, `Weekday`, …) are pruned, so a notices `Title | Date`
//! table never anchors here. Rows map by column position; a row
//! missing/blank in a required column is drift and fails the whole
//! page. `day` is optional: absent/blank is `None`, never derived
//! from the date. Labels verbatim; order/duplicates preserved.
//!
//! Mock fixture format (`data-mock-row="holiday"`) remains the
//! fallback for marked bodies, after a real table (real wins).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_rows,
};
use crate::types::{Holiday, HolidaysData};

pub const PAGE: &str = "holidays";

/// Most cells materialised from one row. The holiday grid prints a
/// handful of columns; a row past this is some other widget's markup,
/// and its extra cells are dropped rather than retained (a required
/// column can only sit within the header's own width, which this
/// bounds).
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_holidays(html: &str, fetched_at_unix: u64) -> ErpResult<HolidaysData> {
    let mut budget = PageBudget::new();
    Ok(HolidaysData {
        holidays: parse_holiday_rows(PAGE, html, "holiday", &mut budget)?,
        fetched_at_unix,
    })
}

/// Holiday rows from one body (shared with the dashboard widget,
/// whose page carries this table among the other widgets). Real
/// header-anchored table first; mock rows only when no holiday
/// header exists. `kind`/`budget` serve the mock fallback (the
/// dashboard threads one budget through every widget kind); real
/// rows are capped by [`MAX_ROWS`] and the body cap instead.
pub(crate) fn parse_holiday_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<Holiday>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if let Some(holidays) = parse_real_table(page, html)? {
        return Ok(holidays);
    }
    // Captured real empty state: heading-scoped "No records to
    // display", no table. Mock-marked bodies keep the mock path.
    if !crate::parsers::mock_html::has_mock_marker(html) && holiday_empty_state(html) {
        return Ok(Vec::new());
    }
    let mut holidays = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        holidays.push(Holiday {
            title: row.require(page, "title")?.to_string(),
            date: row.require(page, "date")?.to_string(),
            day: row.opt_string("day"),
        });
    }
    Ok(holidays)
}

/// One table cell: rendered text (entities decoded, whitespace
/// collapsed), whether it was a `<th>`, and its clamped `colspan`.
struct Cell {
    text: String,
    header: bool,
    colspan: usize,
    /// Text exceeded the per-cell cap and was truncated; a truncated
    /// value must never be stored as if it were the printed one.
    oversized: bool,
}

/// Column positions of one recognised holiday header.
struct ColumnMap {
    title: usize,
    date: usize,
    day: Option<usize>,
    width: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Title,
    Date,
    Day,
}

/// Header text reduced to its alphanumeric core, lowercased. Only
/// the literal `Holiday`/`Date`/`Day` headers map — no synonyms.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn column_for(normalised: &str) -> Option<Column> {
    Some(match normalised {
        "holiday" => Column::Title,
        "date" => Column::Date,
        "day" => Column::Day,
        _ => return None,
    })
}

/// The holiday column map for a candidate header row, or `None`
/// when the row does not print both literal headers (`Holiday` and
/// `Date`; `Day` optional) and so is not the holiday table's
/// header. A row that names them but repeats a column is ambiguous
/// — drift, not a guess at which copy is real.
fn header_map(page: &str, cells: &[Cell]) -> Option<ErpResult<ColumnMap>> {
    let mut titles: Vec<usize> = Vec::new();
    let mut dates: Vec<usize> = Vec::new();
    let mut days: Vec<usize> = Vec::new();
    for (index, cell) in expand(cells).iter().enumerate() {
        match column_for(&normalise_header(&cell.text)) {
            Some(Column::Title) => titles.push(index),
            Some(Column::Date) => dates.push(index),
            Some(Column::Day) => days.push(index),
            None => {}
        }
    }
    if titles.is_empty() || dates.is_empty() {
        return None;
    }
    if expand(cells).iter().any(|cell| cell.oversized) {
        return Some(Err(ErpError::layout(
            page,
            "holiday table header cell exceeds parser size cap",
        )));
    }
    if titles.len() > 1 || dates.len() > 1 || days.len() > 1 {
        return Some(Err(ErpError::layout(
            page,
            "holiday table header repeats a column — refusing to guess which copy is real",
        )));
    }
    Some(Ok(ColumnMap {
        title: *titles.first()?,
        date: *dates.first()?,
        day: days.first().copied(),
        width: expand(cells).len(),
    }))
}

/// Cells expanded to column positions by `colspan` (a spanned cell
/// occupies each column it covers), bounded so a hostile span cannot
/// multiply retained text without limit.
fn expand(cells: &[Cell]) -> Vec<&Cell> {
    let mut expanded = Vec::new();
    for cell in cells {
        for _ in 0..cell.colspan.clamp(1, MAX_COLSPAN) {
            if expanded.len() >= MAX_CELLS_PER_ROW * 2 {
                return expanded;
            }
            expanded.push(cell);
        }
    }
    expanded
}

/// Streaming state over the body's rows: outside the holiday table
/// until its header row anchors it, collecting data rows until the
/// table ends or a different all-`<th>` header row starts another
/// widget.
struct HolidayTable<'a> {
    page: &'a str,
    map: Option<ColumnMap>,
    anchored_depth: usize,
    done: bool,
    found_header: bool,
    holidays: Vec<Holiday>,
}

impl HolidayTable<'_> {
    fn on_table_end(&mut self, depth: usize) {
        // Only the anchored table's own close ends it (a nested
        // table must not), and only the first anchored table is
        // read — a second widget must not append duplicates.
        if self.map.is_some() && depth < self.anchored_depth {
            self.map = None;
            self.done = true;
        }
    }

    fn on_row(&mut self, cells: &[Cell], depth: usize) -> ErpResult<()> {
        if self.done || (self.map.is_some() && depth != self.anchored_depth) {
            return Ok(());
        }
        if cells.iter().all(|cell| cell.text.is_empty()) {
            // A blank-looking row carrying the overflow sentinel is
            // a wide row whose cells were dropped, not a spacer.
            if self.map.is_some() && cells.iter().any(|cell| cell.oversized) {
                return Err(ErpError::layout(
                    self.page,
                    "holiday table cell exceeds parser size cap",
                ));
            }
            return Ok(());
        }
        // The empty-grid row ("No records to display" spanning the
        // table) is an empty list, not a holiday titled that.
        if self.map.is_some()
            && cells.len() == 1
            && cells.first().is_some_and(|cell| is_no_records(&cell.text))
        {
            return Ok(());
        }
        match header_map(self.page, cells) {
            Some(map) => {
                self.map = Some(map?);
                self.anchored_depth = depth;
                self.found_header = true;
                return Ok(());
            }
            None if self.map.is_none() => return Ok(()),
            None if cells.iter().all(|cell| cell.header) => {
                // Another widget's header inside the same table
                // markup: the holiday table is over.
                self.map = None;
                self.done = true;
                return Ok(());
            }
            None => {}
        }
        let Some(map) = &self.map else {
            return Ok(());
        };
        if self.holidays.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                self.page,
                format!("more than {MAX_ROWS} holiday rows on one page — refusing unbounded parse"),
            ));
        }
        if cells.iter().any(|cell| cell.oversized) {
            return Err(ErpError::layout(
                self.page,
                "holiday table cell exceeds parser size cap",
            ));
        }
        let expanded = expand(cells);
        // A non-blank cell past the header's width has no column to
        // ride under; dropping it would silently lose data.
        if expanded
            .iter()
            .skip(map.width)
            .any(|cell| !cell.text.is_empty() || cell.oversized)
        {
            return Err(ErpError::layout(
                self.page,
                "holiday table row has cells past the header's width",
            ));
        }
        let required = |index: usize, column: &str| -> ErpResult<&str> {
            let cell = expanded
                .get(index)
                .copied()
                .filter(|cell| !cell.text.is_empty());
            match cell {
                Some(cell) if cell.oversized => Err(ErpError::layout(
                    self.page,
                    format!("holiday table {column} cell exceeds parser size cap"),
                )),
                Some(cell) if cell.text.chars().any(char::is_control) => Err(ErpError::layout(
                    self.page,
                    format!("holiday table {column} cell contains control characters"),
                )),
                Some(cell) => Ok(cell.text.as_str()),
                None => Err(ErpError::layout(
                    self.page,
                    format!("holiday table row missing {column} cell"),
                )),
            }
        };
        let day = match map.day.and_then(|index| expanded.get(index).copied()) {
            Some(cell) if cell.oversized => {
                return Err(ErpError::layout(
                    self.page,
                    "holiday table Day cell exceeds parser size cap",
                ));
            }
            Some(cell) if cell.text.chars().any(char::is_control) => {
                return Err(ErpError::layout(
                    self.page,
                    "holiday table Day cell contains control characters",
                ));
            }
            // Absent or blank day is `None`, never derived from the
            // date and never corrected against it.
            Some(cell) if !cell.text.is_empty() => Some(cell.text.clone()),
            _ => None,
        };
        self.holidays.push(Holiday {
            title: required(map.title, "Holiday")?.to_string(),
            // Date text verbatim (trimmed/collapsed only): the
            // parser derives no calendar truth and reformats nothing.
            date: required(map.date, "Date")?.to_string(),
            day,
        });
        Ok(())
    }
}

/// The ERP's exact empty-state wording (22 Dec 2026 capture).
fn is_no_records(text: &str) -> bool {
    normalise_header(text) == "norecordstodisplay"
}

/// Other dashboard widget headings (22 Dec 2026 order): one of these
/// after the Holiday Details heading ends its scope, so another
/// widget's "No records to display" is never read as holidays.
const OTHER_WIDGET_HEADINGS: &[&str] = &[
    "institute details",
    "assignments",
    "announcement",
    "notifications",
    "today's time table",
    "class time table",
    "attendance",
    "exam time table",
    "placement details",
    "notice/news",
];

/// How far after the heading its empty-state text may sit. Heading
/// and body are adjacent in a widget; further away is another
/// widget's text.
const MAX_HEADING_TO_EMPTY_BYTES: usize = 4_096;

/// True when the Holiday Details widget prints its captured empty
/// state: visible "Holiday Details" heading, then visible
/// "No records to display" before any other widget heading (and
/// before any table — a printed table is the non-empty shape,
/// handled by the table walk, never this empty state).
fn holiday_empty_state(html: &str) -> bool {
    // Script/comment/textarea text is not a printed heading or
    // empty state: judge only the visible body.
    let cleaned = strip_raw_and_comments(html);
    let html = cleaned.as_str();
    let lower = html.to_ascii_lowercase();
    for (pos, len) in visible_label_positions(html, &lower, "holiday details") {
        let scope_start = pos + len;
        let mut window_end = (scope_start + MAX_HEADING_TO_EMPTY_BYTES).min(html.len());
        while window_end > scope_start && !html.is_char_boundary(window_end) {
            window_end -= 1;
        }
        let Some(window) = lower.get(scope_start..window_end) else {
            continue;
        };
        // Scope ends at the next other-widget heading.
        let mut scope_end = window.len();
        for heading in OTHER_WIDGET_HEADINGS {
            let mut from = 0;
            while let Some(hit) = window.get(from..).and_then(|tail| tail.find(heading)) {
                let at = from + hit;
                if is_visible_label(html, scope_start + at, heading.len()) {
                    scope_end = scope_end.min(at);
                    break;
                }
                from = at + heading.len();
            }
        }
        let Some(scope) = window.get(..scope_end) else {
            continue;
        };
        let Some(at) = scope.find("no records to display") else {
            continue;
        };
        // A table anywhere in the widget scope means a printed
        // (non-empty) shape this empty state must not mask, even
        // when the empty text prints before it.
        if scope.contains("<table") {
            continue;
        }
        if is_visible_label(html, scope_start + at, "no records to display".len()) {
            return true;
        }
    }
    false
}

/// Body with comments and raw-text elements removed (delimited
/// closes only: `</scriptx>` is still script text).
fn strip_raw_and_comments(scope: &str) -> String {
    let lower = scope.to_ascii_lowercase();
    let mut out = String::with_capacity(scope.len());
    let mut index = 0;
    while index < scope.len() {
        let tail = lower.get(index..).unwrap_or_default();
        let raw_name = ["script", "style", "textarea", "title"]
            .iter()
            .copied()
            .find(|name| {
                tail.starts_with(&format!("<{name}"))
                    && tail
                        .get(name.len() + 1..)
                        .is_none_or(|rest| rest.starts_with([' ', '\t', '\n', '\r', '/', '>']))
            });
        if tail.starts_with("<!--") || raw_name.is_some() {
            let end = if tail.starts_with("<!--") {
                comment_end(&lower, index)
            } else {
                raw_text_close(&lower, raw_name.unwrap_or_default(), index).map(|close| {
                    lower
                        .get(close..)
                        .unwrap_or_default()
                        .find('>')
                        .map_or(scope.len(), |gt| close + gt + 1)
                })
            };
            match end {
                Some(end) => {
                    out.push(' ');
                    index = end;
                    continue;
                }
                None => break, // unterminated raw text/comment swallows the rest
            }
        }
        let ch_len = scope
            .get(index..)
            .unwrap_or_default()
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        out.push_str(scope.get(index..index + ch_len).unwrap_or_default());
        index += ch_len;
    }
    out
}

/// Byte offsets/lengths of a label printed as visible text.
fn visible_label_positions(html: &str, lower: &str, label: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(hit) = lower.get(from..).and_then(|tail| tail.find(label)) {
        let pos = from + hit;
        if is_visible_label(html, pos, label.len()) {
            found.push((pos, label.len()));
        }
        from = pos + label.len();
    }
    found
}

/// True when the match is printed text, not an attribute value or a
/// substring of a longer word: a tag closes before it and a tag (or
/// a heading colon) follows it.
fn is_visible_label(html: &str, pos: usize, len: usize) -> bool {
    let before_ok = html
        .get(..pos)
        .is_some_and(|head| head.trim_end().ends_with('>'));
    let after_ok = html.get(pos + len..).is_some_and(|tail| {
        let tail = tail.trim_start();
        tail.starts_with('<') || tail.starts_with(':')
    });
    before_ok && after_ok
}

/// Walk the body's table rows in document order, feeding each to
/// [`HolidayTable`]. `Ok(None)` when no holiday header exists
/// anywhere — the caller then tries the mock format. Comments and
/// raw-text elements (script/style/textarea/title) are text, never
/// rows: a commented-out or scripted table must not invent holidays.
fn parse_real_table(page: &str, html: &str) -> ErpResult<Option<Vec<Holiday>>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = HolidayTable {
        page,
        map: None,
        anchored_depth: 0,
        done: false,
        found_header: false,
        holidays: Vec::new(),
    };
    let mut row: Option<Vec<Cell>> = None;
    let mut cell: Option<CellBuilder> = None;
    let mut depth = 0usize;
    let mut index = 0;
    while index < bytes.len() {
        if bytes.get(index) != Some(&b'<') {
            let end = lower
                .get(index..)
                .and_then(|tail| tail.find('<'))
                .map_or(bytes.len(), |offset| index + offset);
            if let (Some(builder), Some(text)) = (&mut cell, html.get(index..end)) {
                builder.push_text(text);
            }
            index = end;
            continue;
        }
        if lower
            .get(index..)
            .is_some_and(|tail| tail.starts_with("<!--"))
        {
            // Unterminated comment swallows the rest, as in HTML;
            // abrupt (`<!-->`) and bang (`--!>`) closes end it.
            let Some(end) = comment_end(&lower, index) else {
                break;
            };
            index = end;
            continue;
        }
        let Some(tag_end) = tag_end(bytes, index) else {
            break;
        };
        let inner = html.get(index + 1..tag_end).unwrap_or_default();
        let (closing, name) = tag_name(inner);
        if !closing && matches!(name.as_str(), "script" | "style" | "textarea" | "title") {
            // Raw-text content is text until its closing tag; resume
            // at that tag so the loop consumes it as a plain close.
            match raw_text_close(&lower, &name, tag_end) {
                Some(close) => index = close,
                None => break,
            }
            continue;
        }
        match (closing, name.as_str()) {
            (false, "table") => depth += 1,
            (false, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
                row = Some(Vec::new());
            }
            (true, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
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
                    oversized: false,
                });
            }
            (true, "td" | "th") => finish_cell(&mut row, &mut cell),
            (true, "table") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
                depth = depth.saturating_sub(1);
                table.on_table_end(depth);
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
    finish_row(&mut table, &mut row, depth)?;
    Ok(table.found_header.then_some(table.holidays))
}

/// Offset of a raw-text element's real closing tag at/after `from`:
/// `</scriptx>` is still script text, not the close — treating it
/// as one would expose the rest of the script as markup.
fn raw_text_close(lower: &str, name: &str, from: usize) -> Option<usize> {
    let needle = format!("</{name}");
    let mut search = from;
    loop {
        let close = search + lower.get(search..)?.find(&needle)?;
        let after = close + needle.len();
        if lower
            .get(after..)
            .is_none_or(|tail| tail.starts_with([' ', '\t', '\n', '\r', '/', '>']))
        {
            return Some(close);
        }
        search = after;
    }
}

/// Index just past a comment starting at `start` (`<!--`), honouring
/// the abrupt and incorrectly-closed forms; `None` when unterminated.
fn comment_end(lower: &str, start: usize) -> Option<usize> {
    let tail = lower.get(start + 4..)?;
    if tail.starts_with('>') {
        return Some(start + 5);
    }
    if tail.starts_with("->") {
        return Some(start + 6);
    }
    let plain = tail.find("-->").map(|pos| pos + 3);
    let bang = tail.find("--!>").map(|pos| pos + 4);
    match (plain, bang) {
        (Some(a), Some(b)) => Some(start + 4 + a.min(b)),
        (Some(a), None) => Some(start + 4 + a),
        (None, Some(b)) => Some(start + 4 + b),
        (None, None) => None,
    }
}

struct CellBuilder {
    text: String,
    header: bool,
    colspan: usize,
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
            oversized: self.oversized,
        }
    }
}

fn finish_cell(row: &mut Option<Vec<Cell>>, cell: &mut Option<CellBuilder>) {
    if let Some(builder) = cell.take() {
        let cells = row.get_or_insert_with(Vec::new);
        if cells.len() < MAX_CELLS_PER_ROW {
            cells.push(builder.finish());
        } else if !cells.iter().any(|cell| cell.oversized) {
            cells.push(Cell {
                text: String::new(),
                header: false,
                colspan: 1,
                oversized: true,
            });
        }
    }
}

fn finish_row(
    table: &mut HolidayTable,
    row: &mut Option<Vec<Cell>>,
    depth: usize,
) -> ErpResult<()> {
    if let Some(cells) = row.take() {
        table.on_row(&cells, depth)?;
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
            None if matches!(byte, b'"' | b'\'') => quote = Some(*byte),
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

/// `colspan` value from a cell tag's attributes, clamped by the
/// caller-side expansion; absent/malformed reads as 1.
fn parse_colspan(inner: &str) -> usize {
    let lower = inner.to_ascii_lowercase();
    // Attribute position only: `data-colspan=` is a different
    // attribute, and `title=" colspan=5"` is quoted text — either
    // would otherwise shift every column after this cell.
    let bytes = lower.as_bytes();
    let mut quote: Option<u8> = None;
    let mut pos = None;
    for (index, &byte) in bytes.iter().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if lower
                .get(index..)
                .unwrap_or_default()
                .starts_with("colspan")
                && (index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace())
                    || bytes.get(index - 1) == Some(&b'/')) =>
            {
                pos = Some(index);
                break;
            }
            None => {}
        }
    }
    let Some(pos) = pos else {
        return 1;
    };
    let rest = lower.get(pos + "colspan".len()..).unwrap_or_default();
    let rest = rest.trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return 1;
    };
    let digits: String = rest
        .trim_start()
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or(1)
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
