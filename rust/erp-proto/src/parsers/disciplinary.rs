//! Disciplinary tab parser. The tab exists (recon-verified); its
//! columns are unverified, so rows are generic label/value pairs —
//! every field carried verbatim, no column or number invented, and a
//! `Status` field lifted only when present and unambiguous
//! (absent/blank/conflicting stays `None`).
//!
//! Real layout: the tab's grid is recognised by a generic header
//! anchor — a `<table>` whose header row (`<th>` cells, or a `<thead>`
//! row) prints at least two non-empty column labels. No specific
//! column name is required or assumed; each data row's cells become
//! label/value fields under whatever headers the ERP printed. When
//! several header tables compete, the one anchored to the tab (table
//! id/class/name/title, caption or title row mentioning
//! "disciplinary") wins; a single header table needs no
//! anchor; otherwise the first header table after the first visible
//! "disciplinary" text is the tab content, and anything still
//! ambiguous is layout drift rather than a guess. Layout/menu tables
//! without a header row, and tables inside comments/scripts, are not
//! records.
//!
//! Empty is legitimate, but only on a recognised layout: a header
//! table with no data rows, or with only a "no records" row, parses
//! to an empty list. No header table at all, a data row that does not
//! match the header width, a spanned/blank data row, or a truncated
//! body is a layout error — never a silent empty record.
//!
//! Mock fallback: a body carrying the mock-fixture marker and no
//! header-anchored table still parses through the mock extraction
//! (see `parsers::mod` docs), so the shipped fixtures keep working
//! until redacted real captures replace them. A real header table
//! takes precedence over the marker, so the marker text appearing
//! inside a real remark cannot blank a real grid.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, has_mock_marker, mock_record_rows};
use crate::types::{DisciplinaryData, LabelValue, RecordRow};

pub const PAGE: &str = "disciplinary";

/// Largest body scanned, mirroring the mock extraction cap: a
/// hostile/broken ERP response must not force unbounded allocation.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
/// Most data rows materialised from one page.
const MAX_ROWS: usize = 10_000;
/// Most header labels (fields) in one row.
const MAX_FIELDS: usize = 256;
/// Most fields materialised across the chosen grid.
const MAX_TOTAL_FIELDS: usize = 100_000;
/// Most cells materialised across every table on the page, chosen or
/// not — selection happens after the scan, so the scan itself is
/// bounded, not just the winner.
const MAX_TOTAL_CELLS: usize = 100_000;
/// Most rows materialised across every table on the page (slack over
/// [`MAX_ROWS`] for header/title rows and neighbouring tables).
const MAX_TOTAL_ROWS: usize = MAX_ROWS + 64;
/// Most tables materialised; a real ERP page carries a handful.
const MAX_TABLES: usize = 1_024;
/// Deepest table nesting followed (layout table wrapping the grid).
const MAX_TABLE_DEPTH: usize = 32;
/// Longest cell text retained, in bytes.
const MAX_CELL_BYTES: usize = 64 * 1024;

pub fn parse_disciplinary(html: &str, fetched_at_unix: u64) -> ErpResult<DisciplinaryData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let rows = match real_rows(html) {
        Ok(rows) => rows,
        // Mock fallback only when the body has no header-anchored
        // table at all: a recognised-but-drifted real grid must fail
        // loudly, never be masked by the fixture path.
        Err(RealFail::NoCandidate) if has_mock_marker(html) => {
            let mut budget = PageBudget::new();
            mock_record_rows(PAGE, html, "disciplinary-row", &mut budget)?
        }
        Err(RealFail::NoCandidate) => {
            return Err(ErpError::layout(
                PAGE,
                "no recognised layout (no header-anchored table; \
                 mock marker absent)",
            ));
        }
        Err(RealFail::Layout(error)) => return Err(error),
    };
    Ok(DisciplinaryData {
        rows,
        fetched_at_unix,
    })
}

/// Why the real-layout extraction produced no rows: no candidate grid
/// at all (mock fallback may apply) versus a recognised grid/page
/// that drifted (always loud).
enum RealFail {
    NoCandidate,
    Layout(ErpError),
}

fn drift(detail: impl Into<String>) -> RealFail {
    RealFail::Layout(ErpError::layout(PAGE, detail))
}

// ---------------------------------------------------------------------------
// Real table extraction
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Head,
    Body,
    Foot,
}

struct Cell {
    text: String,
    is_header: bool,
    colspan: usize,
    rowspan: usize,
}

struct Row {
    cells: Vec<Cell>,
    section: Section,
}

struct Table {
    /// Byte offset of the `<table>` tag, for tab-content ordering.
    start: usize,
    /// id/class/name/title and caption, joined — searched for the
    /// tab anchor only. (A page heading is a landmark, not a
    /// table-specific anchor: it would anchor every grid after it.)
    anchor: String,
    rows: Vec<Row>,
}

/// A table whose header row anchored it as a candidate grid.
struct Candidate {
    table: usize,
    header_row: usize,
    labels: Vec<String>,
    anchored: bool,
}

fn real_rows(html: &str) -> Result<Vec<RecordRow>, RealFail> {
    let page = scan_page(html)?;
    let mut candidates: Vec<Candidate> = Vec::new();
    for (index, table) in page.tables.iter().enumerate() {
        if let Some((header_row, labels, title_anchor)) = header_of(table) {
            let anchored = contains_ci(&table.anchor, "disciplinary")
                || contains_ci(&title_anchor, "disciplinary");
            candidates.push(Candidate {
                table: index,
                header_row,
                labels,
                anchored,
            });
        }
    }
    if candidates.is_empty() {
        return Err(RealFail::NoCandidate);
    }
    let chosen = choose(&candidates, &page)?;
    let table = page
        .tables
        .get(chosen.table)
        .ok_or_else(|| drift("chosen table vanished"))?;
    rows_under_header(table, chosen)
}

/// Pick the tab's grid among header-anchored tables; see module docs.
fn choose<'a>(candidates: &'a [Candidate], page: &ScannedPage) -> Result<&'a Candidate, RealFail> {
    let anchored: Vec<&Candidate> = candidates.iter().filter(|c| c.anchored).collect();
    match anchored.len() {
        1 => {
            return anchored
                .first()
                .copied()
                .ok_or_else(|| drift("anchor lost"));
        }
        0 => {}
        _ => {
            return Err(drift(
                "more than one disciplinary-anchored header table — refusing to guess",
            ));
        }
    }
    if candidates.len() == 1 {
        return candidates.first().ok_or_else(|| drift("candidate lost"));
    }
    // Several unanchored grids: the tab content is the first grid
    // after the first visible "disciplinary" text (tab label /
    // heading). Without that landmark the page is ambiguous.
    if let Some(pos) = page.first_disciplinary_text
        && let Some(candidate) = candidates.iter().find(|c| {
            page.tables
                .get(c.table)
                .is_some_and(|table| table.start > pos)
        })
    {
        return Ok(candidate);
    }
    Err(drift(
        "more than one header table and none anchored to the disciplinary tab",
    ))
}

/// The header row of a candidate grid: the first row of at least two
/// non-empty, unspanned labels printed as `<th>` cells or inside
/// `<thead>`. Rows before it must be empty or single-cell title rows
/// (their text joins the anchor); a multi-cell row before any header
/// means this table's data does not start with a header, so it is not
/// a candidate. Returns (header row index, labels, title-row text).
fn header_of(table: &Table) -> Option<(usize, Vec<String>, String)> {
    let mut title_anchor = String::new();
    for (index, row) in table.rows.iter().enumerate() {
        if row.section == Section::Foot || row.cells.iter().all(|c| c.text.is_empty()) {
            continue;
        }
        let labels: Vec<String> = row.cells.iter().map(|c| label_of(&c.text)).collect();
        let is_header = row.cells.len() >= 2
            && row.cells.iter().all(|c| c.colspan == 1 && c.rowspan == 1)
            && labels.iter().all(|label| !label.is_empty())
            && (row.section == Section::Head || row.cells.iter().all(|c| c.is_header));
        if is_header {
            return Some((index, labels, title_anchor));
        }
        if row.cells.len() == 1 {
            if let Some(cell) = row.cells.first() {
                title_anchor.push(' ');
                title_anchor.push_str(&cell.text);
            }
            continue;
        }
        return None;
    }
    None
}

/// A header label as printed, whitespace-collapsed, with a trailing
/// label colon dropped (`Status:` still lifts as `Status`).
fn label_of(text: &str) -> String {
    text.trim_end_matches(':').trim().to_string()
}

fn rows_under_header(table: &Table, chosen: &Candidate) -> Result<Vec<RecordRow>, RealFail> {
    if chosen.labels.len() > MAX_FIELDS {
        return Err(drift(format!(
            "more than {MAX_FIELDS} header columns — refusing unbounded parse"
        )));
    }
    let mut records: Vec<RecordRow> = Vec::new();
    let mut total_fields = 0usize;
    let mut saw_no_records = false;
    for row in table.rows.iter().skip(chosen.header_row + 1) {
        if row.section == Section::Foot {
            continue; // pager / totals footer, not a record
        }
        if is_repeated_header(row, &chosen.labels) {
            continue;
        }
        if is_no_records_row(row, chosen.labels.len()) {
            saw_no_records = true;
            continue;
        }
        if row.cells.len() != chosen.labels.len() {
            return Err(drift(format!(
                "data row has {} cells under {} headers",
                row.cells.len(),
                chosen.labels.len()
            )));
        }
        if row
            .cells
            .iter()
            .any(|cell| cell.colspan != 1 || cell.rowspan != 1)
        {
            return Err(drift("data row carries a spanned cell under the headers"));
        }
        if row.cells.iter().all(|cell| cell.text.is_empty()) {
            return Err(drift("blank data row under the headers"));
        }
        if records.len() >= MAX_ROWS {
            return Err(drift(format!(
                "more than {MAX_ROWS} rows on one page — refusing unbounded parse"
            )));
        }
        total_fields += chosen.labels.len();
        if total_fields > MAX_TOTAL_FIELDS {
            return Err(drift(format!(
                "more than {MAX_TOTAL_FIELDS} generic fields on one page — \
                 refusing unbounded parse"
            )));
        }
        let fields = chosen
            .labels
            .iter()
            .zip(row.cells.iter())
            .map(|(label, cell)| LabelValue {
                label: label.clone(),
                value: cell.text.clone(),
            })
            .collect();
        records.push(RecordRow::new(fields));
    }
    if saw_no_records && !records.is_empty() {
        return Err(drift(
            "\"no records\" row alongside data rows — layout drift",
        ));
    }
    Ok(records)
}

/// A header row repeated verbatim mid-grid (print/pager artefact).
fn is_repeated_header(row: &Row, labels: &[String]) -> bool {
    row.cells.len() == labels.len()
        && row.cells.iter().all(|cell| cell.is_header)
        && row
            .cells
            .iter()
            .zip(labels.iter())
            .all(|(cell, label)| label_of(&cell.text) == *label)
}

/// The grid's empty-state row: one message cell (possibly spanning
/// the grid, or followed by blank cells) saying there is nothing.
fn is_no_records_row(row: &Row, width: usize) -> bool {
    let Some(first) = row.cells.first() else {
        return false;
    };
    let shape_ok = row.cells.len() == 1
        || (row.cells.len() == width && row.cells.iter().skip(1).all(|cell| cell.text.is_empty()));
    if !shape_ok {
        return false;
    }
    let text = first.text.to_ascii_lowercase();
    (text.starts_with("no ") && (text.contains("record") || text.contains("data")))
        || text == "record not found"
        || text == "records not found"
}

// ---------------------------------------------------------------------------
// Page scan: tolerant HTML tokenising, tables/rows/cells materialised
// ---------------------------------------------------------------------------

struct ScannedPage {
    tables: Vec<Table>,
    first_disciplinary_text: Option<usize>,
}

struct CellBuilder {
    text: String,
    is_header: bool,
    colspan: usize,
    rowspan: usize,
}

struct TableBuilder {
    start: usize,
    anchor: String,
    rows: Vec<Row>,
    section: Section,
    cur_row: Option<Vec<Cell>>,
    cur_row_section: Section,
    cur_cell: Option<CellBuilder>,
    caption: Option<String>,
}

impl TableBuilder {
    fn finish_cell(&mut self) {
        if let Some(cell) = self.cur_cell.take() {
            let row = self.cur_row.get_or_insert_with(Vec::new);
            row.push(Cell {
                text: normalise(&cell.text),
                is_header: cell.is_header,
                colspan: cell.colspan,
                rowspan: cell.rowspan,
            });
        }
    }

    fn finish_row(&mut self) {
        self.finish_cell();
        if let Some(cells) = self.cur_row.take()
            && !cells.is_empty()
        {
            self.rows.push(Row {
                cells,
                section: self.cur_row_section,
            });
        }
    }
}

struct Scanner {
    tables: Vec<Table>,
    open: Vec<TableBuilder>,
    elem_stack: Vec<(String, bool)>,
    hidden_depth: usize,
    first_disciplinary_text: Option<usize>,
    total_cells: usize,
    total_rows: usize,
}

impl Scanner {
    fn text(&mut self, chunk: &str, at: usize) -> Result<(), RealFail> {
        self.text_inner(chunk, at, true)
    }

    /// `landmark` is false for control values (an input's `value`
    /// attribute): a search box prefilled "disciplinary" is not
    /// the tab label/heading the grid selection anchors on.
    fn text_inner(&mut self, chunk: &str, at: usize, landmark: bool) -> Result<(), RealFail> {
        if chunk.is_empty() || self.hidden_depth > 0 {
            return Ok(());
        }
        if landmark && self.first_disciplinary_text.is_none() && contains_ci(chunk, "disciplinary")
        {
            self.first_disciplinary_text = Some(at);
        }
        let decoded = decode_entities(chunk);
        for table in &mut self.open {
            if let Some(caption) = &mut table.caption {
                push_capped(caption, &decoded, 4096);
            }
            // Text of a nested table is also text of the cell that
            // contains it, so every open cell receives it.
            if let Some(cell) = &mut table.cur_cell {
                if cell.text.len() + decoded.len() > MAX_CELL_BYTES {
                    return Err(drift(format!(
                        "cell text exceeds {MAX_CELL_BYTES} byte parser cap"
                    )));
                }
                cell.text.push_str(&decoded);
            }
        }
        Ok(())
    }

    fn open_table(&mut self, at: usize, attrs: &Attrs) -> Result<(), RealFail> {
        if self.open.len() >= MAX_TABLE_DEPTH {
            return Err(drift("tables nested too deeply — refusing unbounded parse"));
        }
        if self.tables.len() + self.open.len() >= MAX_TABLES {
            return Err(drift(format!(
                "more than {MAX_TABLES} tables on one page — refusing unbounded parse"
            )));
        }
        let mut anchor = String::new();
        for key in ["id", "class", "name", "title"] {
            if let Some(value) = attrs.get(key) {
                anchor.push(' ');
                push_capped(&mut anchor, value, 8192);
            }
        }
        self.open.push(TableBuilder {
            start: at,
            anchor,
            rows: Vec::new(),
            section: Section::Body,
            cur_row: None,
            cur_row_section: Section::Body,
            cur_cell: None,
            caption: None,
        });
        Ok(())
    }

    fn close_table(&mut self) {
        if let Some(mut table) = self.open.pop() {
            table.finish_row();
            self.tables.push(Table {
                start: table.start,
                anchor: table.anchor,
                rows: table.rows,
            });
        }
    }

    fn start_row(&mut self) -> Result<(), RealFail> {
        self.total_rows += 1;
        if self.total_rows > MAX_TOTAL_ROWS {
            return Err(drift(format!(
                "more than {MAX_ROWS} rows on one page — refusing unbounded parse"
            )));
        }
        if let Some(table) = self.open.last_mut() {
            table.finish_row();
            table.cur_row = Some(Vec::new());
            table.cur_row_section = table.section;
        }
        Ok(())
    }

    fn start_cell(&mut self, is_header: bool, attrs: &Attrs) -> Result<(), RealFail> {
        self.total_cells += 1;
        if self.total_cells > MAX_TOTAL_CELLS {
            return Err(drift(format!(
                "more than {MAX_TOTAL_CELLS} table cells on one page — \
                 refusing unbounded parse"
            )));
        }
        if self
            .open
            .last()
            .is_some_and(|table| table.cur_row.is_none())
        {
            self.start_row()?;
        }
        if let Some(table) = self.open.last_mut() {
            table.finish_cell();
            table.cur_cell = Some(CellBuilder {
                text: String::new(),
                is_header,
                colspan: span_of(attrs.get("colspan")),
                rowspan: span_of(attrs.get("rowspan")),
            });
        }
        Ok(())
    }
}

/// `colspan`/`rowspan` as printed; absent is 1, anything that is not
/// a plain positive count is a span the grid mapping cannot honour
/// (reported as a spanned cell, never silently treated as 1).
fn span_of(raw: Option<&str>) -> usize {
    match raw {
        None => 1,
        Some(value) => {
            let value = value.trim();
            if !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit()) {
                value.parse::<usize>().unwrap_or(usize::MAX).max(1)
            } else {
                usize::MAX
            }
        }
    }
}

fn push_capped(out: &mut String, text: &str, cap: usize) {
    if out.len() < cap {
        let room = cap - out.len();
        let mut end = room.min(text.len());
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        if let Some(head) = text.get(..end) {
            out.push_str(head);
        }
    }
}

/// Whitespace-collapsed cell text, as a browser renders it: runs of
/// whitespace (including `&nbsp;`) become one space, ends trimmed.
/// Internal wording and numeric shapes stay verbatim.
fn normalise(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    let hay = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || hay.len() < needle.len() {
        return needle.is_empty();
    }
    hay.windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn is_hidden_attrs(attrs: &Attrs) -> bool {
    if attrs.get("hidden").is_some() {
        return true;
    }
    if let Some(style) = attrs.get("style") {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact.contains("display:none") || compact.contains("visibility:hidden") {
            return true;
        }
    }
    attrs.get("class").is_some_and(|class| {
        class.split_whitespace().any(|token| {
            matches!(
                token.to_ascii_lowercase().as_str(),
                "d-none" | "sr-only" | "visually-hidden" | "hidden"
            )
        })
    })
}

fn scan_page(html: &str) -> Result<ScannedPage, RealFail> {
    let bytes = html.as_bytes();
    let mut scanner = Scanner {
        tables: Vec::new(),
        open: Vec::new(),
        elem_stack: Vec::new(),
        hidden_depth: 0,
        first_disciplinary_text: None,
        total_cells: 0,
        total_rows: 0,
    };
    let mut index = 0usize;
    while index < bytes.len() {
        let Some(&byte) = bytes.get(index) else { break };
        if byte != b'<' {
            let end = bytes
                .get(index..)
                .and_then(|tail| tail.iter().position(|b| *b == b'<'))
                .map_or(bytes.len(), |offset| index + offset);
            scanner.text(html.get(index..end).unwrap_or_default(), index)?;
            index = end;
            continue;
        }
        let tail = html.get(index..).unwrap_or_default();
        if tail.starts_with("<!--") {
            index = skip_comment(html, index)?;
            continue;
        }
        if tail.starts_with("<!") || tail.starts_with("<?") {
            // Declaration / processing instruction: not content.
            let Some(end) = tail.find('>') else {
                return Err(drift("unterminated markup declaration — truncated body"));
            };
            index += end + 1;
            continue;
        }
        let closing = tail.starts_with("</");
        let name_at = index + if closing { 2 } else { 1 };
        if !bytes.get(name_at).is_some_and(|b| b.is_ascii_alphabetic()) {
            // A stray '<' in text, or a bogus comment `</ …>`.
            if closing {
                let Some(end) = tail.find('>') else {
                    return Err(drift("unterminated closing tag — truncated body"));
                };
                index += end + 1;
            } else {
                scanner.text("<", index)?;
                index += 1;
            }
            continue;
        }
        let Some(tag_len) = tag_len(tail) else {
            return Err(drift("unterminated tag — truncated body"));
        };
        let tag = tail.get(..tag_len).unwrap_or_default();
        let (name, attrs) = parse_tag(tag);
        index += tag_len;
        const VOID: [&str; 14] = [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ];
        if closing {
            let was_hidden = scanner.hidden_depth > 0;
            if let Some(position) = scanner.elem_stack.iter().rposition(|(tag, _)| *tag == name) {
                scanner.hidden_depth -= scanner
                    .elem_stack
                    .get(position..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|(_, hidden)| *hidden)
                    .count();
                scanner.elem_stack.truncate(position);
            }
            if !was_hidden {
                handle_close(&mut scanner, &name);
            }
            continue;
        }
        // Hidden content is not printed content: a hidden grid
        // must not candidate, and hidden rows are not records.
        // Raw-text/select/textarea bodies are still skipped or
        // gated by `text` below, so they need no stack entry.
        let rawish = matches!(
            name.as_str(),
            "script"
                | "style"
                | "title"
                | "xmp"
                | "iframe"
                | "noembed"
                | "noframes"
                | "template"
                | "noscript"
                | "textarea"
                | "select"
        );
        if !rawish {
            let self_hidden = is_hidden_attrs(&attrs);
            if scanner.hidden_depth > 0 || self_hidden {
                if !VOID.contains(&name.as_str()) {
                    if scanner.elem_stack.len() >= 512 {
                        return Err(drift("element nesting exceeds parser cap"));
                    }
                    scanner.elem_stack.push((name.clone(), self_hidden));
                    if self_hidden {
                        scanner.hidden_depth += 1;
                    }
                }
                continue;
            }
            if !VOID.contains(&name.as_str()) {
                if scanner.elem_stack.len() >= 512 {
                    return Err(drift("element nesting exceeds parser cap"));
                }
                scanner.elem_stack.push((name.clone(), false));
            }
        }
        match name.as_str() {
            // Raw-text content is not page content: a table drawn in
            // a script string is text, never records. A textarea's
            // content can be a cell value, so it is captured.
            // A self-closing slash does not close these in HTML:
            // <script/> still swallows raw text to </script>.
            "script" | "style" | "title" | "xmp" | "iframe" | "noembed" | "noframes"
            | "template" | "noscript" => {
                index = skip_raw_text(html, index, &name)?;
            }
            "textarea" => {
                let (content, after) = raw_text_content(html, index, &name)?;
                scanner.text(content, index)?;
                index = after;
            }
            "select" => {
                // Option lists are choices, not a printed value;
                // concatenating them would invent cell text.
                index = skip_raw_text(html, index, &name)?;
            }
            "table" => scanner.open_table(index - tag_len, &attrs)?,
            "thead" | "tbody" | "tfoot" => {
                if let Some(table) = scanner.open.last_mut() {
                    table.finish_row();
                    table.section = match name.as_str() {
                        "thead" => Section::Head,
                        "tfoot" => Section::Foot,
                        _ => Section::Body,
                    };
                }
            }
            "tr" => {
                if !scanner.open.is_empty() {
                    scanner.start_row()?;
                }
            }
            "td" | "th" => {
                if !scanner.open.is_empty() {
                    scanner.start_cell(name == "th", &attrs)?;
                }
            }
            "caption" => {
                if let Some(table) = scanner.open.last_mut() {
                    table.caption = Some(String::new());
                }
            }
            "br" => scanner.text(" ", index)?,
            "input" => {
                // A read-only textbox prints its value in the cell.
                // Only text-like inputs carry printed data: hidden
                // fields are form state, a password value is a
                // credential, and checkbox/radio/button/file values
                // are control state — none may reach a record.
                let text_like = attrs.get("type").is_none_or(|kind| {
                    [
                        "text",
                        "search",
                        "tel",
                        "url",
                        "email",
                        "number",
                        "date",
                        "month",
                        "week",
                        "time",
                        "datetime-local",
                    ]
                    .iter()
                    .any(|text| kind.trim().eq_ignore_ascii_case(text))
                });
                if text_like && let Some(value) = attrs.get("value") {
                    let value = value.to_string();
                    scanner.text_inner(&value, index, false)?;
                }
            }
            _ => {}
        }
    }
    // Implicit closes at EOF are HTML semantics (unclosed td/tr/table
    // still render); only a body cut inside a tag/comment/raw-text
    // element above is truncation.
    while !scanner.open.is_empty() {
        scanner.close_table();
    }
    // Tables were pushed on close, so a grid nested in a layout
    // table precedes its wrapper; restore document order.
    scanner.tables.sort_by_key(|table| table.start);
    Ok(ScannedPage {
        tables: scanner.tables,
        first_disciplinary_text: scanner.first_disciplinary_text,
    })
}

fn handle_close(scanner: &mut Scanner, name: &str) {
    match name {
        "table" => scanner.close_table(),
        "thead" | "tbody" | "tfoot" => {
            if let Some(table) = scanner.open.last_mut() {
                table.finish_row();
                table.section = Section::Body;
            }
        }
        "tr" => {
            if let Some(table) = scanner.open.last_mut() {
                table.finish_row();
            }
        }
        "td" | "th" => {
            if let Some(table) = scanner.open.last_mut() {
                table.finish_cell();
            }
        }
        "caption" => {
            if let Some(table) = scanner.open.last_mut()
                && let Some(caption) = table.caption.take()
            {
                table.anchor.push(' ');
                push_capped(&mut table.anchor, &caption, 8192);
            }
        }
        "p" | "div" | "li" => {
            // Block boundaries inside a cell separate words. A
            // separator space is never worth a cap error.
            for table in &mut scanner.open {
                if let Some(cell) = &mut table.cur_cell
                    && cell.text.len() <= MAX_CELL_BYTES
                {
                    cell.text.push(' ');
                }
            }
        }
        _ => {}
    }
}

/// Index just past an HTML comment starting at `index`, including
/// the abrupt closings `<!-->` / `<!--->` and `--!>`; an
/// unterminated comment swallows the rest of the body in HTML, which
/// here is a truncated body, never a partial page.
fn skip_comment(html: &str, index: usize) -> Result<usize, RealFail> {
    let tail = html.get(index + 4..).unwrap_or_default();
    if tail.starts_with('>') {
        return Ok(index + 5);
    }
    if tail.starts_with("->") {
        return Ok(index + 6);
    }
    let plain = tail.find("-->").map(|pos| pos + 3);
    let bang = tail.find("--!>").map(|pos| pos + 4);
    match (plain, bang) {
        (Some(a), Some(b)) => Ok(index + 4 + a.min(b)),
        (Some(a), None) => Ok(index + 4 + a),
        (None, Some(b)) => Ok(index + 4 + b),
        (None, None) => Err(drift("unterminated comment — truncated body")),
    }
}

/// Length of the tag starting at `tail` (which starts with `<`),
/// quote-aware so a `>` inside an attribute value does not end it.
fn tag_len(tail: &str) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in tail.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(offset + 1),
            None => {}
        }
    }
    None
}

/// Content of a raw-text element and the index just past its closing
/// tag. The closing name must end at a tag delimiter, so
/// `</scriptx>` stays content.
fn raw_text_content<'a>(
    html: &'a str,
    from: usize,
    name: &str,
) -> Result<(&'a str, usize), RealFail> {
    let bytes = html.as_bytes();
    let mut index = from;
    while index < bytes.len() {
        if bytes.get(index) == Some(&b'<')
            && bytes.get(index + 1) == Some(&b'/')
            && bytes
                .get(index + 2..index + 2 + name.len())
                .is_some_and(|found| found.eq_ignore_ascii_case(name.as_bytes()))
            && bytes
                .get(index + 2 + name.len())
                .is_none_or(|b| is_html_ws(*b) || matches!(*b, b'/' | b'>'))
        {
            let tail = html.get(index..).unwrap_or_default();
            let Some(len) = tag_len(tail) else {
                return Err(drift("unterminated closing tag — truncated body"));
            };
            return Ok((html.get(from..index).unwrap_or_default(), index + len));
        }
        index += 1;
    }
    Err(drift("unterminated raw-text element — truncated body"))
}

fn skip_raw_text(html: &str, from: usize, name: &str) -> Result<usize, RealFail> {
    raw_text_content(html, from, name).map(|(_, after)| after)
}

fn is_html_ws(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0c | b'\r')
}

/// The attributes this parser reads (anchor and span/value carriers);
/// everything else is skipped without allocation. First occurrence
/// wins, as in a browser.
#[derive(Default)]
struct Attrs {
    entries: Vec<(String, String)>,
}

impl Attrs {
    fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }
}

/// Tag name (lowercased) and the read attributes. Attribute names are ASCII
/// case-insensitive; values may be double-quoted, single-quoted or
/// unquoted, and entities in them are decoded.
fn parse_tag(tag: &str) -> (String, Attrs) {
    let inner = tag
        .strip_prefix('<')
        .unwrap_or(tag)
        .strip_suffix('>')
        .unwrap_or(tag);
    let inner = inner.strip_prefix('/').unwrap_or(inner);
    let bytes = inner.as_bytes();
    let mut index = 0usize;
    while bytes
        .get(index)
        .is_some_and(|b| b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b':'))
    {
        index += 1;
    }
    let name = inner.get(..index).unwrap_or_default().to_ascii_lowercase();
    let mut attrs = Attrs::default();
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|b| is_html_ws(*b) || *b == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            continue;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|b| !is_html_ws(*b) && *b != b'=' && *b != b'/')
        {
            index += 1;
        }
        let attr_name = inner.get(name_start..index).unwrap_or_default();
        while bytes.get(index).is_some_and(|b| is_html_ws(*b)) {
            index += 1;
        }
        let mut value: Option<&str> = None;
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes.get(index).is_some_and(|b| is_html_ws(*b)) {
                index += 1;
            }
            match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let start = index + 1;
                    let rest = inner.get(start..).unwrap_or_default();
                    // tag_len already proved the quote closes.
                    let end = rest.find(*quote as char).unwrap_or(rest.len());
                    value = rest.get(..end);
                    index = start + end + 1;
                }
                Some(_) => {
                    let start = index;
                    while bytes.get(index).is_some_and(|b| !is_html_ws(*b)) {
                        index += 1;
                    }
                    value = inner.get(start..index);
                }
                None => value = Some(""),
            }
        }
        let wanted = [
            "id", "class", "name", "title", "colspan", "rowspan", "type", "value", "hidden",
            "style",
        ]
        .iter()
        .any(|key| attr_name.eq_ignore_ascii_case(key));
        if wanted && attrs.get(&attr_name.to_ascii_lowercase()).is_none() {
            attrs.entries.push((
                attr_name.to_ascii_lowercase(),
                decode_entities(value.unwrap_or_default()),
            ));
        }
    }
    (name, attrs)
}

/// Entity decoding for text and attribute values: the named entities
/// ERP pages print plus decimal/hex numeric references, each decoded
/// exactly once (`&amp;lt;` stays the literal text `&lt;`). Unknown
/// or malformed references stay literal, never invented.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    const NAMED: [(&str, char); 6] = [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&nbsp;", '\u{a0}'),
        ("&amp;", '&'),
    ];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        if let Some((entity, decoded)) = NAMED.iter().find(|(entity, _)| tail.starts_with(entity)) {
            out.push(*decoded);
            rest = tail.get(entity.len()..).unwrap_or_default();
            continue;
        }
        match numeric_entity(tail) {
            Some((decoded, len)) => {
                out.push(decoded);
                rest = tail.get(len..).unwrap_or_default();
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

/// `&#39;` / `&#x27;` at the head of `tail`: the character and the
/// reference length. Surrogates, NUL and out-of-range code points
/// are not characters a page may print, so they stay literal.
fn numeric_entity(tail: &str) -> Option<(char, usize)> {
    let body = tail.strip_prefix("&#")?;
    let (digits, radix, hex_prefix) = match body.strip_prefix(['x', 'X']) {
        Some(hex) => (hex, 16, 1),
        None => (body, 10, 0),
    };
    let end = digits.find(';')?;
    let digits = digits.get(..end)?;
    if digits.is_empty() || digits.len() > 8 {
        return None;
    }
    let code = u32::from_str_radix(digits, radix).ok()?;
    let decoded = char::from_u32(code).filter(|c| *c != '\0')?;
    // "&#" + optional 'x' + digits + ';'
    Some((decoded, 2 + hex_prefix + digits.len() + 1))
}
