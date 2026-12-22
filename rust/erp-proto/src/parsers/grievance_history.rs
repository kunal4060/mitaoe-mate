//! Grievance Redressal history parser (Administration menu, read side;
//! filing a grievance is a write action, never parsed or submitted
//! here). Form+history exist (recon-verified); columns unverified
//! beyond status, so generic rows with status lifted out — a row
//! whose `Status` value is blank (or whose duplicate `Status`
//! columns conflict) gets `status: None`, never an invented one, and
//! every field stays in `fields`.
//!
//! Extraction is a generic HTML table walk anchored on header *text*
//! (the real page HTML was not captured at recon, so no class/id/
//! layout is assumed): a row naming a status column (`Status`,
//! `Grievance Status`, `Current Status`) plus at least one
//! grievance-ish companion column (Subject, Category, Description,
//! Submitted On, …) opens the history table, and the rows after it
//! — until the table ends or another all-`<th>` header row starts —
//! are history rows whose fields are the header labels verbatim
//! (the status column's label canonicalised to `Status`, so the
//! lift in [`RecordRow::new`] sees it under any spelling) paired
//! with the cell text by column position. Column order, extra
//! columns and columns recon never verified therefore ride along
//! untouched; a blank header cell (an actions column) keeps its
//! position but contributes no field. Only the first anchored table
//! is read, so a later widget cannot leak rows in.
//!
//! A recognised header with zero data rows (or only a spanning
//! "No records found" row) is a legitimately empty history — form
//! only, nothing filed yet. A data row that cannot be mapped
//! honestly — every value blank, a non-blank cell past the header's
//! width, a single spanning message cell, an oversized or
//! control-carrying cell — is layout drift and fails the whole page,
//! never a partial history and never an invented value.
//!
//! When no anchored header exists anywhere in the body, extraction
//! falls back to the MOCK fixture format
//! (`data-mock-row="grievance-row"` rows, see `parsers::mod` docs)
//! so the invented fixtures keep parsing; a body with neither —
//! e.g. the login page a session expiry returns — fails as an
//! unrecognised layout, never a silent empty history. A malformed
//! anchored table never falls back to mock rows: drift stays loud.
//!
//! [`RecordRow::new`]: crate::types::RecordRow::new

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MAX_TOTAL_FIELDS, PageBudget, mock_record_rows,
};
use crate::types::{GrievanceData, LabelValue, RecordRow};

pub const PAGE: &str = "grievance_history";

/// Most cells materialised from one row. A history grid prints a
/// handful of columns; a row past this is some other widget's
/// markup, and its extra cells are dropped rather than retained.
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_grievance_history(html: &str, fetched_at_unix: u64) -> ErpResult<GrievanceData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let history = match parse_real_table(html)? {
        Some(history) => history,
        None => {
            let mut budget = PageBudget::new();
            mock_record_rows(PAGE, html, "grievance-row", &mut budget)?
        }
    };
    Ok(GrievanceData {
        history,
        fetched_at_unix,
    })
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

/// Header text reduced to its alphanumeric core, lowercased:
/// `Submitted On`, `submitted-on` and `SUBMITTEDON` all anchor the
/// same column.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_status_header(normalised: &str) -> bool {
    matches!(normalised, "status" | "grievancestatus" | "currentstatus")
}

/// Companion columns that, beside a status column, mark a table as
/// the grievance history rather than some other status grid. The
/// list only anchors the table; every printed column is kept
/// verbatim whether or not it appears here.
fn is_companion_header(normalised: &str) -> bool {
    matches!(
        normalised,
        "subject"
            | "grievance"
            | "grievancesubject"
            | "grievancetitle"
            | "title"
            | "category"
            | "grievancecategory"
            | "grievancetype"
            | "type"
            | "description"
            | "grievancedescription"
            | "complaint"
            | "date"
            | "submittedon"
            | "submissiondate"
            | "grievancedate"
            | "createdon"
            | "remarks"
            | "remark"
            | "refno"
            | "referenceno"
            | "grievanceid"
            | "complaintid"
            | "department"
            | "against"
    )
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

/// The field labels for a candidate header row, or `None` when the
/// row does not anchor the history table (no status column, or no
/// grievance-ish companion beside it). Blank header cells keep
/// their position as `None`; the status column's label is
/// canonicalised to `Status` (see module docs).
fn header_labels(cells: &[Cell]) -> Option<Vec<Option<String>>> {
    let expanded = expand(cells);
    let normalised: Vec<String> = expanded
        .iter()
        .map(|cell| normalise_header(&cell.text))
        .collect();
    if !normalised.iter().any(|h| is_status_header(h))
        || !normalised.iter().any(|h| is_companion_header(h))
    {
        return None;
    }
    if expanded.iter().any(|cell| cell.oversized) {
        // A truncated header label must never anchor/store; no
        // anchor means the body fails loudly as unrecognised.
        return None;
    }
    Some(
        expanded
            .iter()
            .zip(&normalised)
            .map(|(cell, header)| {
                if cell.text.is_empty() {
                    None
                } else if is_status_header(header) {
                    Some("Status".to_string())
                } else {
                    Some(cell.text.clone())
                }
            })
            .collect(),
    )
}

/// Streaming state over the body's rows: outside the history table
/// until its header row anchors it, collecting data rows until the
/// table ends or a different all-`<th>` header row starts. Only the
/// first anchored table is read (`done` latches when it ends).
struct HistoryTable {
    labels: Option<Vec<Option<String>>>,
    anchored_depth: usize,
    found_header: bool,
    done: bool,
    history: Vec<RecordRow>,
    fields: usize,
}

impl HistoryTable {
    fn on_table_end(&mut self, depth: usize) {
        // Only the anchored table's own close ends it; a nested
        // table inside a cell must not latch `done`.
        if self.labels.is_some() && depth < self.anchored_depth {
            self.labels = None;
            self.done = true;
        }
    }

    fn on_row(&mut self, cells: &[Cell], depth: usize) -> ErpResult<()> {
        if self.done || cells.is_empty() {
            return Ok(());
        }
        if self.labels.is_some() && depth != self.anchored_depth {
            return Ok(()); // nested table's rows are not history rows
        }
        let Some(labels) = &self.labels else {
            if let Some(labels) = header_labels(cells) {
                self.labels = Some(labels);
                self.anchored_depth = depth;
                self.found_header = true;
            }
            return Ok(());
        };
        // The empty-grid row ("No records found" spanning the table)
        // is an empty history, not a grievance with that subject. A
        // different spanning message cannot be mapped to columns at
        // all — drift, never a silently skipped row.
        if let [cell] = cells
            && cell.colspan > 1
        {
            if cell.text.is_empty() || is_no_records(&cell.text) {
                return Ok(());
            }
            return Err(ErpError::layout(
                PAGE,
                "grievance history table has a spanning message row that is not an empty-grid row",
            ));
        }
        // A repeated header row among the data (long grids re-print
        // it) is the header again, not a grievance.
        if header_labels(cells).as_ref() == Some(labels) {
            return Ok(());
        }
        if cells.iter().all(|cell| cell.header) {
            // Another widget's header inside the same table markup:
            // the history table is over.
            self.labels = None;
            self.done = true;
            return Ok(());
        }
        if self.history.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "more than {MAX_ROWS} grievance rows on one page — refusing unbounded parse"
                ),
            ));
        }
        if cells.iter().any(|cell| cell.oversized) {
            return Err(ErpError::layout(
                PAGE,
                "grievance history cell exceeds parser size cap",
            ));
        }
        let expanded = expand(cells);
        // A non-blank cell past the header's width has no label to
        // ride under; dropping it would silently lose a column.
        if expanded
            .iter()
            .skip(labels.len())
            .any(|cell| !cell.text.is_empty() || cell.oversized)
        {
            return Err(ErpError::layout(
                PAGE,
                "grievance history row has cells past the header's width",
            ));
        }
        let mut fields = Vec::new();
        for (index, label) in labels.iter().enumerate() {
            let Some(label) = label else {
                continue;
            };
            // A row shorter than the header pads with blanks: the
            // trailing columns printed nothing, which is a value,
            // not drift — the all-blank check below judges the row.
            let value = match expanded.get(index) {
                Some(cell) if cell.oversized => {
                    return Err(ErpError::layout(
                        PAGE,
                        "grievance history cell exceeds parser size cap",
                    ));
                }
                Some(cell) if cell.text.chars().any(char::is_control) => {
                    return Err(ErpError::layout(
                        PAGE,
                        "grievance history cell contains control characters",
                    ));
                }
                Some(cell) => cell.text.clone(),
                None => String::new(),
            };
            // Page-total field cap, charged before allocating the
            // pair: the per-row cell cap alone lets 10k rows retain
            // multiples of the mock path's field budget.
            if self.fields >= MAX_TOTAL_FIELDS {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "more than {MAX_TOTAL_FIELDS} generic fields on one page — refusing unbounded parse"
                    ),
                ));
            }
            self.fields += 1;
            fields.push(LabelValue {
                label: label.clone(),
                value,
            });
        }
        // Labels with every value blank are a blank card, not a
        // record — the same drift the mock path refuses.
        if fields.iter().all(|field| field.value.is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "grievance history row has no values",
            ));
        }
        self.history.push(RecordRow::new(fields));
        Ok(())
    }
}

fn is_no_records(text: &str) -> bool {
    // Anchored at the start: "Notes: grievance rejected" and
    // "No, record of complaint…" are messages, not empty grids.
    let normalised = normalise_header(text);
    // Whole empty-grid phrases only: "No grievance will be
    // entertained after Friday" is a printed message (drift in a
    // spanning row), not an empty history.
    [
        "norecordstodisplay",
        "norecordsfound",
        "norecordfound",
        "nodatafound",
        "nodatadisplay",
        "nogrievancesfound",
        "nogrievancefound",
        "nocomplaintsfound",
        "nogrievancehistoryavailable",
        "nohistoryfound",
        "nohistoryavailable",
        "norecords",
        "nodata",
    ]
    .iter()
    .any(|phrase| normalised == *phrase)
}

/// Walk the body's table rows in document order, feeding each to
/// [`HistoryTable`]. `Ok(None)` when no anchored header exists
/// anywhere — the caller then tries the mock format. Comments and
/// raw-text elements (script/style/textarea/title) are text, never
/// rows: a commented-out or scripted table must not invent history.
fn parse_real_table(html: &str) -> ErpResult<Option<Vec<RecordRow>>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = HistoryTable {
        labels: None,
        anchored_depth: 0,
        found_header: false,
        done: false,
        history: Vec::new(),
        fields: 0,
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
            (false, "br" | "div" | "p" | "li" | "option") => {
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
    Ok(table.found_header.then_some(table.history))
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
            // Overflow sentinel: dropping wide-row cells silently
            // would lose columns; the oversized checks refuse it.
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
    table: &mut HistoryTable,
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
/// caller-side expansion; absent/malformed reads as 1. The name must
/// start at an attribute boundary, so `data-colspan` is not it.
fn parse_colspan(inner: &str) -> usize {
    let lower = inner.to_ascii_lowercase();
    // Attribute position only: `data-colspan=` is a different
    // attribute, and `title=" colspan=5"` is quoted text — either
    // would otherwise shift every column after this cell.
    let bytes = lower.as_bytes();
    let mut quote: Option<u8> = None;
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
                let rest = lower.get(index + "colspan".len()..).unwrap_or_default();
                let Some(rest) = rest.trim_start().strip_prefix('=') else {
                    return 1;
                };
                let digits: String = rest
                    .trim_start()
                    .trim_start_matches(['"', '\''])
                    .chars()
                    .take_while(char::is_ascii_digit)
                    .collect();
                return digits.parse().unwrap_or(1);
            }
            None => {}
        }
    }
    1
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
