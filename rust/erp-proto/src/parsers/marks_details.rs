//! Marks Details tab parser. The tab was empty in the recon session and
//! its schema is unverified, so rows are generic label/value and an empty
//! list is legitimate.
//!
//! Extraction is a generic HTML table walk anchored on header *text*
//! (the real page HTML was not captured at recon, so no class/id/layout
//! is assumed): a row naming both a subject-grain column (Subject /
//! Course / Paper / Assessment / Component / Exam / Test) and a
//! marks-grain column (Marks / Obtained / Score / Grade / Percentage /
//! SGPA / CGPA / Points / %) opens the marks table, and every column of
//! that header — known or not, in printed order — becomes a field label
//! carried verbatim, so no column, total or grade scheme is invented
//! and none is dropped. `Total`/`Result` alone never anchor: an
//! attendance grid (Course + Total) or a pass/fail list must not be
//! filed as marks; a schema printing only those fails loudly instead.
//! A recognised header with zero data rows (or a spanning "no records"
//! row) is a legitimately empty tab; a blank/malformed data row under
//! an anchored header is layout drift and fails the whole page, never
//! a silent empty record and never a partial list. Semester/session
//! are not printed as labels this parser can trust on the real tab, so
//! they stay `None` there — never invented from a heading or selector.
//!
//! When no marks header exists anywhere in the body, extraction falls
//! back to the MOCK fixture format (`data-mock-row="marks-details-row"`,
//! see `parsers::mod` docs) so the invented fixtures keep parsing; a
//! body with neither — e.g. the login page a session expiry returns —
//! fails as an unrecognised layout, never a silent empty list. The
//! mock path keeps its contract: semester/session are optional term
//! identity (absent/blank/conflicting reads as `None`, never invented,
//! never first-wins; present-but-malformed is drift), and a `Status`
//! field is lifted only when present and unambiguous (the field itself
//! always stays in `fields`, on both paths, via `RecordRow::new`).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget, mock_page_attr,
    mock_record_rows,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{LabelValue, MarksDetailsData, RecordRow};

pub const PAGE: &str = "marks_details";

/// Most cells materialised from one real table row (a marks grid
/// prints a handful of columns); a wider anchored header/data row is
/// drift, because generic fields may not silently drop columns.
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

/// Session/semester are term identity, not display text: this page is
/// term-scoped, and `TermKey::new` refuses control characters and
/// labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the page under an identity no
/// later fetch may use and pour raw controls into logs via `Debug`.
/// Absent stays `None` (never invented); present-but-malformed is
/// drift. The value itself is never echoed in the error.
fn checked_term_label(field: &str, value: Option<String>) -> ErpResult<Option<String>> {
    if let Some(label) = &value {
        if label.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                format!("{field} identity contains control characters"),
            ));
        }
        if label.chars().count() > MAX_TERM_LABEL_CHARS {
            return Err(ErpError::layout(
                PAGE,
                format!("{field} identity exceeds {MAX_TERM_LABEL_CHARS} characters"),
            ));
        }
    }
    Ok(value)
}

pub fn parse_marks_details(html: &str, fetched_at_unix: u64) -> ErpResult<MarksDetailsData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    // Real header-anchored table first; the mock format is only the
    // fallback for bodies with no marks header anywhere (fixtures).
    // An anchored-but-drifted real table errors above and never falls
    // back, so mock rows can never mask real layout drift.
    if let Some(rows) = parse_real_table(html)? {
        return Ok(MarksDetailsData {
            // Not printed as trustworthy labels on the real tab; the
            // caller knows which term it fetched. Never invented.
            semester: None,
            session: None,
            rows,
            fetched_at_unix,
        });
    }
    let mut budget = PageBudget::new();
    // Rows first: the recognised-layout check runs before any term
    // label is trusted, so an unrecognised body fails as drift even
    // when it carries plausible semester/session attributes.
    let rows = mock_record_rows(PAGE, html, "marks-details-row", &mut budget)?;
    Ok(MarksDetailsData {
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        rows,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real HTML table extraction (generic header anchor, no HTML parser dep).
// ---------------------------------------------------------------------------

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

/// One `<tr>`: its cells, and whether more cells were dropped at
/// [`MAX_CELLS_PER_ROW`] (only judged if the row turns out to be the
/// anchored header or one of its data rows).
struct Row {
    cells: Vec<Cell>,
    overflow: bool,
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

/// Header text normalised for anchor matching: lowercase ASCII
/// alphanumerics and single spaces (`Subject Code`, `Marks
/// Obtained`, …). Labels themselves are stored verbatim; only the
/// anchor test sees this form.
fn normalise_header(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// A subject-grain column: what the marks are *for*.
fn is_subject_column(normalised: &str) -> bool {
    // Token matching: "paperwork"/"examination" are not columns.
    normalised.split(' ').any(|token| {
        matches!(
            token,
            "subject"
                | "subjects"
                | "course"
                | "courses"
                | "paper"
                | "papers"
                | "assessment"
                | "assessments"
                | "component"
                | "components"
                | "exam"
                | "exams"
                | "test"
                | "tests"
        )
    })
}

/// A marks-grain column: the marks themselves. `Remarks` is not
/// `Marks`, and `Total`/`Result` alone never count (see module docs).
fn is_marks_column(raw: &str, normalised: &str) -> bool {
    if raw.trim() == "%" {
        return true;
    }
    // Token matching: "upgraded"/"remarks"/"scorecard" are not
    // marks columns.
    normalised.split(' ').any(|token| {
        matches!(
            token,
            "marks"
                | "mark"
                | "obtained"
                | "score"
                | "scores"
                | "grade"
                | "grades"
                | "percentage"
                | "percent"
                | "sgpa"
                | "cgpa"
                | "point"
                | "points"
        )
    })
}

/// The field labels of a candidate header row, or `None` when the row
/// does not name both a subject-grain and a marks-grain column (in
/// distinct cells) and so is not the marks table's header. An
/// anchor-shaped header with a blank/oversized/overflowed column is
/// ambiguous — drift, not a guess at a label for that column.
fn header_labels(row: &Row) -> Option<ErpResult<Vec<String>>> {
    let expanded = expand(&row.cells);
    if expanded.len() < 2 {
        return None;
    }
    let normalised: Vec<String> = expanded
        .iter()
        .map(|cell| normalise_header(&cell.text))
        .collect();
    // Both grains must appear, in distinct cells: one cell naming
    // both ("Subject Marks") is one column, not a table.
    let anchored = normalised.iter().enumerate().any(|(subject, h)| {
        is_subject_column(h)
            && expanded
                .iter()
                .zip(&normalised)
                .enumerate()
                .any(|(marks, (cell, h))| marks != subject && is_marks_column(&cell.text, h))
    });
    if !anchored {
        return None;
    }
    if row.overflow {
        return Some(Err(ErpError::layout(
            PAGE,
            format!(
                "marks table header exceeds {MAX_CELLS_PER_ROW} cells — refusing unbounded parse"
            ),
        )));
    }
    if expanded.iter().any(|cell| cell.oversized) {
        return Some(Err(ErpError::layout(
            PAGE,
            "marks table header cell exceeds parser size cap",
        )));
    }
    if expanded.iter().any(|cell| cell.text.is_empty()) {
        return Some(Err(ErpError::layout(
            PAGE,
            "marks table header has a blank column label — refusing to invent one",
        )));
    }
    if expanded
        .iter()
        .any(|cell| cell.text.chars().any(char::is_control))
    {
        return Some(Err(ErpError::layout(
            PAGE,
            "marks table header label contains control characters",
        )));
    }
    Some(Ok(expanded.iter().map(|cell| cell.text.clone()).collect()))
}

fn is_no_records(text: &str) -> bool {
    // Exact empty-grid phrases only, singular and plural spelled
    // out: a prefix match on "no record" rejects the ERP's own
    // "No records found" (the rest is "s found") while accepting
    // shapes no grid prints, and the subject-first wording
    // ("Marks not available") is not a prefix of anything. A
    // longer printed message ("No marks will be awarded for…")
    // is not an empty tab and stays drift.
    matches!(
        normalise_header(text).as_str(),
        "no record"
            | "no records"
            | "no record found"
            | "no records found"
            | "no record to display"
            | "no records to display"
            | "no record available"
            | "no records available"
            | "record not found"
            | "records not found"
            | "no data"
            | "no data found"
            | "no data to display"
            | "no data available"
            | "data not available"
            | "no marks"
            | "no marks found"
            | "no marks to display"
            | "no marks available"
            | "marks not available"
            | "no result"
            | "no results"
            | "no result found"
            | "no results found"
            | "no result to display"
            | "no results to display"
            | "no result available"
            | "no results available"
            | "result not available"
            | "results not available"
            | "not found"
            | "not available"
    )
}

/// Streaming state over the body's rows: outside the marks table
/// until its header row anchors it, collecting generic rows until
/// the table ends or another all-`<th>` header row starts a
/// different widget/section.
#[derive(Default)]
struct MarksTable {
    labels: Option<Vec<String>>,
    anchored_depth: usize,
    found_header: bool,
    rows: Vec<RecordRow>,
    total_fields: usize,
}

impl MarksTable {
    fn on_table_end(&mut self, depth: usize) {
        if self.labels.is_some() && depth < self.anchored_depth {
            self.labels = None;
        }
    }

    fn on_row(&mut self, row: &Row, depth: usize) -> ErpResult<()> {
        if row.cells.is_empty() {
            return Ok(()); // spacer `<tr></tr>`, in or out of the table
        }
        let anchored_here = self.labels.is_some() && depth == self.anchored_depth;
        if !anchored_here {
            // Outside the anchored table (or nested inside one of
            // its cells): only a marks header concerns us. A second
            // anchored table after the first ends appends its rows —
            // generic fields keep each section's own labels.
            if self.labels.is_none()
                && let Some(labels) = header_labels(row)
            {
                self.labels = Some(labels?);
                self.anchored_depth = depth;
                self.found_header = true;
            }
            return Ok(());
        }
        // Borrowed, never cloned per row: cloning up to 128 labels
        // for each of 10k rows was pure allocation DoS surface.
        let labels_len = self.labels.as_ref().map_or(0, Vec::len);
        // The empty-grid row ("No records found" spanning the table)
        // is an empty tab, not a record saying so.
        if row.cells.len() == 1
            && row
                .cells
                .first()
                .is_some_and(|cell| is_no_records(&cell.text))
        {
            return Ok(());
        }
        let expanded = expand(&row.cells);
        // A repeated header (long tables) restates the labels; it is
        // not a record whose subject is "Subject".
        if expanded.len() == labels_len
            && self.labels.as_ref().is_some_and(|labels| {
                expanded
                    .iter()
                    .zip(labels)
                    .all(|(cell, label)| cell.text == *label)
            })
        {
            return Ok(());
        }
        if row.cells.iter().all(|cell| cell.header) {
            // Another header inside the same table markup: a new
            // marks section re-anchors with its own labels, anything
            // else ends the marks table.
            match header_labels(row) {
                Some(new_labels) => self.labels = Some(new_labels?),
                None => self.labels = None,
            }
            return Ok(());
        }
        // A data row. Generic fields are the only copy of this tab's
        // columns, so every malformation is loud drift, never a
        // dropped column, blank card or partial list.
        if row.overflow {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "marks table row exceeds {MAX_CELLS_PER_ROW} cells — refusing unbounded parse"
                ),
            ));
        }
        if row.cells.len() == 1 {
            return Err(ErpError::layout(
                PAGE,
                "marks table has a single-cell row that is not a no-records row",
            ));
        }
        if expanded.len() != labels_len {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "marks table row has {} cells, header has {}",
                    expanded.len(),
                    labels_len
                ),
            ));
        }
        if expanded.iter().any(|cell| cell.oversized) {
            return Err(ErpError::layout(
                PAGE,
                "marks table cell exceeds parser size cap",
            ));
        }
        if expanded.iter().all(|cell| cell.text.is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "marks table row is blank — drift, not an empty record",
            ));
        }
        if expanded
            .iter()
            .any(|cell| cell.text.chars().any(char::is_control))
        {
            return Err(ErpError::layout(
                PAGE,
                "marks table cell contains control characters",
            ));
        }
        if self.rows.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} marks rows on one page — refusing unbounded parse"),
            ));
        }
        if self.total_fields + labels_len > MAX_TOTAL_FIELDS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_TOTAL_FIELDS} generic fields on one page — refusing unbounded parse"
                ),
            ));
        }
        self.total_fields += labels_len;
        // Every printed column, verbatim: marks-looking values are
        // never parsed, coerced, totalled or normalised.
        let fields = self
            .labels
            .as_deref()
            .unwrap_or_default()
            .iter()
            .zip(&expanded)
            .map(|(label, cell)| LabelValue {
                label: label.clone(),
                value: cell.text.clone(),
            })
            .collect();
        self.rows.push(RecordRow::new(fields));
        Ok(())
    }
}

/// Walk the body's table rows in document order, feeding each to
/// [`MarksTable`]. `Ok(None)` when no marks header exists anywhere —
/// the caller then tries the mock format. Comments and raw-text
/// elements (script/style/textarea/title) are text, never rows: a
/// commented-out or scripted table must not invent marks.
fn parse_real_table(html: &str) -> ErpResult<Option<Vec<RecordRow>>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = MarksTable::default();
    let mut row: Option<Row> = None;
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
            (true, "table") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
                depth = depth.saturating_sub(1);
                table.on_table_end(depth);
            }
            (false, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
                row = Some(Row {
                    cells: Vec::new(),
                    overflow: false,
                });
            }
            (true, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row, depth)?;
            }
            (false, "td" | "th") => {
                if row.is_none() {
                    row = Some(Row {
                        cells: Vec::new(),
                        overflow: false,
                    });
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
    Ok(table.found_header.then_some(table.rows))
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

fn finish_cell(row: &mut Option<Row>, cell: &mut Option<CellBuilder>) {
    if let Some(builder) = cell.take() {
        let row = row.get_or_insert_with(|| Row {
            cells: Vec::new(),
            overflow: false,
        });
        if row.cells.len() < MAX_CELLS_PER_ROW {
            row.cells.push(builder.finish());
        } else {
            row.overflow = true;
        }
    }
}

fn finish_row(table: &mut MarksTable, row: &mut Option<Row>, depth: usize) -> ErpResult<()> {
    if let Some(row) = row.take() {
        table.on_row(&row, depth)?;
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
