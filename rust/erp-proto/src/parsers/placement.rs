//! Placement Details parser (dashboard widget). Real structure
//! captured 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`):
//! headers exactly [Company Name | Scheduled Date | Salary /
//! Stipend | Eligibility | Degree & Branch], 0 rows at capture.
//!
//! Extraction is a generic HTML table walk anchored on the exact
//! header *text* above (normalised for case/punctuation only — no
//! synonym spellings: a `Company`/`Date`/`Salary`/`Package`/`CTC`
//! header is some other table, never this one). All five columns
//! must print; column order and extra columns (Sr. No., actions, …)
//! do not matter. Rows after the header (until the table ends or
//! another header row appears) map by column position. A recognised
//! header with zero data rows — the captured state — or the ERP's
//! "No records to display" empty row is a legitimately empty
//! schedule; a data row with a missing/blank Company Name is layout
//! drift and fails the whole page, never a partial list and never a
//! blank card. Scheduled Date, Salary / Stipend, Eligibility and
//! Degree & Branch are optional values and stay `None` when the ERP
//! prints nothing (never an invented value). Salary / Stipend is
//! verbatim text — never coerced to a number/paise — so shapes like
//! `6,5 LPA`, `6.5-8.5 LPA` or an Indian-grouped rupee figure survive
//! exactly as printed (rendered text: outer padding trimmed, inner
//! whitespace collapsed as a browser would show it). Duplicate drives
//! are kept verbatim, in page order: the same company can
//! legitimately run more than one drive, and deduping here would
//! silently drop one.
//!
//! When no exact placement header exists anywhere in the body,
//! extraction falls back to the MOCK fixture format
//! (`data-mock-row="placement-drive"` rows, see `parsers::mod` docs)
//! so the invented fixtures keep parsing; a body with neither — e.g.
//! the login page a session expiry returns — fails as an
//! unrecognised layout, never a silent empty schedule.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_ATTR_VALUE_BYTES, MAX_BODY_BYTES, MAX_ROWS, MockRow, PageBudget, mock_rows,
};
use crate::types::{PlacementData, PlacementDrive};

pub const PAGE: &str = "placement";

/// Most cells materialised from one row. The placement grid prints
/// five columns; a row past this is some other widget's markup, and
/// its extra cells are dropped rather than retained (a required
/// column can only sit within the header's own width, which this
/// bounds).
const MAX_CELLS_PER_ROW: usize = 64;
/// Widest `colspan` honoured when expanding a row to column
/// positions; larger spans are clamped, not trusted.
const MAX_COLSPAN: usize = 32;

pub fn parse_placement(html: &str, fetched_at_unix: u64) -> ErpResult<PlacementData> {
    let mut budget = PageBudget::new();
    Ok(PlacementData {
        drives: parse_placement_rows(PAGE, html, "placement-drive", &mut budget)?,
        fetched_at_unix,
    })
}

/// Placement rows from one body (shared with the dashboard widget,
/// whose page carries this table among the other widgets). Real
/// header-anchored table first; mock rows only when no placement
/// header exists. `kind`/`budget` serve the mock fallback (the
/// dashboard threads one budget through every widget kind); real rows
/// are capped by [`MAX_ROWS`] and the body cap instead.
pub(crate) fn parse_placement_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<PlacementDrive>> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            page,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    if let Some(drives) = parse_real_table(page, html)? {
        return Ok(drives);
    }
    let mut drives = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        drives.push(parse_mock_row(page, &row)?);
    }
    Ok(drives)
}

fn parse_mock_row(page: &str, row: &MockRow) -> ErpResult<PlacementDrive> {
    Ok(PlacementDrive {
        company: row.require(page, "company")?.to_string(),
        date: row.opt_string("date"),
        salary: row.opt_string("salary"),
        eligibility: row.opt_string("eligibility"),
        degree_branch: row.opt_string("degree-branch"),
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

/// Column positions of one recognised placement header.
struct ColumnMap {
    company: usize,
    date: usize,
    salary: usize,
    eligibility: usize,
    degree_branch: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Column {
    Company,
    Date,
    Salary,
    Eligibility,
    DegreeBranch,
}

/// Header text reduced to its alphanumeric core, lowercased, so
/// `Degree & Branch` / `Salary / Stipend` anchor regardless of
/// spacing/case. Only the five captured header texts map to
/// columns — no synonyms.
fn normalise_header(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn column_for(normalised: &str) -> Option<Column> {
    Some(match normalised {
        "companyname" => Column::Company,
        "scheduleddate" => Column::Date,
        "salarystipend" => Column::Salary,
        "eligibility" => Column::Eligibility,
        "degreebranch" => Column::DegreeBranch,
        _ => return None,
    })
}

/// The placement column map for a candidate header row, or `None`
/// when the row does not print all five captured headers (Company
/// Name, Scheduled Date, Salary / Stipend, Eligibility, Degree &
/// Branch) and so is not the placement table's header.
/// A row that names them all but repeats a column is ambiguous —
/// drift, not a guess at which copy is real.
fn header_map(page: &str, cells: &[Cell]) -> Option<ErpResult<ColumnMap>> {
    let mut found: [Vec<usize>; 5] = Default::default();
    for (index, (cell, first)) in expand(cells).iter().enumerate() {
        // A spanned header cell names its first column only; counting
        // its repeat positions would read one `colspan=2` header as a
        // duplicated column and refuse the whole table.
        if !first {
            continue;
        }
        if let Some(column) = column_for(&normalise_header(&cell.text)) {
            let slot = match column {
                Column::Company => 0,
                Column::Date => 1,
                Column::Salary => 2,
                Column::Eligibility => 3,
                Column::DegreeBranch => 4,
            };
            if let Some(positions) = found.get_mut(slot) {
                positions.push(index);
            }
        }
    }
    let required = [0, 1, 2, 3, 4];
    if required
        .iter()
        .any(|slot| found.get(*slot).is_none_or(Vec::is_empty))
    {
        return None;
    }
    if found.iter().any(|positions| positions.len() > 1) {
        return Some(Err(ErpError::layout(
            page,
            "placement table header repeats a column — refusing to guess which copy is real",
        )));
    }
    let at = |slot: usize| {
        found
            .get(slot)
            .and_then(|positions| positions.first().copied())
    };
    Some(Ok(ColumnMap {
        company: at(0)?,
        date: at(1)?,
        salary: at(2)?,
        eligibility: at(3)?,
        degree_branch: at(4)?,
    }))
}

/// Cells expanded to column positions by `colspan` (a spanned cell
/// occupies each column it covers; only its first position carries
/// the value), bounded so a hostile span cannot multiply retained
/// text without limit.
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

/// Streaming state over the body's rows: outside the placement table
/// until its header row anchors it, collecting data rows until the
/// table ends or a different all-`<th>` header row starts another
/// widget.
struct PlacementTable<'a> {
    page: &'a str,
    map: Option<ColumnMap>,
    found_header: bool,
    drives: Vec<PlacementDrive>,
    /// `<table>` nesting depth, and the depth the anchored header
    /// sat at: a nested table inside a placement cell must not end
    /// the placement table and silently drop the rows after it.
    depth: usize,
    header_depth: usize,
}

impl PlacementTable<'_> {
    fn on_table_start(&mut self) {
        self.depth += 1;
    }

    fn on_table_end(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.depth < self.header_depth || self.header_depth == 0 {
            self.map = None;
        }
    }

    fn on_row(&mut self, cells: &[Cell]) -> ErpResult<()> {
        if cells.iter().all(|cell| cell.text.is_empty()) {
            return Ok(());
        }
        // Rows of a table nested inside the placement table are not
        // drives, and must not end it either (see `on_table_end`).
        if self.map.is_some() && self.depth != self.header_depth {
            return Ok(());
        }
        // The empty-grid row ("No records to display" spanning the
        // table) is an empty schedule, not a drive by that company.
        // A pager row is navigation. Any other single-cell row is a
        // message ("session expired…") spanning the grid: reading it
        // as a drive would invent a company (and, via its colspan,
        // repeat the message into every optional field).
        // Only a spanning single cell is a message row: a lone
        // company cell with the optional cells simply not printed
        // is a drive whose optionals stay `None`.
        if self.map.is_some()
            && cells.len() == 1
            && cells.first().is_some_and(|cell| cell.colspan > 1)
        {
            if cells
                .first()
                .is_some_and(|cell| is_no_records(&cell.text) || is_pager(&cell.text))
            {
                return Ok(());
            }
            return Err(ErpError::layout(
                self.page,
                "placement table has a single-cell message row that is not an empty state",
            ));
        }
        match header_map(self.page, cells) {
            Some(map) if cells.iter().any(|cell| cell.oversized) => {
                // A header cell whose text was cut at the cap may be
                // naming a different column than it appears to.
                let _ = map;
                return Err(ErpError::layout(
                    self.page,
                    "placement table header cell exceeds parser size cap",
                ));
            }
            Some(map) => {
                if cells.iter().any(|cell| cell.rowspan > 1) {
                    // A rowspanned header shifts every following
                    // row's columns; this parser does not carry
                    // cells across rows, so fail loud instead of
                    // misaligning drives.
                    return Err(ErpError::layout(
                        self.page,
                        "placement table header uses rowspan — refusing to guess column alignment",
                    ));
                }
                self.map = Some(map?);
                self.found_header = true;
                self.header_depth = self.depth;
                return Ok(());
            }
            None if self.map.is_none() => {
                // An oversized cell can truncate a placement header
                // past recognition; with several exact headers
                // still visible this is that table, not a body to
                // fall back to mock/empty on.
                let matched = cells
                    .iter()
                    .filter(|cell| column_for(&normalise_header(&cell.text)).is_some())
                    .count();
                if matched >= 3 && cells.iter().any(|cell| cell.oversized) {
                    return Err(ErpError::layout(
                        self.page,
                        "placement table header cell exceeds parser size cap",
                    ));
                }
                return Ok(());
            }
            None if cells.iter().all(|cell| cell.header) => {
                // Another widget's header inside the same table
                // markup: the placement table is over.
                self.map = None;
                return Ok(());
            }
            None => {}
        }
        let Some(map) = &self.map else {
            return Ok(());
        };
        if cells.iter().any(|cell| cell.rowspan > 1) {
            return Err(ErpError::layout(
                self.page,
                "placement table row uses rowspan — refusing to guess column alignment",
            ));
        }
        if self.drives.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                self.page,
                format!(
                    "more than {MAX_ROWS} placement rows on one page — refusing unbounded parse"
                ),
            ));
        }
        let expanded = expand(cells);
        // Company is the drive's identity: a missing/blank cell is
        // drift, never a blank card.
        let company = match expanded
            .get(map.company)
            .copied()
            .filter(|(_, first)| *first)
            .map(|(cell, _)| cell)
            .filter(|cell| !cell.text.is_empty())
        {
            Some(cell) if cell.oversized => {
                return Err(ErpError::layout(
                    self.page,
                    "placement table Company Name cell exceeds parser size cap",
                ));
            }
            Some(cell) if cell.text.chars().any(char::is_control) => {
                return Err(ErpError::layout(
                    self.page,
                    "placement table Company Name cell contains control characters",
                ));
            }
            Some(cell) => cell.text.clone(),
            None => {
                return Err(ErpError::layout(
                    self.page,
                    "placement table row missing Company Name cell",
                ));
            }
        };
        let optional = |index: Option<usize>, column: &str| -> ErpResult<Option<String>> {
            match index
                .and_then(|index| expanded.get(index).copied())
                .filter(|(_, first)| *first)
                .map(|(cell, _)| cell)
            {
                // Oversized even when the retained text is empty (the
                // first chunk alone blew the cap): blank-looking is
                // not blank, and must not read as "not printed".
                Some(cell) if cell.oversized => Err(ErpError::layout(
                    self.page,
                    format!("placement table {column} cell exceeds parser size cap"),
                )),
                Some(cell) if cell.text.chars().any(char::is_control) => Err(ErpError::layout(
                    self.page,
                    format!("placement table {column} cell contains control characters"),
                )),
                // Verbatim printed text (salary above all): blank or
                // absent stays `None`, never invented or coerced.
                Some(cell) if !cell.text.is_empty() => Ok(Some(cell.text.clone())),
                _ => Ok(None),
            }
        };
        self.drives.push(PlacementDrive {
            company,
            date: optional(Some(map.date), "Scheduled Date")?,
            salary: optional(Some(map.salary), "Salary / Stipend")?,
            eligibility: optional(Some(map.eligibility), "Eligibility")?,
            degree_branch: optional(Some(map.degree_branch), "Degree & Branch")?,
        });
        Ok(())
    }
}

/// The ERP's exact empty-state wording (22 Dec 2026 capture).
fn is_no_records(text: &str) -> bool {
    normalise_header(text) == "norecordstodisplay"
}

/// A pager footer ("1 2 3", "Page 1 of 4") spanning the grid.
fn is_pager(text: &str) -> bool {
    let normalised = normalise_header(text);
    (!normalised.is_empty() && normalised.chars().all(|c| c.is_ascii_digit()))
        || (normalised.starts_with("page")
            && normalised.get(4..).is_some_and(|rest| {
                let digits =
                    |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
                digits(rest)
                    || rest
                        .split_once("of")
                        .is_some_and(|(page, total)| digits(page) && digits(total))
            }))
}

/// Walk the body's table rows in document order, feeding each to
/// [`PlacementTable`]. `Ok(None)` when no placement header exists
/// anywhere — the caller then tries the mock format. Comments and
/// raw-text elements (script/style/textarea/title) are text, never
/// rows: a commented-out or scripted table must not invent drives.
fn parse_real_table(page: &str, html: &str) -> ErpResult<Option<Vec<PlacementDrive>>> {
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut table = PlacementTable {
        page,
        map: None,
        found_header: false,
        drives: Vec::new(),
        depth: 0,
        header_depth: 0,
    };
    let mut row: Option<Vec<Cell>> = None;
    let mut cell: Option<CellBuilder> = None;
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
            match find_raw_close(&lower, tag_end, &name) {
                Some(close) => index = close,
                None => break,
            }
            continue;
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
                    colspan: parse_span(inner, "colspan"),
                    rowspan: parse_span(inner, "rowspan"),
                    oversized: false,
                });
            }
            (true, "td" | "th") => finish_cell(&mut row, &mut cell),
            (false, "table") => table.on_table_start(),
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
    Ok(table.found_header.then_some(table.drives))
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

fn finish_row(table: &mut PlacementTable<'_>, row: &mut Option<Vec<Cell>>) -> ErpResult<()> {
    if let Some(cells) = row.take() {
        table.on_row(&cells)?;
    }
    Ok(())
}

/// Offset of `</name` at a tag delimiter at/after `from` in the
/// ASCII-lowercased body (`</scriptx>` is script text, not a close).
fn find_raw_close(lower: &str, from: usize, name: &str) -> Option<usize> {
    let needle = format!("</{name}");
    let mut search = from;
    while let Some(offset) = lower.get(search..).and_then(|tail| tail.find(&needle)) {
        let at = search + offset;
        if lower
            .as_bytes()
            .get(at + needle.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        {
            return Some(at);
        }
        search = at + needle.len();
    }
    None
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
fn parse_span(inner: &str, attr: &str) -> usize {
    let bytes = inner.as_bytes();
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
                let at_name = inner
                    .get(index..index + attr.len())
                    .is_some_and(|word| word.eq_ignore_ascii_case(attr));
                let before_ok = index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
                // The name must end here: `colspanfoo` is another
                // attribute, and must not shadow a real `colspan`
                // later in the tag by returning 1 early.
                let after_ok = bytes
                    .get(index + attr.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
                if at_name && before_ok && after_ok {
                    let rest = inner.get(index + attr.len()..).unwrap_or_default();
                    let Some(rest) = rest.trim_start().strip_prefix('=') else {
                        return 1;
                    };
                    let digits: String = rest
                        .trim_start()
                        .trim_start_matches(['"', '\''])
                        .trim_start()
                        .chars()
                        .take_while(char::is_ascii_digit)
                        .collect();
                    return digits.parse().unwrap_or(1);
                }
            }
        }
        index += 1;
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

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "<tr><th>Company Name</th><th>Scheduled Date</th>        <th>Salary / Stipend</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr>";

    #[test]
    fn spanning_message_row_is_not_a_drive() {
        let html = format!(
            "<table>{HEADER}<tr><td colspan=\"5\">Session expired, login again</td></tr></table>"
        );
        assert!(parse_placement(&html, 0).is_err());
        // A pager row is navigation; a lone company cell is a drive.
        let html = format!(
            "<table>{HEADER}<tr><td>Mock Co</td></tr>             <tr><td colspan=\"5\">Page 1 of 2</td></tr></table>"
        );
        let data = parse_placement(&html, 0).expect("parses");
        assert_eq!(data.drives.len(), 1);
        assert_eq!(data.drives[0].company, "Mock Co");
        assert_eq!(data.drives[0].salary, None);
    }

    #[test]
    fn nested_table_does_not_drop_following_drives_and_salary_is_verbatim() {
        let html = format!(
            "<table>{HEADER}<tr><td>Mock Co</td><td>2027-01-01</td>\
             <td>6,5 LPA</td><td>All</td><td>B.Tech CSE</td></tr>\
             <tr><td colspan=\"5\"><table><tr><td>inner</td></tr></table></td></tr>\
             <tr><td>Second Co</td><td>2027-01-02</td><td>6.5-8.5 LPA</td>\
             <td>All</td><td>B.Tech CSE</td></tr></table>"
        );
        // The colspan message row carrying the nested table is not a
        // drive; use a plain nested table between drives instead.
        let html = html.replace(
            "<tr><td colspan=\"5\"><table><tr><td>inner</td></tr></table></td></tr>",
            "<table><tr><td>inner</td></tr></table>",
        );
        let data = parse_placement(&html, 0).expect("parses");
        assert_eq!(data.drives.len(), 2);
        assert_eq!(data.drives[0].salary.as_deref(), Some("6,5 LPA"));
        assert_eq!(data.drives[1].company, "Second Co");
        // Rowspan would shift the next row's columns: loud, not guessed.
        let html = format!(
            "<table>{HEADER}<tr><td rowspan=\"2\">Mock Co</td><td>2027-01-01</td>\
             <td>6 LPA</td><td>All</td><td>B.Tech CSE</td></tr></table>"
        );
        assert!(parse_placement(&html, 0).is_err());
    }

    #[test]
    fn spanned_header_cell_is_not_a_duplicate_column() {
        let html = "<table><tr><th colspan=\"2\">Company Name</th>            <th>Scheduled Date</th><th>Salary / Stipend</th>            <th>Eligibility</th><th>Degree &amp; Branch</th></tr>            <tr><td colspan=\"2\">Mock Co</td><td>2027-01-01</td>            <td>6 LPA</td><td>All</td><td>B.Tech CSE</td></tr></table>";
        let data = parse_placement(html, 0).expect("parses");
        assert_eq!(data.drives[0].company, "Mock Co");
        assert_eq!(data.drives[0].date.as_deref(), Some("2027-01-01"));
    }
}
