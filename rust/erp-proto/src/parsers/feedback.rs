//! Student Feedback Form table parser (Academic menu, read side;
//! submitting feedback is a write action, never done here). Columns
//! are unverified beyond a status column, so rows are generic
//! label/value pairs keyed by the printed header text, with `Status`
//! lifted out when a header names it (absent/blank/conflicting status
//! is `None`, never invented).
//!
//! Extraction is a generic HTML table walk anchored on header *text*
//! (the real page HTML was not captured at recon, so no class/id/
//! layout is assumed): a header row naming a feedback/status column
//! alongside a course/subject/faculty column — or a course column
//! alongside a faculty column — opens the feedback table, and the
//! rows after it (until the table ends, another widget's header row
//! appears, or a second anchored table starts, e.g. theory/lab grids)
//! are records mapped by column position, so column order and extra
//! columns do not matter. A header ending in `Status` (`Feedback
//! Status`, `Submission Status`) is stored under the canonical label
//! `Status` so the typed lift in [`crate::types::RecordRow`] applies;
//! every other header is kept verbatim. Blank and `Action` columns
//! are dropped — they carry the submit affordance, and no href, form
//! control value or hidden field (viewstate/session tokens included)
//! is ever stored: only rendered cell text, a `<select>`'s selected
//! option and `<textarea>` text. A recognised header with zero data
//! rows (or only a "no records" row) is a legitimately empty list; a
//! body with no anchored header — e.g. the login page a session
//! expiry returns — is a layout error, never a silent empty. Bodies
//! carrying the mock marker still parse through the mock fixture
//! format (fallback for the fixture suite; see `parsers::mod` docs).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget, has_mock_marker,
    mock_record_rows,
};
use crate::types::{FeedbackData, LabelValue, RecordRow};

pub const PAGE: &str = "feedback";

/// Most cells materialised from one row. A feedback grid prints a
/// handful of columns; a wider row is some other widget's markup.
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_feedback(html: &str, fetched_at_unix: u64) -> ErpResult<FeedbackData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if has_mock_marker(html) {
        let mut budget = PageBudget::new();
        return Ok(FeedbackData {
            rows: mock_record_rows(PAGE, html, "feedback-row", &mut budget)?,
            fetched_at_unix,
        });
    }
    Ok(FeedbackData {
        rows: parse_real_table(html)?,
        fetched_at_unix,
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

/// Header text reduced to its alphanumeric core, lowercased:
/// `Feedback Status`, `feedback-status` and `FEEDBACKSTATUS` all
/// anchor the same column.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The stored column labels for a candidate header row (one per
/// expanded column position, empty for a dropped blank/`Action`/
/// spanned-repeat column), or `None` when the row does not anchor a
/// feedback table. Columns are unverified, so the anchor is the
/// shape a feedback listing must have, not an exact column list: a
/// feedback or status column beside a course/subject/faculty column,
/// or a course column beside a faculty column (status then simply
/// stays `None`). A lone `Status` or lone `Feedback` header is some
/// other widget, not this table.
fn header_labels(cells: &[Cell]) -> Option<Vec<String>> {
    let expanded = expand(cells);
    let normalised: Vec<String> = expanded
        .iter()
        .map(|(cell, first)| {
            if *first {
                normalise_header(&cell.text)
            } else {
                String::new()
            }
        })
        .collect();
    let labelled = normalised.iter().filter(|h| !h.is_empty()).count();
    // Anchor words must head or tail a header (`Faculty Name`,
    // `Name of Faculty`), never merely occur inside it: a data cell
    // like `Mock Faculty Two` beside a `Give Feedback` link must not
    // re-anchor the table it sits in.
    let any = |needle: &str| {
        normalised
            .iter()
            .any(|h| h.starts_with(needle) || h.ends_with(needle))
    };
    let has_feedback = any("feedback");
    let has_status = normalised.iter().any(|h| h.ends_with("status"));
    let has_course = any("course") || any("subject");
    let has_faculty = any("faculty") || any("teacher");
    let anchored = labelled >= 2
        && ((has_feedback && (has_status || has_course || has_faculty))
            || (has_status && (has_course || has_faculty))
            || (has_course && has_faculty));
    if !anchored {
        return None;
    }
    Some(
        expanded
            .iter()
            .zip(&normalised)
            .map(|((cell, first), norm)| {
                if !first || norm.is_empty() || matches!(norm.as_str(), "action" | "actions") {
                    // Blank/action/spanned-repeat column: the submit
                    // affordance lives here; never stored.
                    String::new()
                } else if norm.ends_with("status") {
                    // Canonical label so `RecordRow` lifts it; the
                    // printed qualifier (`Feedback`, `Submission`)
                    // is the one header word not kept verbatim.
                    "Status".to_string()
                } else {
                    cell.text.clone()
                }
            })
            .collect(),
    )
}

/// Cells expanded to column positions by `colspan`, each paired with
/// whether it is the first position its cell occupies (a spanned
/// value is stored once, under its first column). Bounded so a
/// hostile span cannot multiply retained text without limit.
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

/// Streaming state over the body's rows: outside the feedback table
/// until an anchored header row opens it, collecting records until
/// the table ends or another header row takes over.
struct FeedbackTable {
    /// Stored labels of the current anchored header, per position.
    labels: Option<Vec<String>>,
    /// Printed header texts of that row, to recognise a repeat.
    header_texts: Vec<String>,
    found_header: bool,
    rows: Vec<RecordRow>,
    fields: usize,
}

impl FeedbackTable {
    fn on_table_end(&mut self) {
        self.labels = None;
        self.header_texts.clear();
    }

    fn on_row(&mut self, cells: &[Cell]) -> ErpResult<()> {
        if cells.iter().all(|cell| cell.text.is_empty()) {
            return Ok(());
        }
        // Inside an anchored table only an all-`<th>` row may open a
        // new grid; a `<td>` data row whose values happen to name a
        // faculty/feedback is a record, never a header. (A `<td>`
        // header still anchors when no table is open, e.g. after the
        // previous grid's `</table>`.)
        let may_anchor = self.labels.is_none() || cells.iter().all(|cell| cell.header);
        if (self.labels.is_some() || (may_anchor && header_labels(cells).is_some()))
            && cells.iter().any(|cell| cell.rowspan != 1)
        {
            return Err(ErpError::layout(
                PAGE,
                "feedback table carries a rowspan cell — columns would shift",
            ));
        }
        if may_anchor && let Some(labels) = header_labels(cells) {
            // An anchored header opens (or re-opens, for a second
            // grid) the feedback table. An oversized header cell
            // cannot anchor reliably: its truncated text might be
            // naming a different column than it appears to.
            if cells.iter().any(|cell| cell.oversized) {
                return Err(ErpError::layout(
                    PAGE,
                    "feedback table header cell exceeds parser size cap",
                ));
            }
            self.header_texts = expand(cells)
                .iter()
                .map(|(cell, _)| cell.text.clone())
                .collect();
            self.labels = Some(labels);
            self.found_header = true;
            return Ok(());
        }
        let Some(labels) = &self.labels else {
            return Ok(());
        };
        // The empty-grid row ("No records found" spanning the table)
        // is an empty list, not a record about nobody.
        if cells.len() == 1 && cells.first().is_some_and(|cell| is_no_records(&cell.text)) {
            return Ok(());
        }
        // Any other single-cell row under a multi-column header is a
        // full-width message row ("Session expired"), not a record
        // whose first column happens to span the table.
        if cells.len() == 1 && labels.len() > 1 {
            return Err(ErpError::layout(
                PAGE,
                "feedback table message row is not a record",
            ));
        }
        let expanded = expand(cells);
        // A repeated header row (paged grids re-print it) is not a
        // record whose course is called "Course".
        if expanded.len() == self.header_texts.len()
            && expanded
                .iter()
                .zip(&self.header_texts)
                .all(|((cell, _), header)| &cell.text == header)
        {
            return Ok(());
        }
        if cells.iter().all(|cell| cell.header) {
            // Another widget's header inside the same table markup:
            // the feedback table is over.
            self.on_table_end();
            return Ok(());
        }
        if expanded.len() != labels.len() {
            // A non-blank row that does not span the header's width
            // is column drift (or a message/pager row this parser
            // does not recognise); guessing its columns could file a
            // status under the wrong course, so fail loudly.
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "feedback table row has {} cells, header has {}",
                    expanded.len(),
                    labels.len()
                ),
            ));
        }
        if self.rows.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_ROWS} feedback rows on one page — refusing unbounded parse"
                ),
            ));
        }
        let mut fields = Vec::new();
        for ((cell, first), label) in expanded.iter().zip(labels.iter()) {
            if !first || label.is_empty() {
                continue;
            }
            if cell.oversized {
                return Err(ErpError::layout(
                    PAGE,
                    "feedback table cell exceeds parser size cap",
                ));
            }
            if cell.text.chars().any(char::is_control) {
                return Err(ErpError::layout(
                    PAGE,
                    "feedback table cell contains control characters",
                ));
            }
            self.fields += 1;
            if self.fields > MAX_TOTAL_FIELDS {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "more than {MAX_TOTAL_FIELDS} generic fields on one page — refusing unbounded parse"
                    ),
                ));
            }
            fields.push(LabelValue {
                label: label.clone(),
                value: cell.text.clone(),
            });
        }
        // Labels with every value blank are a blank card, not a
        // record — the same rule the mock path applies.
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "feedback table row has no data in any labelled column",
            ));
        }
        self.rows.push(RecordRow::new(fields));
        Ok(())
    }
}

fn is_no_records(text: &str) -> bool {
    // Exact empty-state phrasing only. A prefix/contains match
    // also swallows message rows that are not empty at all
    // (`Notice: record submitted`, `No feedback submitted yet`)
    // and would silently empty the list instead of drifting.
    let normalised = normalise_header(text);
    matches!(
        normalised.as_str(),
        "norecord"
            | "norecords"
            | "norecordfound"
            | "norecordsfound"
            | "norecordtodisplay"
            | "norecordstodisplay"
            | "nodata"
            | "nodatafound"
            | "nodatatodisplay"
            | "nofeedback"
            | "nofeedbackform"
            | "nofeedbackforms"
            | "recordnotfound"
            | "recordsnotfound"
    )
}

/// Walk the body's table rows in document order, feeding each to
/// [`FeedbackTable`]. Comments and raw-text elements (script/style/
/// title) are text, never rows: a commented-out or scripted table
/// must not invent feedback records. No anchored header anywhere is
/// a layout error, never a silent empty list.
fn parse_real_table(html: &str) -> ErpResult<Vec<RecordRow>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = FeedbackTable {
        labels: None,
        header_texts: Vec::new(),
        found_header: false,
        rows: Vec::new(),
        fields: 0,
    };
    let mut row: Option<Vec<Cell>> = None;
    let mut cell: Option<CellBuilder> = None;
    // Inside a `<select>`, only the selected option's text is the
    // rendered value; the unselected choices are not data.
    let mut in_select = false;
    let mut option_selected = false;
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
                && (!in_select || option_selected)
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
                "script" | "style" | "title" | "template" | "noscript"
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
        if !closing && name == "textarea" {
            // Rendered remarks text is cell data; its content is raw
            // text, so markup inside it is never rows. The control's
            // name/id attributes are not stored.
            let needle = "</textarea";
            match lower.get(tag_end..).and_then(|tail| tail.find(needle)) {
                Some(offset) => {
                    if hidden_depth == 0
                        && !is_hidden_inner(inner)
                        && let (Some(builder), Some(text)) =
                            (&mut cell, html.get(tag_end + 1..tag_end + offset))
                    {
                        builder.push_text(" ");
                        builder.push_text(text);
                        builder.push_text(" ");
                    }
                    index = tag_end + offset;
                }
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
                        return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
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
                    return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
                }
                elem_stack.push((name.clone(), false));
            }
        }
        match (closing, name.as_str()) {
            (false, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                row = Some(Vec::new());
                in_select = false;
                option_selected = false;
            }
            (true, "tr") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                in_select = false;
                option_selected = false;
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
                in_select = false;
                option_selected = false;
            }
            (true, "td" | "th") => {
                finish_cell(&mut row, &mut cell);
                in_select = false;
                option_selected = false;
            }
            (true, "table") => {
                finish_cell(&mut row, &mut cell);
                finish_row(&mut table, &mut row)?;
                table.on_table_end();
                in_select = false;
                option_selected = false;
            }
            (false, "select") => {
                in_select = true;
                option_selected = false;
            }
            (true, "select") => {
                in_select = false;
                option_selected = false;
            }
            (false, "option") => {
                option_selected = in_select && has_attribute(inner, "selected");
                if option_selected && let Some(builder) = &mut cell {
                    builder.push_text(" ");
                }
            }
            (true, "option") => option_selected = false,
            (false, "br" | "div" | "p" | "li") => {
                if let Some(builder) = &mut cell {
                    builder.push_text(" ");
                }
            }
            // `input` (hidden viewstate, radios, submit buttons) and
            // every other tag contribute no stored text: attribute
            // values are never cell data, so no token, href or
            // control value can reach the cache.
            _ => {}
        }
        index = tag_end + 1;
    }
    finish_cell(&mut row, &mut cell);
    finish_row(&mut table, &mut row)?;
    if table.found_header {
        Ok(table.rows)
    } else {
        Err(ErpError::layout(
            PAGE,
            "no feedback table header (feedback/status beside course/subject/faculty) found",
        ))
    }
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

fn finish_row(table: &mut FeedbackTable, row: &mut Option<Vec<Cell>>) -> ErpResult<()> {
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
        let rel = lower.get(from..).and_then(|tail| tail.find(attr_name))?;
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

/// True when `name` appears as an attribute name in a tag's inner
/// text, not inside another name or a quoted value's spelling
/// (`class="unselected"` does not select an option, and
/// `data-selected` is not `selected`). Case-insensitive, as HTML
/// attribute names are.
fn has_attribute(inner: &str, name: &str) -> bool {
    let lower = inner.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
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
                let at_name = lower
                    .get(index..index + name.len())
                    .is_some_and(|word| word == name);
                let before_ok = index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
                let after_ok = bytes
                    .get(index + name.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
                if at_name && before_ok && after_ok {
                    return true;
                }
            }
        }
        index += 1;
    }
    false
}

/// `hidden` attribute / inline hiding style / hiding class.
fn is_hidden_inner(inner: &str) -> bool {
    let lower = inner.to_ascii_lowercase();
    let squashed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    if has_attribute(&lower, "hidden") {
        return true;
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
