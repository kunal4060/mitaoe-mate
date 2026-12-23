//! Class Time Table parser (dashboard Mon–Sat grid). Slot + course
//! code only — no faculty, no room, no course name is ever carried,
//! even if a drifted table prints such columns.
//!
//! Real structure (22 Dec 2026, `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`):
//! the dashboard Class Time Table widget is a grid — headers
//! `[Time | Day | Monday..Saturday]`, seven time-slot rows, course
//! codes in the weekday cells — so one slot is parsed per
//! (time label, weekday, code) cell. The `Day` header column carries
//! no slot data and is ignored whatever its cells print; a grid
//! without it (`[Time | Monday..Saturday]`) is the same shape. There
//! is no Sunday column in the real grid, so a Sunday column header
//! is layout drift, exactly as a Sunday row is in the mock/dashboard
//! row shape. Today's Time Table (`[Slot | CCode]`) is the dashboard
//! parser's grain and is never read as class slots here. A
//! `My Time Table` menu item exists (Academic > Student Related)
//! but that page's shape has not been captured, so no shape is
//! assumed for it: only the verified dashboard grid is recognised.
//! An earlier check found both widgets headers-only, so a
//! headers-only grid (or the widget heading alone) is a legitimate
//! empty timetable, not drift (the page spec's `LegitimatelyEmpty`
//! policy governs cache replacement). A body with neither anchor (a
//! login bounce, a maintenance page, another widget alone) is still
//! layout drift, never a silent empty timetable. Semester/session
//! are not read from real HTML: no verified label exists to anchor
//! them, so they stay `None` rather than being guessed. The mock
//! fixture format remains as a fallback (`parsers::mod` docs).

use std::collections::HashMap;

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, has_mock_marker, mock_page_attr, mock_rows,
    parse_slot_range, short,
};
use crate::types::{TimetableData, TimetableSlot, Weekday};

pub const PAGE: &str = "timetable";

/// A Class Time Table weekday. The grid is recon-verified Mon–Sat
/// with no Sunday column: a Sunday row (mock/dashboard row shape)
/// is drift (a shifted day column, another widget's rows), not a
/// class to store — the Mon–Sat screens have no Sunday column to
/// render it in, so storing it would silently drop the row at
/// display time instead of failing loudly here. The real-HTML grid
/// path applies the same rule to a Sunday column header. Shared
/// with the dashboard's copy of the same grid; signature is part of
/// that sharing and must not change without the dashboard parser.
pub(crate) fn parse_class_weekday(page: &str, day_raw: &str) -> ErpResult<Weekday> {
    // `short`: layout errors are displayed/logged, and the raw
    // cell is page-controlled up to the cell-size cap.
    match Weekday::parse(day_raw) {
        Some(Weekday::Sun) => Err(ErpError::layout(
            page,
            format!(
                "Sunday row in the Mon-Sat class timetable: {:?}",
                short(day_raw)
            ),
        )),
        Some(weekday) => Ok(weekday),
        None => Err(ErpError::layout(
            page,
            format!("unknown weekday: {:?}", short(day_raw)),
        )),
    }
}

/// Identity of one grid cell's slot within a weekday: the derived
/// time range when the label parses as one (so `09:00-10:00`,
/// `9:00 - 10:00` and the en-dash spelling are the same cell), else
/// the verbatim named label (`Slot 1`). A named label is never
/// equated with a time range or a differently-cased name — that
/// equivalence is not recon-verified, so inventing it could merge
/// two real cells.
#[derive(PartialEq, Eq, Hash)]
pub(crate) enum SlotKey {
    Range(u16, u16),
    Label(String),
}

fn slot_key(slot: &TimetableSlot) -> SlotKey {
    match (slot.start_min, slot.end_min) {
        (Some(start), Some(end)) => SlotKey::Range(start, end),
        _ => SlotKey::Label(slot.slot_label.clone()),
    }
}

/// Appends one class-timetable slot, collapsing duplicate cells.
/// The grid holds one course per (weekday, slot) cell, so — the
/// same rule `mock_html` applies to duplicate attributes and page
/// values — an agreeing duplicate (same cell, same course code: a
/// double-printed widget row) keeps the first row, verbatim label
/// included, while a conflicting duplicate (same cell, different
/// course code) is layout drift: both cannot be the class in that
/// cell, and silently keeping either would show a wrong timetable
/// instead of failing loudly and keeping the good cache. Shared
/// with the dashboard's copy of the same grid; signature is part of
/// that sharing and must not change without the dashboard parser.
pub(crate) fn push_class_slot(
    page: &str,
    slots: &mut Vec<TimetableSlot>,
    seen: &mut HashMap<(Weekday, SlotKey), String>,
    slot: TimetableSlot,
) -> ErpResult<()> {
    // Slot label and course code key the cache/join: control
    // characters make an identity no later fetch may use. The
    // values are never echoed.
    if slot.slot_label.chars().any(char::is_control)
        || slot.course_code.chars().any(char::is_control)
    {
        return Err(ErpError::layout(
            page,
            "timetable slot identity contains control characters",
        ));
    }
    let key = (slot.weekday, slot_key(&slot));
    match seen.get(&key) {
        Some(existing) if *existing == slot.course_code => Ok(()),
        Some(existing) => Err(ErpError::layout(
            page,
            format!(
                "conflicting duplicate timetable slot: {:?} {:?} is both {:?} and {:?}",
                slot.weekday,
                short(&slot.slot_label),
                short(existing),
                short(&slot.course_code),
            ),
        )),
        None => {
            seen.insert(key, slot.course_code.clone());
            slots.push(slot);
            Ok(())
        }
    }
}

pub fn parse_timetable(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    // Mock fixtures keep their exact contract; anything else is a
    // real dashboard body and goes through the header-anchor path.
    if has_mock_marker(html) {
        return parse_timetable_mock(html, fetched_at_unix);
    }
    parse_timetable_real(html, fetched_at_unix)
}

fn parse_timetable_mock(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    let mut budget = PageBudget::new();
    let mut slots = Vec::new();
    let mut seen = HashMap::new();
    for row in mock_rows(PAGE, html, "timetable", &mut budget)? {
        let weekday = parse_class_weekday(PAGE, row.require(PAGE, "day")?)?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        push_class_slot(
            PAGE,
            &mut slots,
            &mut seen,
            TimetableSlot {
                weekday,
                slot_label,
                start_min,
                end_min,
                course_code: row.require_identity(PAGE, "code")?.to_string(),
                // Not in the ERP grid; name comes from a Course Registered
                // join, faculty/room are absent from the ERP entirely.
                course_name: None,
                faculty: None,
                room: None,
            },
        )?;
    }
    Ok(TimetableData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        slots,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real dashboard HTML: header-anchored grid extraction.
//
// No HTML-parser dependency exists in this crate, so this is a small
// bounded tag scanner in the same spirit as `mock_html`: no panics on
// hostile input, hard caps charged before allocation, comments and
// raw-text elements (script/style/…) are text, never markup. It
// extracts every table row on the page (the dashboard carries many
// widgets) plus the visible text, and the anchor logic below picks
// out only the Class Time Table table.
// ---------------------------------------------------------------------------

/// Most cells materialised from one real page, all tables combined.
/// The row cap alone still allows 10k rows × 64 cells of strings.
const MAX_TOTAL_CELLS: usize = 100_000;
/// Most cells in one row (a real widget prints a handful of columns).
const MAX_CELLS_PER_ROW: usize = 64;
/// Longest raw cell text, in bytes — the same bound `mock_html`
/// puts on one attribute value.
const MAX_CELL_BYTES: usize = 64 * 1024;

/// One extracted `<tr>`: cleaned cell texts and the table it sat in,
/// so rows are only ever read against their own table's header.
struct HtmlRow {
    table: usize,
    cells: Vec<String>,
    header_cells: Vec<bool>,
    has_rowspan: bool,
}

#[derive(Default)]
struct Scanner {
    rows: Vec<HtmlRow>,
    total_cells: usize,
    table_stack: Vec<usize>,
    next_table: usize,
    current_row: Option<HtmlRow>,
    current_cell: Option<String>,
    /// `colspan` of the cell being read: a merged cell occupies each
    /// column it spans, or every following weekday shifts a day.
    current_colspan: usize,
    current_rowspan: usize,
    current_cell_header: bool,
    /// Visible page text (tags become spaces). Bounded by the body cap.
    visible: String,
    /// Text inside heading elements only: the empty-widget anchor
    /// must be a heading, never nav/link text naming the widget on
    /// some other page (that read as a silent empty timetable).
    heading_visible: String,
    heading_depth: usize,
}

impl Scanner {
    fn current_table(&self) -> usize {
        self.table_stack.last().copied().unwrap_or(0)
    }

    fn push_text(&mut self, text: &str) {
        self.visible.push_str(text);
        if self.heading_depth > 0 {
            self.heading_visible.push_str(text);
        }
        if let Some(cell) = &mut self.current_cell {
            cell.push_str(text);
        }
    }

    fn finish_cell(&mut self) -> ErpResult<()> {
        let Some(raw) = self.current_cell.take() else {
            return Ok(());
        };
        let Some(row) = &mut self.current_row else {
            return Ok(());
        };
        if raw.len() > MAX_CELL_BYTES {
            return Err(ErpError::layout(
                PAGE,
                format!("timetable cell exceeds {MAX_CELL_BYTES} byte parser cap"),
            ));
        }
        let colspan = self.current_colspan.clamp(1, MAX_CELLS_PER_ROW);
        if row.cells.len() + colspan > MAX_CELLS_PER_ROW
            || self.total_cells + colspan > MAX_TOTAL_CELLS
        {
            return Err(ErpError::layout(
                PAGE,
                "too many table cells on one page — refusing unbounded parse",
            ));
        }
        self.total_cells += colspan;
        if self.current_rowspan > 1 {
            row.has_rowspan = true;
        }
        let text = clean_cell_text(&raw);
        for _ in 0..colspan {
            row.cells.push(text.clone());
            row.header_cells.push(self.current_cell_header);
        }
        Ok(())
    }

    fn finish_row(&mut self) -> ErpResult<()> {
        self.finish_cell()?;
        if let Some(row) = self.current_row.take() {
            if self.rows.len() >= MAX_ROWS {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "more than {MAX_ROWS} table rows on one page — refusing unbounded parse"
                    ),
                ));
            }
            self.rows.push(row);
        }
        Ok(())
    }

    fn start_row(&mut self) -> ErpResult<()> {
        // An unclosed previous row (or a layout-table row wrapping
        // this widget) ends here; its cells so far are kept under
        // its own table id and never mixed into this row.
        self.finish_row()?;
        let table = self.current_table();
        self.current_row = Some(HtmlRow {
            table,
            cells: Vec::new(),
            header_cells: Vec::new(),
            has_rowspan: false,
        });
        Ok(())
    }

    fn start_cell(&mut self, colspan: usize, rowspan: usize, header: bool) -> ErpResult<()> {
        if self.current_row.is_none() {
            self.start_row()?;
        }
        self.finish_cell()?;
        self.current_cell = Some(String::new());
        self.current_colspan = colspan;
        self.current_rowspan = rowspan;
        self.current_cell_header = header;
        Ok(())
    }
}

/// Cell text as rendered: entities decoded, whitespace runs
/// (including `&nbsp;` padding) collapsed to one space, trimmed.
/// The slot label stays verbatim apart from that rendering
/// whitespace, exactly as a browser would show it.
fn clean_cell_text(raw: &str) -> String {
    decode_entities(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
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
        // An entity is short; a far-away ';' is plain text.
        let entity = tail.get(..tail.len().min(12)).and_then(|head| {
            head.find(';')
                .map(|end| tail.get(..=end).unwrap_or_default())
        });
        let decoded = entity.and_then(|entity| {
            let body = entity.get(1..entity.len() - 1)?;
            match body {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some('\u{a0}'),
                _ => {
                    let code = if let Some(hex) =
                        body.strip_prefix("#x").or_else(|| body.strip_prefix("#X"))
                    {
                        u32::from_str_radix(hex, 16).ok()?
                    } else {
                        let decimal = body.strip_prefix('#')?;
                        decimal.parse::<u32>().ok()?
                    };
                    char::from_u32(code)
                }
            }
        });
        match (entity, decoded) {
            (Some(entity), Some(decoded)) => {
                out.push(decoded);
                rest = tail.get(entity.len()..).unwrap_or_default();
            }
            _ => {
                out.push('&');
                rest = tail.get(1..).unwrap_or_default();
            }
        }
    }
    out.push_str(rest);
    out
}

/// Index of the `>` closing the tag starting before `from`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_end(bytes: &[u8], from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in bytes.get(from..)?.iter().enumerate() {
        match quote {
            Some(open) if *byte == open => quote = None,
            Some(_) => {}
            None if matches!(*byte, b'"' | b'\'') => quote = Some(*byte),
            None if *byte == b'>' => return Some(from + offset),
            None => {}
        }
    }
    None
}

/// The raw-text element a tag name opens, if any: its content is
/// text until the matching close tag, so markup quoted inside a
/// script can never invent a widget heading or a table row.
fn raw_text_element(name: &str) -> Option<&'static str> {
    match name {
        "script" => Some("script"),
        "style" => Some("style"),
        "textarea" => Some("textarea"),
        "title" => Some("title"),
        "template" => Some("template"),
        "noscript" => Some("noscript"),
        _ => None,
    }
}

/// Position of `</name` at a tag delimiter at or after `from`.
fn find_raw_close(bytes: &[u8], from: usize, name: &str) -> Option<usize> {
    let mut index = from;
    while index < bytes.len() {
        if bytes.get(index) == Some(&b'<')
            && bytes.get(index + 1) == Some(&b'/')
            && bytes
                .get(index + 2..index + 2 + name.len())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(name.as_bytes()))
            && bytes
                .get(index + 2 + name.len())
                .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(*byte, b'/' | b'>'))
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// `colspan` from a cell tag's attributes, at an attribute position
/// only (the word inside a quoted value is not an attribute);
/// absent/malformed reads as 1, clamped by the caller.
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

fn scan_html(html: &str) -> ErpResult<(Vec<HtmlRow>, String, String)> {
    let bytes = html.as_bytes();
    let mut scanner = Scanner::default();
    let mut raw_text: Option<&'static str> = None;
    let mut index = 0;
    while index < bytes.len() {
        if let Some(raw) = raw_text {
            // Raw-text content is skipped whole; an unterminated
            // element swallows the rest, exactly as in HTML.
            match find_raw_close(bytes, index, raw) {
                Some(close) => {
                    index = close;
                    raw_text = None;
                }
                None => break,
            }
            continue;
        }
        if bytes.get(index) != Some(&b'<') {
            let next = bytes
                .get(index..)
                .and_then(|tail| tail.iter().position(|byte| *byte == b'<'))
                .map_or(bytes.len(), |offset| index + offset);
            scanner.push_text(html.get(index..next).unwrap_or_default());
            index = next;
            continue;
        }
        // Comments and declarations are not markup: a heading or
        // row quoted inside one is text, never an anchor.
        if bytes
            .get(index..)
            .is_some_and(|tail| tail.starts_with(b"<!--"))
        {
            let tail = bytes.get(index + 4..).unwrap_or_default();
            let end = tail
                .windows(3)
                .position(|window| window == b"-->")
                .map(|pos| index + 4 + pos + 3);
            match end {
                Some(end) => {
                    scanner.push_text(" ");
                    index = end;
                }
                None => break,
            }
            continue;
        }
        if bytes
            .get(index..)
            .is_some_and(|tail| tail.starts_with(b"<!") || tail.starts_with(b"<?"))
        {
            match tag_end(bytes, index) {
                Some(end) => {
                    scanner.push_text(" ");
                    index = end + 1;
                }
                None => break,
            }
            continue;
        }
        let mut name_start = index + 1;
        let closing = bytes.get(name_start) == Some(&b'/');
        if closing {
            name_start += 1;
        }
        if !bytes
            .get(name_start)
            .is_some_and(|byte| byte.is_ascii_alphabetic())
        {
            // A stray '<' in text, not a tag.
            scanner.push_text("<");
            index += 1;
            continue;
        }
        let mut name_end = name_start;
        while bytes
            .get(name_end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            name_end += 1;
        }
        let name = html
            .get(name_start..name_end)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(end) = tag_end(bytes, name_end) else {
            return Err(ErpError::layout(
                PAGE,
                "unterminated tag in timetable page — truncated body",
            ));
        };
        index = end + 1;
        match (name.as_str(), closing) {
            ("table", false) => {
                // A widget table nested in a layout table: the
                // wrapping row ends here so its cells can never be
                // read against the widget's header.
                scanner.finish_row()?;
                scanner.next_table += 1;
                let table = scanner.next_table;
                scanner.table_stack.push(table);
                scanner.push_text(" ");
            }
            ("table", true) => {
                if scanner
                    .current_row
                    .as_ref()
                    .is_some_and(|row| row.table == scanner.current_table())
                {
                    scanner.finish_row()?;
                }
                scanner.table_stack.pop();
                scanner.push_text(" ");
            }
            ("tr", false) => scanner.start_row()?,
            ("tr", true) => scanner.finish_row()?,
            ("td" | "th", false) => {
                let inner = html.get(name_start..end).unwrap_or_default();
                scanner.start_cell(
                    parse_span(inner, "colspan"),
                    parse_span(inner, "rowspan"),
                    name == "th",
                )?
            }
            ("td" | "th", true) => scanner.finish_cell()?,
            ("br", _) => scanner.push_text(" "),
            // Block boundaries separate words in the visible text
            // and in a cell; inline tags (span/b/…) must not split
            // a course code printed across them.
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                scanner.heading_depth += 1;
                scanner.push_text(" ");
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                scanner.push_text(" ");
                scanner.heading_depth = scanner.heading_depth.saturating_sub(1);
            }
            ("p" | "div" | "li" | "ul" | "ol", _) => {
                scanner.push_text(" ");
            }
            (other, false) => {
                if let Some(raw) = raw_text_element(other) {
                    raw_text = Some(raw);
                }
                scanner.visible.push(' ');
            }
            _ => scanner.visible.push(' '),
        }
    }
    scanner.finish_row()?;
    Ok((scanner.rows, scanner.visible, scanner.heading_visible))
}

/// Header text reduced to its letters/digits, lowercased, so
/// `Time`, `Class Time` and `Time-Slot` compare by meaning, not by
/// the ERP's punctuation.
fn compact_header(cell: &str) -> String {
    cell.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect()
}

/// Time-column anchors with a preference rank: the real grid prints
/// `Time`; when a table prints both `Slot` and `Time`, the more
/// specific header wins instead of whichever came first. A
/// `Day`/`Course Name`/`Faculty`/`Room` header matches nothing —
/// those columns are never adopted (see module docs).
fn slot_rank(header: &str) -> Option<u8> {
    match header {
        "slot" | "timeslot" | "slottime" => Some(0),
        "time" | "timing" | "timings" | "classtime" | "lecturetime" => Some(1),
        "period" | "lecture" => Some(2),
        "slotno" | "slotnumber" => Some(3),
        _ => None,
    }
}

/// Best (lowest-rank, then first) column matching `rank`, if any.
fn anchored_column(cells: &[String], rank: fn(&str) -> Option<u8>) -> Option<usize> {
    let mut best: Option<(u8, usize)> = None;
    for (index, cell) in cells.iter().enumerate() {
        if let Some(rank) = rank(&compact_header(cell))
            && best.is_none_or(|(best_rank, _)| rank < best_rank)
        {
            best = Some((rank, index));
        }
    }
    best.map(|(_, index)| index)
}

/// The verified grid's columns: the time-label column and one
/// column per weekday, Monday–Saturday. Every other column (the
/// real grid's `Day` header column, or a drifted Faculty/Room
/// column) is absent from this map and so is never read.
#[derive(Clone)]
struct GridColumns {
    time: usize,
    weekdays: Vec<(usize, Weekday)>,
}

/// How one row reads as a grid header.
enum GridHeader {
    /// Not a class grid at all (another widget's header or a data
    /// row). The Today's widget (`Slot | CCode`) and the Exam
    /// widget (`Slot | CCode | …`) land here and are ignored,
    /// however many rows they print.
    NotGrid,
    /// Timetable-shaped but not the verified grid: a time anchor
    /// with some, but not all six, Mon–Sat columns; weekday
    /// columns with no time anchor; or a `Day | Slot | Course
    /// Code` long-form table, whose shape is not captured (the
    /// `My Time Table` page) and must not be assumed. Headers-only
    /// is still the legitimate empty state; data rows under it are
    /// drift, never silently dropped under the widget heading.
    Partial,
    /// The verified grid: time anchor plus Monday–Saturday, each
    /// exactly once.
    Grid(GridColumns),
}

/// Classifies a row as a grid header. A Sunday column is drift the
/// moment it prints — the real Mon–Sat grid has no Sunday column,
/// so its presence means the layout shifted, whether or not any
/// Sunday cell carries a code — and so is a duplicated weekday
/// column, whose two cells could not both be that day's class.
fn grid_header(cells: &[String]) -> ErpResult<GridHeader> {
    let time = anchored_column(cells, slot_rank);
    let weekdays: Vec<(usize, Weekday)> = cells
        .iter()
        .enumerate()
        .filter_map(|(index, cell)| Weekday::parse(cell).map(|day| (index, day)))
        .collect();
    // Grid-like needs a time anchor beside a weekday column, or
    // several weekday columns on their own; a lone weekday column
    // in some other widget is not a timetable.
    let grid_like = !weekdays.is_empty() && (time.is_some() || weekdays.len() >= 2);
    if !grid_like {
        // The unverified long-form shape, recognised only to fail
        // loudly on its data rows rather than parse it by guess.
        let has_day = cells
            .iter()
            .any(|cell| matches!(compact_header(cell).as_str(), "day" | "days" | "weekday"));
        let has_code = cells.iter().any(|cell| {
            matches!(
                compact_header(cell).as_str(),
                "coursecode" | "ccode" | "subjectcode" | "code"
            )
        });
        return Ok(if has_day && time.is_some() && has_code {
            GridHeader::Partial
        } else {
            GridHeader::NotGrid
        });
    }
    if weekdays.iter().any(|(_, day)| *day == Weekday::Sun) {
        return Err(ErpError::layout(
            PAGE,
            "Sunday column in the Mon-Sat class timetable grid",
        ));
    }
    let mut seen_days: Vec<Weekday> = Vec::new();
    for (_, day) in &weekdays {
        if seen_days.contains(day) {
            return Err(ErpError::layout(
                PAGE,
                format!("duplicate {day:?} column in the class timetable grid"),
            ));
        }
        seen_days.push(*day);
    }
    const MON_SAT: [Weekday; 6] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
    ];
    match time {
        Some(time) if MON_SAT.iter().all(|day| seen_days.contains(day)) => {
            Ok(GridHeader::Grid(GridColumns { time, weekdays }))
        }
        _ => Ok(GridHeader::Partial),
    }
}

/// A merged empty-state row (`No records found` spanning the table,
/// repeated across its colspan by the scanner) is the widget
/// saying "empty", not a class row. Only a single-non-empty-cell
/// row can be one — a full-width row is data and is judged as data,
/// so a course code can never be mistaken for the empty state.
fn is_empty_state_row(cells: &[String]) -> bool {
    // One non-empty cell, or the same marker repeated across the
    // columns its `colspan` spans (the scanner expands merged cells).
    let mut non_empty = cells.iter().filter(|cell| !cell.is_empty());
    let Some(only) = non_empty.next() else {
        return false;
    };
    if non_empty.any(|cell| cell != only) {
        return false;
    }
    let text = only.to_ascii_lowercase();
    [
        "no record",
        "no records",
        "no data",
        "no timetable",
        "no time table",
        "not available",
        "no class",
        "no classes",
    ]
    .iter()
    .any(|marker| text.contains(marker))
}

/// A weekday cell with no class in it: blank, or the dash
/// placeholder the ERP prints for "nothing here" (the same
/// convention the other parsers apply). A missing trailing cell
/// reads the same way — column indices still align the cells that
/// are present, so nothing shifts.
/// A merged message/footer row: every non-empty cell carries the
/// same multi-word text (the scanner repeats a colspan cell into
/// each column it spans, time column included). A real class row's
/// time label never equals a multi-word course code in every
/// weekday column.
fn is_merged_message_row(cells: &[String]) -> bool {
    let mut non_empty = cells.iter().filter(|cell| !cell.is_empty());
    let Some(only) = non_empty.next() else {
        return false;
    };
    only.contains(char::is_whitespace)
        && cells.iter().filter(|cell| !cell.is_empty()).count() >= 2
        && non_empty.all(|cell| cell == only)
}

fn empty_grid_cell(cell: Option<&String>) -> Option<&str> {
    cell.map(String::as_str)
        .filter(|value| !value.is_empty() && !matches!(*value, "-" | "--" | "–" | "—"))
}

/// Visible text reduced to space-separated lowercase words, so the
/// widget heading matches however the ERP capitalises or pads it.
fn visible_words(visible: &str) -> String {
    let decoded = decode_entities(visible);
    let mut words = String::with_capacity(decoded.len());
    let mut last_was_space = true;
    for ch in decoded.chars() {
        if ch.is_ascii_alphanumeric() {
            words.push(ch.to_ascii_lowercase());
            last_was_space = false;
        } else if !last_was_space {
            words.push(' ');
            last_was_space = true;
        }
    }
    words
}

fn parse_timetable_real(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let (rows, _visible, heading_visible) = scan_html(html)?;
    let mut slots = Vec::new();
    let mut seen = HashMap::new();
    // The grid columns of the table currently being read, and
    // whether any Class Time Table grid was recognised at all.
    let mut active: Option<(usize, GridColumns)> = None;
    let mut recognised_table = false;
    // A partial/unverified timetable table that then prints data
    // rows has drifted from the verified grid: reading it as
    // "empty widget" would silently drop its rows.
    let mut partial: Option<usize> = None;

    for row in &rows {
        match grid_header(&row.cells)? {
            GridHeader::Grid(columns) => {
                if row.has_rowspan {
                    return Err(ErpError::layout(
                        PAGE,
                        "class timetable grid header uses rowspan — refusing to guess day alignment",
                    ));
                }
                // A header row (first, or repeated mid-table)
                // re-anchors its table; it is never itself a
                // class row. Headers-only is the legitimate empty
                // state an earlier real check found.
                active = Some((row.table, columns));
                recognised_table = true;
                if partial == Some(row.table) {
                    partial = None;
                }
                continue;
            }
            GridHeader::Partial => {
                if active
                    .as_ref()
                    .is_some_and(|(table, _)| *table == row.table)
                {
                    active = None;
                }
                partial = Some(row.table);
                continue;
            }
            GridHeader::NotGrid => {
                // Another widget's all-`<th>` header inside the same
                // table markup ends the grid: its data rows must not
                // be read as weekday course codes.
                if !row.header_cells.is_empty()
                    && row.header_cells.iter().all(|header| *header)
                    && active
                        .as_ref()
                        .is_some_and(|(table, _)| *table == row.table)
                {
                    active = None;
                }
            }
        }
        if let Some((table, columns)) = &active
            && *table == row.table
        {
            if row.cells.iter().all(|cell| cell.is_empty()) || is_empty_state_row(&row.cells) {
                continue;
            }
            if row.has_rowspan {
                return Err(ErpError::layout(
                    PAGE,
                    "class timetable grid row uses rowspan — refusing to guess day alignment",
                ));
            }
            if is_merged_message_row(&row.cells) {
                // A footer/message cell merged across the grid
                // ("Page 1 of 2", repeated into every column by its
                // colspan) is navigation, not six classes whose
                // course code is the footer text.
                continue;
            }
            // One slot per filled weekday cell, in printed
            // (row-major) order; blank/dash cells are free
            // periods, not missing data.
            let codes: Vec<(Weekday, &str)> = columns
                .weekdays
                .iter()
                .filter_map(|(index, weekday)| {
                    empty_grid_cell(row.cells.get(*index)).map(|code| (*weekday, code))
                })
                .collect();
            if codes.is_empty() {
                // A printed time row with no class in any weekday
                // cell (free slot / break row) carries no slot.
                continue;
            }
            // Codes with no time label cannot be placed in the
            // grid: drift, never a slot with an invented label.
            // The label itself stays verbatim as printed.
            let slot_label = row
                .cells
                .get(columns.time)
                .map(String::as_str)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| {
                    ErpError::layout(
                        PAGE,
                        "class timetable grid row has course codes but no time cell",
                    )
                })?
                .to_string();
            if slot_label.chars().any(char::is_control) {
                return Err(ErpError::layout(
                    PAGE,
                    "slot label identity contains control characters",
                ));
            }
            let (start_min, end_min) = parse_slot_range(&slot_label);
            for (weekday, course_code) in codes {
                // The code keys cache paths and joins, so — as in
                // the mock path — a control character makes it an
                // identity no later fetch may use. The value is
                // never echoed.
                if course_code.chars().any(char::is_control) {
                    return Err(ErpError::layout(
                        PAGE,
                        "course code identity contains control characters",
                    ));
                }
                push_class_slot(
                    PAGE,
                    &mut slots,
                    &mut seen,
                    TimetableSlot {
                        weekday,
                        slot_label: slot_label.clone(),
                        start_min,
                        end_min,
                        course_code: course_code.to_string(),
                        course_name: None,
                        faculty: None,
                        room: None,
                    },
                )?;
            }
            continue;
        }
        if partial == Some(row.table)
            && row.cells.iter().any(|cell| !cell.is_empty())
            && !is_empty_state_row(&row.cells)
        {
            return Err(ErpError::layout(
                PAGE,
                "class timetable table is not the verified Time/Monday-Saturday grid",
            ));
        }
    }

    if !recognised_table {
        // Headers-only widget as an earlier real check found it:
        // the heading alone (with an empty or absent table) is the
        // legitimate empty timetable. Without the heading either,
        // this body is not the dashboard widget at all.
        // Padded so the heading matches on word boundaries, never
        // as the tail of a longer word.
        let words = format!(" {} ", visible_words(&heading_visible));
        if !words.contains(" class time table ") && !words.contains(" class timetable ") {
            return Err(ErpError::layout(
                PAGE,
                "no recognised layout (no Class Time Table widget or Time/Monday-Saturday grid)",
            ));
        }
    }
    Ok(TimetableData {
        // No verified real-HTML label anchors the term; never guess.
        semester: None,
        session: None,
        slots,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sunday_row_is_drift_in_the_mon_sat_grid() {
        for day in ["Sun", "Sunday", "SUNDAY"] {
            let html = format!(
                "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
                 data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
            );
            assert!(parse_timetable(&html, 0).is_err(), "{day} must fail");
        }
        // Saturday is the grid's last day and still parses.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
                    data-day=\"Sat\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">";
        let data = parse_timetable(html, 0).expect("Saturday parses");
        assert_eq!(data.slots[0].weekday, Weekday::Sat);
    }

    #[test]
    fn agreeing_duplicate_cell_collapses_conflicting_one_is_drift() {
        let row = |slot: &str, code: &str| {
            format!(
                "<tr data-mock-row=\"timetable\" data-day=\"Mon\" \
                 data-slot=\"{slot}\" data-code=\"{code}\">"
            )
        };
        // Same cell + same code, even spelled differently: one slot,
        // first verbatim label kept.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            row("09:00-10:00", "MOCK301"),
            row("9:00 - 10:00", "MOCK301")
        );
        let data = parse_timetable(&html, 0).expect("agreeing duplicate parses");
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.slots[0].slot_label, "09:00-10:00");
        // Same cell, different code: drift, never first/last-wins.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            row("09:00-10:00", "MOCK301"),
            row("09:00-10:00", "MOCK302")
        );
        assert!(parse_timetable(&html, 0).is_err());
    }

    #[test]
    fn unknown_weekday_error_does_not_echo_the_whole_cell() {
        let day = "x".repeat(10_000);
        let html = format!(
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
             data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
        );
        let err = parse_timetable(&html, 0).expect_err("unknown weekday fails");
        assert!(
            err.to_string().len() < 200,
            "error must stay bounded: {} bytes",
            err.to_string().len()
        );
    }

    #[test]
    fn real_empty_grid_and_sunday_column_drift() {
        // The verified grid shape, headers-only: the legitimate
        // empty state an earlier real check found.
        let html = "<html><body><h3>Class Time Table</h3><table>\
                    <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
                    <th>Wednesday</th><th>Thursday</th><th>Friday</th>\
                    <th>Saturday</th></tr></table></body></html>";
        let data = parse_timetable(html, 0).expect("empty real grid parses");
        assert!(data.slots.is_empty());
        // The real grid has no Sunday column: one printing beside
        // Mon–Sat is drift, even with no code under it.
        let html = "<html><body><h3>Class Time Table</h3><table>\
                    <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
                    <th>Wednesday</th><th>Thursday</th><th>Friday</th>\
                    <th>Saturday</th><th>Sunday</th></tr></table></body></html>";
        assert!(parse_timetable(html, 0).is_err());
    }

    #[test]
    fn nav_link_text_is_not_an_empty_timetable_and_other_widget_rows_are_not_slots() {
        // Sidebar/link text naming the widget on another page is not
        // the widget heading: no silent empty timetable.
        let html = "<html><body><a href=\"/tt\">Class Time Table</a><p>Login</p></body></html>";
        assert!(parse_timetable(html, 0).is_err());
        // Another widget's header inside the same table ends the
        // grid; its rows are not weekday course codes.
        let html = "<html><body><h3>Class Time Table</h3><table>\
            <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
            <th>Wednesday</th><th>Thursday</th><th>Friday</th>\
            <th>Saturday</th></tr>\
            <tr><td>09:00-10:00</td><td></td><td>MOCK301</td><td></td>\
            <td></td><td></td><td></td><td></td></tr>\
            <tr><th>Subject</th><th>Lectures</th><th>%</th></tr>\
            <tr><td>10:00-11:00</td><td>x</td><td>FAKE101</td><td></td>\
            <td></td><td></td><td></td><td></td></tr>\
            </table></body></html>";
        let data = parse_timetable(html, 0).expect("parses");
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.slots[0].course_code, "MOCK301");
    }

    #[test]
    fn merged_footer_row_invents_no_slots() {
        let html = "<html><body><h3>Class Time Table</h3><table>\
            <tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
            <th>Wednesday</th><th>Thursday</th><th>Friday</th>\
            <th>Saturday</th></tr>\
            <tr><td>09:00-10:00</td><td></td><td>MOCK301</td><td></td>\
            <td></td><td></td><td></td><td></td></tr>\
            <tr><td colspan=\"8\">Page 1 of 2</td></tr>\
            </table></body></html>";
        let data = parse_timetable(html, 0).expect("parses");
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.slots[0].course_code, "MOCK301");
    }
}
