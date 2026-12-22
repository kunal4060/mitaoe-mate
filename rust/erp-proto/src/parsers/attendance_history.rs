//! Attendance date-wise popup parser (course-code click on the Attendance
//! Details tab). Recon-verified columns: Date, Slot+type, Status
//! (PRESENT / ABSENT / OD).
//!
//! Two extraction paths, real first, mock as fallback:
//! - **Real HTML table (header anchor).** A table row whose cells name
//!   all three recon columns — Date, Slot (or Time), Status — anchors
//!   the popup table wherever it sits on the page; column order, extra
//!   columns (Sr. No, …), a separate Type column, title rows above the
//!   header, and other tables before it are all tolerated. Data rows
//!   are then read by header index, never by fixed position. Once a
//!   header anchors, the page is claimed: drift inside that table
//!   (blank Date/Status, duplicate anchor columns, row flood,
//!   truncation) is a loud `UnrecognisedLayout`, never a mock fallback
//!   that could mask it, and real rows are never mixed with a mock
//!   identity.
//! - **Mock fallback.** Only a body with no anchored table reaches the
//!   invented fixture format (`parsers::mock_html`); a body with
//!   neither anchor nor mock marker fails as an unrecognised layout.
//!
//! Contract (pinned by `tests/parser_attendance_history.rs`):
//! - `course_code` is the popup identity: required, trimmed, and free of
//!   control characters — it keys the popup request and the cache path,
//!   so a missing/blank/conflicting/control-bearing code is layout
//!   drift, never a payload filed under no course. On the real path the
//!   code is read from an explicit `Course Code:`/`Subject Code:` label,
//!   a `Course: CODE - Name` line, a `CODE - Name` heading above the
//!   table, or a `course_code`/`data-course-code` attribute; two
//!   different codes anywhere are a conflict, never first-wins. If a
//!   real capture shows the popup prints no code at all, this fails
//!   loudly until the signature carries the requested code — it does
//!   not invent one.
//! - Date and Status are required per row; either missing or blank is
//!   drift, not a half-blank entry. Slot, session type and course name
//!   are optional: absent, blank, or a printed placeholder (`-`, `NA`)
//!   reads as `None`, never invented. A wholly blank row, a repeated
//!   header row, and a `No records found`-style row are skipped; a
//!   recognised table with zero data rows is legitimately empty (the
//!   page spec's `LegitimatelyEmpty` policy decides cache replacement).
//! - The Slot+type cell splits into slot + session type only on a clear
//!   printed boundary (`09:00-10:00 (Theory)`, `Slot 3 - Lab`,
//!   `09:00-10:00 Theory`); otherwise the cell rides verbatim as the
//!   slot with type `None`. A separate Type column, when present, is
//!   used as printed and the slot cell stays verbatim.
//! - Dates normalise to ISO `YYYY-MM-DD` when they parse in a printed
//!   shape (`01-12-2026`, `01/12/2026`, `01-Dec-2026`, `01 Dec 2026`,
//!   already-ISO); anything else rides verbatim as printed (see
//!   `AttendanceEntry::date`), never guessed.
//! - Status classification is `AttendanceStatus::parse` (PRESENT /
//!   ABSENT / OD, case-insensitive); an unrecognised printed label
//!   stays verbatim in `label` with status `Other`, never guessed into
//!   a known status. Row order and duplicate rows are preserved.
//! - Hostile bodies fail typed, never panic: body/row/cell caps mirror
//!   the mock path, and tables inside comments or raw-text elements
//!   (script/style/…) are text, not markup.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_page_attr, mock_page_require_identity, mock_rows,
};
use crate::types::{AttendanceEntry, AttendanceHistoryData, AttendanceStatus};

pub const PAGE: &str = "attendance_history";

/// Most cells materialised for one row. The popup prints a handful of
/// columns; a wider row is some other table (ignored before the
/// anchor) or drift (loud after it).
const MAX_CELLS_PER_ROW: usize = 64;
/// Longest cell text retained. Bounded by the body cap anyway; a cell
/// past this in the anchored table is drift, not a status label.
const MAX_CELL_BYTES: usize = 64 * 1024;
/// Most attributes read from one tag (identity/colspan extraction).
const MAX_ATTRS_PER_TAG: usize = 64;

pub fn parse_attendance_history(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<AttendanceHistoryData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    match parse_real_table(html, fetched_at_unix)? {
        Some(data) => Ok(data),
        None => parse_mock(html, fetched_at_unix),
    }
}

/// The invented fixture format, unchanged: fallback for bodies with no
/// header-anchored table (today: the mock fixtures).
fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceHistoryData> {
    let mut budget = PageBudget::new();
    let mut entries = Vec::new();
    for row in mock_rows(PAGE, html, "attendance-entry", &mut budget)? {
        let label = row.require(PAGE, "status")?.to_string();
        entries.push(AttendanceEntry {
            date: row.require(PAGE, "date")?.to_string(),
            slot: row.opt_string("slot"),
            session_type: row.opt_string("session-type"),
            status: AttendanceStatus::parse(&label),
            label: Some(label),
        });
    }
    Ok(AttendanceHistoryData {
        course_code: mock_page_require_identity(PAGE, html, "course-code")?,
        course_name: mock_page_attr(html, "course-name"),
        entries,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------
// Real HTML table extraction (header anchor)
// ---------------------------------------------------------------------

/// Column indices of the anchored popup table, from its header row.
#[derive(Clone, Copy)]
struct Columns {
    date: usize,
    slot: usize,
    status: usize,
    session_type: Option<usize>,
}

enum Header {
    /// Not this popup's header row (some other table / title row).
    No,
    Yes(Columns),
    /// All three anchor columns present but one kind repeated: which
    /// Date/Slot/Status column is truth is ambiguous, never first-wins.
    Duplicate(&'static str),
}

/// Streaming scan state. Rows are judged as they close: before the
/// anchor only the current row is held (tested as a header candidate),
/// after it data rows become entries. Visible text lines and identity
/// attributes are collected for the course-code resolution at the end
/// (the identity may print below the table).
struct Scan {
    table_depth: usize,
    row: Option<RowState>,
    cell: Option<CellState>,
    anchor: Option<Columns>,
    anchor_depth: usize,
    anchor_done: bool,
    /// Table depth whose `<tfoot>` is open; footer rows are not data.
    tfoot_depth: Option<usize>,
    /// Lines flushed before the anchor header row closed; heading-style
    /// identity patterns only trust text above the table.
    anchor_line_count: usize,
    entries: Vec<AttendanceEntry>,
    lines: Vec<String>,
    line_buf: String,
    attr_codes: Vec<String>,
    truncated: bool,
    elem_stack: Vec<(String, bool)>,
    hidden_depth: usize,
}

struct RowState {
    cells: Vec<String>,
    depth: usize,
    oversized: bool,
}

struct CellState {
    buf: String,
    colspan: usize,
    rowspan: usize,
    depth: usize,
    oversized: bool,
}

impl Scan {
    fn new() -> Self {
        Self {
            table_depth: 0,
            row: None,
            cell: None,
            anchor: None,
            anchor_depth: 0,
            anchor_done: false,
            tfoot_depth: None,
            anchor_line_count: 0,
            entries: Vec::new(),
            lines: Vec::new(),
            line_buf: String::new(),
            attr_codes: Vec::new(),
            truncated: false,
            elem_stack: Vec::new(),
            hidden_depth: 0,
        }
    }

    fn feed_text(&mut self, raw: &str) {
        let text = decode_entities(raw);
        self.line_buf.push_str(&text);
        if let Some(cell) = &mut self.cell {
            if cell.buf.len() > MAX_CELL_BYTES {
                cell.oversized = true;
            } else {
                cell.buf.push_str(&text);
            }
        }
    }

    fn line_break(&mut self) {
        let line = collapse_ws(&self.line_buf);
        self.line_buf.clear();
        if !line.is_empty() {
            self.lines.push(line);
        }
    }

    fn close_cell(&mut self) {
        if let Some(cell) = self.cell.take()
            && let Some(row) = &mut self.row
        {
            if cell.oversized || cell.rowspan != 1 || row.cells.len() >= MAX_CELLS_PER_ROW {
                row.oversized = true;
            }
            if row.cells.len() < MAX_CELLS_PER_ROW {
                row.cells.push(collapse_ws(&cell.buf));
                // Colspan placeholders keep later cells at their
                // header index; expansion is capped with the row.
                let mut extra = cell.colspan.saturating_sub(1);
                while extra > 0 && row.cells.len() < MAX_CELLS_PER_ROW {
                    row.cells.push(String::new());
                    extra -= 1;
                }
                if extra > 0 {
                    row.oversized = true;
                }
            }
        }
    }

    fn close_row(&mut self) -> ErpResult<()> {
        self.close_cell();
        let Some(row) = self.row.take() else {
            return Ok(());
        };
        match self.anchor {
            None => match classify_header(&row.cells) {
                Header::No => Ok(()),
                Header::Duplicate(kind) => Err(ErpError::layout(
                    PAGE,
                    format!("attendance table header repeats the {kind} column"),
                )),
                Header::Yes(columns) => {
                    if row.oversized {
                        return Err(ErpError::layout(
                            PAGE,
                            "attendance table header row exceeds parser caps",
                        ));
                    }
                    self.line_break();
                    self.anchor_line_count = self.lines.len();
                    self.anchor = Some(columns);
                    self.anchor_depth = row.depth;
                    Ok(())
                }
            },
            Some(columns) => {
                if self.anchor_done
                    || row.depth != self.anchor_depth
                    || self.tfoot_depth == Some(row.depth)
                {
                    return Ok(());
                }
                if row.oversized {
                    return Err(ErpError::layout(
                        PAGE,
                        "attendance table row exceeds parser caps",
                    ));
                }
                self.push_data_row(columns, &row.cells)
            }
        }
    }

    fn push_data_row(&mut self, columns: Columns, cells: &[String]) -> ErpResult<()> {
        let cell = |index: usize| cells.get(index).map_or("", String::as_str).trim();
        if cells.iter().all(|c| c.trim().is_empty()) {
            return Ok(()); // wholly blank spacer row
        }
        if matches!(classify_header(cells), Header::Yes(_)) {
            return Ok(()); // header repeated mid-table (paged print)
        }
        let date_raw = cell(columns.date);
        let status_raw = cell(columns.status);
        if is_no_records_row(cells, date_raw, status_raw) {
            return Ok(());
        }
        // A banner/footer row (one printed cell spanning the table:
        // a month title, pagination) is not a data row. A lone
        // date-shaped cell in the Date column is: its missing Status
        // is drift and falls through to the required check below.
        let non_empty: Vec<(usize, &str)> = cells
            .iter()
            .enumerate()
            .map(|(i, c)| (i, c.trim()))
            .filter(|(_, c)| !c.is_empty())
            .collect();
        if let [(index, only)] = non_empty.as_slice()
            && !(*index == columns.date && parse_date_shape(only).is_some())
        {
            return Ok(());
        }
        // A printed totals row is summary, not a session.
        if matches!(normalize_header(date_raw).as_str(), "total" | "grand total") {
            return Ok(());
        }
        if date_raw.is_empty() {
            return Err(ErpError::layout(
                PAGE,
                "attendance row is missing its Date cell",
            ));
        }
        if status_raw.is_empty() {
            return Err(ErpError::layout(
                PAGE,
                "attendance row is missing its Status cell",
            ));
        }
        if self.entries.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        let type_col = columns.session_type.and_then(|index| opt_text(cell(index)));
        let (slot, session_type) = split_slot(cell(columns.slot), type_col);
        self.entries.push(AttendanceEntry {
            date: normalize_date(date_raw),
            slot,
            session_type,
            status: AttendanceStatus::parse(status_raw),
            label: Some(status_raw.to_string()),
        });
        Ok(())
    }
}

/// `Ok(None)` = no header-anchored table on this body; the caller
/// falls back to the mock format. `Err` = anchored but drifted.
fn parse_real_table(html: &str, fetched_at_unix: u64) -> ErpResult<Option<AttendanceHistoryData>> {
    let mut scan = Scan::new();
    scan_html(html, &mut scan)?;
    // EOF closes any omitted </td>/</tr> (plain HTML), unless the body
    // was cut mid-tag/comment inside the anchored table: that is a
    // truncated popup, loud rather than partial truth. Truncation
    // before the anchor, or after the anchored table closed, leaves
    // the outcome to the mock fallback / the completed table.
    if scan.truncated && scan.anchor.is_some() && !scan.anchor_done {
        return Err(ErpError::layout(
            PAGE,
            "body truncated inside the attendance table",
        ));
    }
    scan.close_row()?;
    scan.line_break();
    let Some(_columns) = scan.anchor else {
        return Ok(None);
    };
    let (course_code, course_name) = resolve_identity(&scan)?;
    Ok(Some(AttendanceHistoryData {
        course_code,
        course_name,
        entries: scan.entries,
        fetched_at_unix,
    }))
}

/// Tag-by-tag scan. No HTML parser dependency: the popup needs rows,
/// cells, visible lines and a few attributes, all with comment and
/// raw-text (script/style/textarea/title) content treated as text.
fn scan_html(html: &str, scan: &mut Scan) -> ErpResult<()> {
    let bytes = html.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let Some(lt) = find_byte(bytes, index, b'<') else {
            if scan.hidden_depth == 0 {
                scan.feed_text(html.get(index..).unwrap_or_default());
            }
            break;
        };
        if lt > index && scan.hidden_depth == 0 {
            scan.feed_text(html.get(index..lt).unwrap_or_default());
        }
        let rest = html.get(lt..).unwrap_or_default();
        if rest.starts_with("<!--") {
            match rest.find("-->") {
                Some(end) => index = lt + end + 3,
                None => {
                    scan.truncated = true;
                    break;
                }
            }
            continue;
        }
        let Some(tag) = parse_tag(rest) else {
            // Unterminated tag, or a stray '<' in text. A stray '<'
            // (next byte cannot start a tag) is literal text; a real
            // tag that never closes truncates the body.
            let next = bytes.get(lt + 1).copied();
            if next.is_some_and(|b| b.is_ascii_alphabetic() || matches!(b, b'/' | b'!' | b'?')) {
                scan.truncated = true;
                break;
            }
            if scan.hidden_depth == 0 {
                scan.feed_text("<");
            }
            index = lt + 1;
            continue;
        };
        index = lt + tag.len;
        if tag.declaration {
            continue;
        }
        if !tag.closing && is_raw_text_tag(&tag.name) && !tag.self_closing {
            // Raw-text content is text until its closing tag; a table
            // quoted inside a script invents no rows.
            match find_raw_text_end(html, index, &tag.name) {
                Some(after) => index = after,
                None => {
                    scan.truncated = true;
                    break;
                }
            }
            continue;
        }
        const VOID: [&str; 14] = [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ];
        if tag.closing {
            let was_hidden = scan.hidden_depth > 0;
            if let Some(position) = scan
                .elem_stack
                .iter()
                .rposition(|(name, _)| *name == tag.name)
            {
                scan.hidden_depth -= scan
                    .elem_stack
                    .get(position..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|(_, hidden)| *hidden)
                    .count();
                scan.elem_stack.truncate(position);
            }
            if was_hidden {
                continue;
            }
        } else {
            let self_hidden = is_hidden_attrs(&tag.attrs);
            if scan.hidden_depth > 0 || self_hidden {
                if !tag.self_closing && !VOID.contains(&tag.name.as_str()) {
                    if scan.elem_stack.len() >= 512 {
                        return Err(ErpError::layout(
                            PAGE,
                            "element nesting exceeds parser cap",
                        ));
                    }
                    scan.elem_stack.push((tag.name.clone(), self_hidden));
                    if self_hidden {
                        scan.hidden_depth += 1;
                    }
                }
                continue;
            }
            if !tag.self_closing && !VOID.contains(&tag.name.as_str()) {
                if scan.elem_stack.len() >= 512 {
                    return Err(ErpError::layout(
                        PAGE,
                        "element nesting exceeds parser cap",
                    ));
                }
                scan.elem_stack.push((tag.name.clone(), false));
            }
        }
        handle_tag(scan, &tag)?;
    }
    Ok(())
}

fn is_hidden_attrs(raw: &str) -> bool {
    let attrs = parse_attrs(raw);
    if attrs.iter().any(|(name, _)| name == "hidden") {
        return true;
    }
    if let Some((_, style)) = attrs.iter().find(|(name, _)| name == "style") {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact.contains("display:none") || compact.contains("visibility:hidden") {
            return true;
        }
    }
    attrs.iter().any(|(name, value)| {
        name == "class"
            && value.split_whitespace().any(|token| {
                matches!(
                    token.to_ascii_lowercase().as_str(),
                    "d-none" | "sr-only" | "visually-hidden" | "hidden"
                )
            })
    })
}

fn attr_rowspan(raw: &str) -> usize {
    match parse_attrs(raw).iter().find(|(name, _)| name == "rowspan") {
        None => 1,
        Some((_, value)) => value
            .trim()
            .parse::<usize>()
            .ok()
            .filter(|span| *span > 0)
            .unwrap_or(usize::MAX),
    }
}

struct Tag {
    name: String,
    closing: bool,
    self_closing: bool,
    declaration: bool,
    /// Raw attribute text between the tag name and '>'.
    attrs: String,
    /// Bytes consumed, '<' through '>' inclusive.
    len: usize,
}

/// Parse the tag at the start of `rest` (which begins with '<').
/// `None` when it never closes (unterminated quote or no '>').
fn parse_tag(rest: &str) -> Option<Tag> {
    let bytes = rest.as_bytes();
    let mut index = 1;
    let mut declaration = false;
    let mut closing = false;
    match bytes.get(index).copied() {
        Some(b'!') | Some(b'?') => declaration = true,
        Some(b'/') => {
            closing = true;
            index += 1;
        }
        _ => {}
    }
    let name_start = index;
    while bytes
        .get(index)
        .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'-')
    {
        index += 1;
    }
    let name = rest
        .get(name_start..index)
        .unwrap_or_default()
        .to_ascii_lowercase();
    // Tag end is the first '>' outside a quoted attribute value.
    let mut quote: Option<u8> = None;
    let mut end = None;
    for (offset, byte) in bytes.iter().enumerate().skip(index) {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => {
                end = Some(offset);
                break;
            }
            None => {}
        }
    }
    let end = end?;
    let attrs = rest.get(index..end).unwrap_or_default().to_string();
    let self_closing = attrs.trim_end().ends_with('/');
    Some(Tag {
        name,
        closing,
        self_closing,
        declaration,
        attrs,
        len: end + 1,
    })
}

fn handle_tag(scan: &mut Scan, tag: &Tag) -> ErpResult<()> {
    if !tag.closing {
        collect_attr_codes(scan, tag);
    }
    let block = matches!(
        tag.name.as_str(),
        "br" | "p"
            | "div"
            | "tr"
            | "li"
            | "ul"
            | "ol"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "caption"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "form"
            | "fieldset"
            | "td"
            | "th"
            | "dt"
            | "dd"
            | "hr"
            | "blockquote"
    );
    if block {
        scan.line_break();
        if tag.name == "br"
            && let Some(cell) = &mut scan.cell
        {
            cell.buf.push(' ');
        }
    }
    match (tag.name.as_str(), tag.closing) {
        ("table", false) => scan.table_depth += 1,
        ("table", true) => {
            // Close a row belonging to the table being closed, then
            // step out; stepping out of the anchored table ends it.
            if scan
                .row
                .as_ref()
                .is_some_and(|r| r.depth == scan.table_depth)
            {
                scan.close_row()?;
            }
            scan.table_depth = scan.table_depth.saturating_sub(1);
            if scan.anchor.is_some() && scan.table_depth < scan.anchor_depth {
                scan.anchor_done = true;
            }
        }
        ("tfoot", false) => scan.tfoot_depth = Some(scan.table_depth),
        ("tfoot", true) => {
            if scan.tfoot_depth == Some(scan.table_depth) {
                scan.tfoot_depth = None;
            }
        }
        ("tr", false) => {
            match &scan.row {
                // Omitted </tr>: a sibling row closes the open one.
                Some(row) if row.depth == scan.table_depth => scan.close_row()?,
                // A row of a table nested inside a cell: its text
                // still lands in the enclosing cell, its cells don't.
                Some(_) => return Ok(()),
                None => {}
            }
            scan.row = Some(RowState {
                cells: Vec::new(),
                depth: scan.table_depth,
                oversized: false,
            });
        }
        ("tr", true) => {
            if scan
                .row
                .as_ref()
                .is_some_and(|r| r.depth == scan.table_depth)
            {
                scan.close_row()?;
            }
        }
        ("td" | "th", false) => {
            let in_row = scan
                .row
                .as_ref()
                .is_some_and(|r| r.depth == scan.table_depth);
            if in_row {
                scan.close_cell();
                scan.cell = Some(CellState {
                    buf: String::new(),
                    colspan: attr_usize(&tag.attrs, "colspan").unwrap_or(1),
                    rowspan: attr_rowspan(&tag.attrs),
                    depth: scan.table_depth,
                    oversized: false,
                });
            } else if let Some(cell) = &mut scan.cell {
                cell.buf.push(' ');
            }
        }
        ("td" | "th", true)
            if scan
                .cell
                .as_ref()
                .is_some_and(|c| c.depth == scan.table_depth) =>
        {
            scan.close_cell();
        }
        _ => {}
    }
    Ok(())
}

fn is_raw_text_tag(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "textarea"
            | "title"
            | "xmp"
            | "iframe"
            | "noembed"
            | "noframes"
            | "template"
            | "noscript"
            | "select"
    )
}

/// Index just past the raw-text element's closing tag.
fn find_raw_text_end(html: &str, from: usize, name: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = from;
    while let Some(lt) = find_byte(bytes, index, b'<') {
        let rest = html.get(lt..).unwrap_or_default();
        let after_slash = rest.get(2..).unwrap_or_default();
        if rest.starts_with("</")
            && after_slash
                .get(..name.len())
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
            && after_slash.get(name.len()..).is_none_or(|tail| {
                tail.starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
            })
        {
            let tag = parse_tag(rest)?;
            return Some(lt + tag.len);
        }
        index = lt + 1;
    }
    None
}

fn find_byte(bytes: &[u8], from: usize, needle: u8) -> Option<usize> {
    bytes
        .get(from..)?
        .iter()
        .position(|b| *b == needle)
        .map(|pos| from + pos)
}

// ---------------------------------------------------------------------
// Attributes (identity + colspan only)
// ---------------------------------------------------------------------

/// `(name, value)` pairs from raw attribute text, names lowercased,
/// values entity-decoded. Capped; a tag past the cap simply stops
/// contributing attributes (identity then fails loudly if absent).
fn parse_attrs(raw: &str) -> Vec<(String, String)> {
    let bytes = raw.as_bytes();
    let mut attrs = Vec::new();
    let mut index = 0;
    while index < bytes.len() && attrs.len() < MAX_ATTRS_PER_TAG {
        while bytes
            .get(index)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|b| !b.is_ascii_whitespace() && *b != b'=' && *b != b'/')
        {
            index += 1;
        }
        let name = raw
            .get(name_start..index)
            .unwrap_or_default()
            .to_ascii_lowercase();
        while bytes.get(index).is_some_and(|b| b.is_ascii_whitespace()) {
            index += 1;
        }
        let mut value = String::new();
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes.get(index).is_some_and(|b| b.is_ascii_whitespace()) {
                index += 1;
            }
            match bytes.get(index).copied() {
                Some(quote @ (b'"' | b'\'')) => {
                    index += 1;
                    let value_start = index;
                    while bytes.get(index).is_some_and(|b| *b != quote) {
                        index += 1;
                    }
                    value = decode_entities(raw.get(value_start..index).unwrap_or_default());
                    index = index.saturating_add(1);
                }
                Some(_) => {
                    let value_start = index;
                    while bytes.get(index).is_some_and(|b| !b.is_ascii_whitespace()) {
                        index += 1;
                    }
                    value = decode_entities(raw.get(value_start..index).unwrap_or_default());
                }
                None => {}
            }
        }
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    attrs
}

fn attr_usize(raw: &str, wanted: &str) -> Option<usize> {
    parse_attrs(raw)
        .iter()
        .find(|(name, _)| name == wanted)
        .and_then(|(_, value)| value.trim().parse::<usize>().ok())
        .filter(|value| *value >= 1)
}

/// Identity-bearing attributes: `data-course-code` on any element, or
/// a hidden form field named for the course/subject code. The mock
/// format's `data-mock-*` attributes are explicitly not real identity.
fn collect_attr_codes(scan: &mut Scan, tag: &Tag) {
    const CODE_ATTRS: &[&str] = &[
        "data-course-code",
        "course-code",
        "course_code",
        "data-subject-code",
        "subject-code",
        "subject_code",
    ];
    const CODE_FIELDS: &[&str] = &[
        "course_code",
        "coursecode",
        "course-code",
        "subject_code",
        "subjectcode",
        "subject-code",
    ];
    let attrs = parse_attrs(&tag.attrs);
    if tag.name == "input"
        && attrs.iter().any(|(name, value)| {
            name == "type" && value.trim().eq_ignore_ascii_case("password")
        })
    {
        return;
    }
    for (name, value) in &attrs {
        if CODE_ATTRS.contains(&name.as_str()) && !value.trim().is_empty() {
            scan.attr_codes.push(value.trim().to_string());
        }
    }
    // Only a hidden field carries identity this way (see doc
    // above): a password/text input named for the code holds a
    // credential or user typing, never the popup identity.
    let hidden_input = tag.name == "input"
        && attrs
            .iter()
            .any(|(name, value)| name == "type" && value.trim().eq_ignore_ascii_case("hidden"));
    if hidden_input {
        let field_named = attrs.iter().any(|(name, value)| {
            (name == "name" || name == "id")
                && CODE_FIELDS.contains(&value.trim().to_ascii_lowercase().as_str())
        });
        if field_named {
            for (name, value) in &attrs {
                if name == "value" && !value.trim().is_empty() {
                    scan.attr_codes.push(value.trim().to_string());
                }
            }
        }
    }
}

// ---------------------------------------------------------------------
// Header classification
// ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum ColumnKind {
    Date,
    Slot,
    Status,
    Type,
    Other,
}

fn classify_header(cells: &[String]) -> Header {
    let mut found: Vec<(ColumnKind, usize)> = Vec::new();
    for (index, cell) in cells.iter().enumerate() {
        let kind = column_kind(cell);
        if kind != ColumnKind::Other {
            found.push((kind, index));
        }
    }
    let count = |kind: ColumnKind| found.iter().filter(|(k, _)| *k == kind).count();
    let at = |kind: ColumnKind| found.iter().find(|(k, _)| *k == kind).map(|(_, i)| *i);
    let (dates, slots, statuses, types) = (
        count(ColumnKind::Date),
        count(ColumnKind::Slot),
        count(ColumnKind::Status),
        count(ColumnKind::Type),
    );
    if dates == 0 || slots == 0 || statuses == 0 {
        return Header::No;
    }
    for (n, label) in [
        (dates, "Date"),
        (slots, "Slot"),
        (statuses, "Status"),
        (types, "Type"),
    ] {
        if n > 1 {
            return Header::Duplicate(label);
        }
    }
    match (
        at(ColumnKind::Date),
        at(ColumnKind::Slot),
        at(ColumnKind::Status),
    ) {
        (Some(date), Some(slot), Some(status)) => Header::Yes(Columns {
            date,
            slot,
            status,
            session_type: at(ColumnKind::Type),
        }),
        _ => Header::No,
    }
}

fn column_kind(cell: &str) -> ColumnKind {
    let norm = normalize_header(cell);
    let has = |word: &str| norm.split(' ').any(|w| w == word);
    if has("date") && !has("status") {
        ColumnKind::Date
    } else if has("status") || norm == "attendance" {
        ColumnKind::Status
    } else if has("slot")
        || has("timing")
        || matches!(
            norm.as_str(),
            "time" | "lecture time" | "class time" | "session time"
        )
    {
        // "Slot+type" / "Slot / Type" land here: the slot column that
        // also carries the type, split per row.
        ColumnKind::Slot
    } else if has("type") {
        ColumnKind::Type
    } else {
        ColumnKind::Other
    }
}

/// Lowercase, punctuation to spaces, collapsed: `Slot+Type` and
/// `Slot / Type` both read `slot type`; sort arrows vanish.
fn normalize_header(cell: &str) -> String {
    let mapped: String = cell
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                ' '
            }
        })
        .collect();
    collapse_ws(&mapped)
}

fn is_no_records_row(cells: &[String], date_raw: &str, status_raw: &str) -> bool {
    let phrase = |text: &str| {
        let norm = normalize_header(text);
        [
            "no record",
            "no records",
            "no data",
            "no attendance",
            "no entries",
            "no entry",
            "no lectures",
            "no classes",
        ]
        .iter()
        .any(|p| norm.starts_with(p))
    };
    let non_empty: Vec<&str> = cells
        .iter()
        .map(|c| c.trim())
        .filter(|c| !c.is_empty())
        .collect();
    match non_empty.as_slice() {
        [only] => phrase(only),
        _ => status_raw.is_empty() && phrase(date_raw),
    }
}

// ---------------------------------------------------------------------
// Identity (course code / name) from visible lines + attributes
// ---------------------------------------------------------------------

fn resolve_identity(scan: &Scan) -> ErpResult<(String, Option<String>)> {
    let mut codes: Vec<String> = Vec::new();
    let mut explicit_names: Vec<String> = Vec::new();
    let mut derived_names: Vec<String> = Vec::new();

    for raw in &scan.attr_codes {
        match valid_explicit_code(raw) {
            Some(code) => codes.push(code),
            None => {
                return Err(ErpError::layout(
                    PAGE,
                    "course-code attribute is not a usable course code",
                ));
            }
        }
    }

    for (index, line) in scan.lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        let next_line = scan.lines.get(index + 1).map(String::as_str);
        if let Some(rest) = label_rest(line, &lower, &["course code", "subject code"]) {
            let value = if rest.is_empty() {
                // Label cell, value cell on the next line — unless
                // that line is another label or the table header,
                // which is a missing value, not a code named "Date".
                match next_line {
                    Some(next) if !is_label_or_header_line(next) => next,
                    _ => "",
                }
            } else {
                rest
            };
            let (token, tail) = split_first_token(value);
            match valid_explicit_code(token) {
                Some(code) => {
                    codes.push(code);
                    if let Some(name) = separator_tail(tail) {
                        derived_names.push(name);
                    }
                }
                None => {
                    return Err(ErpError::layout(
                        PAGE,
                        "Course Code label has no usable course code",
                    ));
                }
            }
            continue;
        }
        if let Some(rest) = label_rest(
            line,
            &lower,
            &[
                "course name",
                "subject name",
                "course title",
                "subject title",
            ],
        ) {
            let value = if rest.is_empty() {
                match next_line {
                    Some(next) if !is_label_or_header_line(next) => next,
                    _ => "",
                }
            } else {
                rest
            };
            if let Some(name) = valid_name(value) {
                explicit_names.push(name);
            }
            continue;
        }
        if let Some(rest) = label_rest(line, &lower, &["course", "subject"]) {
            // `Course: CODE - Name`, `Course: CODE`, or `Course: Name`.
            // A qualifier word instead (`Course Type: Theory`) is a
            // different label, not this one: require punctuation right
            // after the label, or a code-shaped first token.
            let label_len = if lower.starts_with("course") { 6 } else { 7 };
            let punctuated = line
                .get(label_len..)
                .is_some_and(|t| t.starts_with([':', '-', '=', '|']));
            let (first, _) = split_first_token(rest);
            if !rest.is_empty() && (punctuated || valid_heading_code(first).is_some()) {
                let (head, tail) = split_separator(rest);
                if let Some(code) = valid_heading_code(head.trim()) {
                    codes.push(code);
                    if let Some(name) = tail.and_then(valid_name) {
                        derived_names.push(name);
                    }
                } else if let Some(name) = valid_name(rest) {
                    derived_names.push(name);
                }
            }
            continue;
        }
        // Heading shapes only above the anchored table, where the
        // popup title prints; the same shape in a data cell below is
        // data, not identity.
        if index < scan.anchor_line_count
            && let Some((code, name)) = heading_identity(line, &lower)
        {
            codes.push(code);
            if let Some(name) = name {
                derived_names.push(name);
            }
        }
    }

    codes.sort();
    codes.dedup();
    let code = match codes.as_slice() {
        [only] => only.clone(),
        [] => {
            return Err(ErpError::layout(
                PAGE,
                "attendance table found but no course code identity on the page",
            ));
        }
        _ => {
            return Err(ErpError::layout(
                PAGE,
                "conflicting course codes on the attendance popup",
            ));
        }
    };
    // Names follow the code's rule: agreeing repeats are one
    // name, conflicting prints are ambiguous — withheld (`None`)
    // rather than first-wins, which could label this course's
    // history with another course's name.
    let unanimous = |names: Vec<String>| -> Option<String> {
        let mut found: Option<String> = None;
        for name in names {
            match &found {
                None => found = Some(name),
                Some(existing) if *existing == name => {}
                Some(_) => return None,
            }
        }
        found
    };
    let name = if explicit_names.is_empty() {
        unanimous(derived_names)
    } else {
        unanimous(explicit_names)
    };
    Ok((code, name))
}

fn is_label_or_header_line(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    label_rest(
        line,
        &lower,
        &[
            "course code",
            "subject code",
            "course name",
            "subject name",
            "course title",
            "subject title",
            "course",
            "subject",
        ],
    )
    .is_some()
        || matches!(
            normalize_header(line).as_str(),
            "date" | "slot" | "status" | "type" | "attendance" | "sr no" | "s no"
        )
}

/// If `line` starts with one of `labels` (case-insensitive) followed by
/// a separator or end-of-line, the remainder after label+separator.
/// Label-at-start only: a sentence mentioning a course code mid-line
/// is prose, not the popup identity.
fn label_rest<'a>(line: &'a str, lower: &str, labels: &[&str]) -> Option<&'a str> {
    for label in labels {
        if let Some(tail) = lower.strip_prefix(label) {
            // The label must end at a word boundary: "courses" is not
            // the "course" label, "course codex" is not "course code".
            let boundary = tail.is_empty() || tail.starts_with(|c: char| !c.is_alphanumeric());
            if boundary {
                let rest = line.get(label.len()..).unwrap_or_default();
                return Some(rest.trim_start_matches(|c: char| {
                    c.is_whitespace() || matches!(c, ':' | '-' | '=' | '|' | '–' | '—')
                }));
            }
        }
    }
    None
}

/// `CODE - Name` / `CODE : Name` / `Attendance History - CODE (Name)`.
fn heading_identity(line: &str, lower: &str) -> Option<(String, Option<String>)> {
    let (head, tail) = split_separator(line);
    // Separator required: without one the head is the whole line, and
    // a lone code-shaped line is not identity (see below).
    if tail.is_some()
        && let Some(code) = valid_heading_code(head.trim())
    {
        let name = tail.and_then(|t| valid_name(strip_parens(t.trim())));
        return Some((code, name));
    }
    if lower.contains("attendance") {
        // Title first, code after a separator, name optionally in
        // parentheses: `Attendance History - MOCK301 (Data Structures)`.
        for segment in line.split(['-', ':', '|']) {
            let segment = segment.trim();
            let (token, rest) = split_first_token(segment);
            if let Some(code) = valid_heading_code(token) {
                let name = valid_name(strip_parens(rest.trim()));
                return Some((code, name));
            }
        }
    }
    // No lone-code pattern: a bare code-shaped line is as likely a
    // cell of some other table on the page as the popup title, and
    // guessing it would misfile or conflict. A code alone needs an
    // explicit label or attribute (handled by the caller).
    None
}

fn strip_parens(text: &str) -> &str {
    text.strip_prefix('(')
        .and_then(|t| t.strip_suffix(')'))
        .unwrap_or(text)
}

/// Split at the first spaced separator (` - `, ` : `, ` | `).
fn split_separator(text: &str) -> (&str, Option<&str>) {
    for sep in [" - ", " : ", " | ", " – ", " — "] {
        if let Some(pos) = text.find(sep) {
            return (
                text.get(..pos).unwrap_or_default(),
                text.get(pos + sep.len()..),
            );
        }
    }
    (text, None)
}

fn split_first_token(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.find(char::is_whitespace) {
        Some(pos) => (
            text.get(..pos).unwrap_or_default(),
            text.get(pos..).unwrap_or_default().trim_start(),
        ),
        None => (text, ""),
    }
}

/// The ` - Name` tail after a code token, when present.
fn separator_tail(tail: &str) -> Option<String> {
    let tail = tail.trim_start();
    let rest = tail.strip_prefix(|c: char| matches!(c, '-' | ':' | '|' | '–' | '—'))?;
    valid_name(strip_parens(rest.trim()))
}

/// A code behind an explicit label/attribute: strong evidence, so the
/// shape check is loose — but never controls, spaces, or punctuation
/// soup, since the code keys requests and cache paths.
fn valid_explicit_code(raw: &str) -> Option<String> {
    let token = raw.trim().trim_matches(|c: char| {
        matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | ',' | ';' | '|' | ':'
        )
    });
    if token.len() < 2 || token.len() > 32 {
        return None;
    }
    if !token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return None;
    }
    if !token.chars().any(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(token.to_string())
}

/// A code inferred from a heading shape: stricter, letter-first with
/// at least one digit (`MOCK301`, `CSE1005`), so a title word or a
/// date can never pose as the identity.
fn valid_heading_code(raw: &str) -> Option<String> {
    let code = valid_explicit_code(raw)?;
    if code.len() < 3 || code.len() > 16 {
        return None;
    }
    let mut chars = code.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    if !code.chars().any(|c| c.is_ascii_digit()) || !code.chars().any(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(code)
}

fn valid_name(raw: &str) -> Option<String> {
    let name = collapse_ws(raw);
    if name.is_empty() || name.chars().count() > 200 || opt_text(&name).is_none() {
        return None;
    }
    Some(name)
}

// ---------------------------------------------------------------------
// Cell value shaping
// ---------------------------------------------------------------------

/// Optional printed text: blank or a placeholder dash/NA is absent.
fn opt_text(raw: &str) -> Option<String> {
    let text = raw.trim();
    if text.is_empty()
        || matches!(text, "-" | "–" | "—")
        || text.eq_ignore_ascii_case("na")
        || text.eq_ignore_ascii_case("n/a")
        || text.eq_ignore_ascii_case("null")
    {
        None
    } else {
        Some(text.to_string())
    }
}

const KNOWN_TYPES: &[&str] = &[
    "theory",
    "lab",
    "practical",
    "tutorial",
    "lecture",
    "seminar",
    "workshop",
];

fn split_slot(cell: &str, type_col: Option<String>) -> (Option<String>, Option<String>) {
    let Some(text) = opt_text(cell) else {
        return (None, type_col);
    };
    if type_col.is_some() {
        return (Some(text), type_col);
    }
    // `09:00-10:00 (Theory)` — parenthesised alphabetic suffix.
    if let Some(open) = text.rfind('(')
        && text.ends_with(')')
    {
        let head = text.get(..open).unwrap_or_default().trim();
        let inner = text
            .get(open + 1..text.len().saturating_sub(1))
            .unwrap_or_default()
            .trim();
        if !head.is_empty()
            && !inner.is_empty()
            && inner.chars().count() <= 40
            && inner
                .chars()
                .all(|c| c.is_alphabetic() || c.is_whitespace())
        {
            return (Some(head.to_string()), Some(inner.to_string()));
        }
    }
    // `Slot 3 - Lab`, `09:00-10:00 / Theory` — spaced separator with a
    // type-shaped suffix. The unspaced hyphen in a time range never
    // splits.
    for sep in [" - ", " / ", " | "] {
        if let Some(pos) = text.rfind(sep) {
            let head = text.get(..pos).unwrap_or_default().trim();
            let tail = text.get(pos + sep.len()..).unwrap_or_default().trim();
            let tail_is_type = KNOWN_TYPES.iter().any(|t| tail.eq_ignore_ascii_case(t))
                || (tail.split_whitespace().count() <= 3
                    && tail.chars().all(|c| c.is_alphabetic() || c.is_whitespace())
                    && head.chars().any(|c| c.is_ascii_digit()));
            if !head.is_empty() && tail_is_type {
                return (Some(head.to_string()), Some(tail.to_string()));
            }
        }
    }
    // `09:00-10:00 Theory` — trailing known type word.
    if let Some(pos) = text.rfind(char::is_whitespace) {
        let head = text.get(..pos).unwrap_or_default().trim();
        let tail = text.get(pos..).unwrap_or_default().trim();
        if !head.is_empty()
            && KNOWN_TYPES.iter().any(|t| tail.eq_ignore_ascii_case(t))
            && (head.chars().any(|c| c.is_ascii_digit())
                || head.to_ascii_lowercase().contains("slot"))
        {
            return (Some(head.to_string()), Some(tail.to_string()));
        }
    }
    (Some(text), None)
}

/// ISO when the printed date parses in a known shape, else verbatim.
fn normalize_date(raw: &str) -> String {
    let text = raw.trim();
    if let Some(iso) = parse_date_shape(text) {
        return iso;
    }
    // `Tuesday, 01-12-2026` / `01-12-2026 09:00`: one date-shaped
    // token among weekday/time tokens still normalises; anything
    // richer rides verbatim rather than dropping printed context.
    let mut found: Option<String> = None;
    for token in text.split_whitespace() {
        let token = token.trim_matches(|c: char| matches!(c, ',' | '(' | ')' | ';'));
        if let Some(iso) = parse_date_shape(token) {
            if found.is_some() {
                return text.to_string();
            }
            found = Some(iso);
        } else if !token.chars().all(|c| c.is_alphabetic()) && !is_time_shape(token) {
            return text.to_string();
        }
    }
    found.unwrap_or_else(|| text.to_string())
}

fn is_time_shape(token: &str) -> bool {
    let parts: Vec<&str> = token.split(':').collect();
    (parts.len() == 2 || parts.len() == 3)
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn parse_date_shape(text: &str) -> Option<String> {
    let cleaned = text.replace(',', " ");
    let parts: Vec<&str> = cleaned
        .split(['-', '/', '.', ' '])
        .filter(|p| !p.is_empty())
        .collect();
    let [a, b, c] = parts.as_slice() else {
        return None;
    };
    let num = |part: &str| -> Option<u32> {
        if part.is_empty() || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    let month_name = |part: &str| -> Option<u32> {
        let head: String = part
            .chars()
            .take(3)
            .collect::<String>()
            .to_ascii_lowercase();
        [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ]
        .iter()
        .position(|m| *m == head)
        .map(|i| i as u32 + 1)
    };
    let (year, month, day) = if a.len() == 4 && num(a).is_some() {
        (num(a)?, num(b).or_else(|| month_name(b))?, num(c)?)
    } else if let Some(month) = month_name(b) {
        (num(c)?, month, num(a)?)
    } else if let Some(month) = month_name(a) {
        (num(c)?, month, num(b)?)
    } else {
        (num(c)?, num(b)?, num(a)?)
    };
    let year = if year < 100 { year + 2000 } else { year };
    if !(1900..=2100).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    if day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 => 29,
        2 => 28,
        _ => 0,
    }
}

// ---------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------

fn collapse_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let (decoded, consumed) = match decode_entity(tail) {
            Some(pair) => pair,
            None => (None, 1),
        };
        match decoded {
            Some(c) => out.push(c),
            None => out.push('&'),
        }
        rest = tail.get(consumed..).unwrap_or_default();
    }
    out.push_str(rest);
    out
}

/// One entity at the start of `tail` (which begins with '&'):
/// `(char, bytes consumed)`, or `None` for a literal ampersand.
fn decode_entity(tail: &str) -> Option<(Option<char>, usize)> {
    const NAMED: &[(&str, char)] = &[
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&nbsp;", ' '),
    ];
    for (entity, c) in NAMED {
        if tail.starts_with(entity) {
            return Some((Some(*c), entity.len()));
        }
    }
    let numeric = tail.strip_prefix("&#")?;
    let (digits, radix, prefix_len) = match numeric
        .strip_prefix('x')
        .or_else(|| numeric.strip_prefix('X'))
    {
        Some(hex) => (hex, 16, 3),
        None => (numeric, 10, 2),
    };
    let end = digits.find(';')?;
    if end == 0 || end > 8 {
        return None;
    }
    let value = u32::from_str_radix(digits.get(..end)?, radix).ok()?;
    let c = char::from_u32(value).filter(|c| !c.is_control() || c.is_whitespace());
    Some((c, prefix_len + end + 1))
}
