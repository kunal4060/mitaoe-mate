//! Dashboard parser: every widget recon saw, in one payload, in the
//! real order (22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md):
//! Institute Details (label/value), Attendance (overall %), Assignments
//! (count), Announcement (count), Notifications, Today's Time Table
//! (`Slot | CCode`), Class Time Table (`Time | Day | Monday..Saturday`
//! grid), Attendance (`Subject | Lectures | %`, one combined row),
//! Exam Time Table (`Exam Date | Slot | CCode | Course | Semester |
//! Regular / Backlog`), Placement Details (`Company Name | Scheduled
//! Date | Salary / Stipend | Eligibility | Degree & Branch`), Holiday
//! Details, Notice/News (article blocks: date, title link, View
//! Attachment link; an auto-open modal repeats them in a headerless
//! iframe grid). Dedicated pages carry deeper grain.
//! Empty states come in three real shapes — a headers-only table
//! (Today's, Placement), a `No records to display` line with no table
//! (Notifications, Holiday Details), and a bare count/heading
//! (Assignments 0, Announcement 0) — all legitimate, none drift.
//! Mock extraction: see `parsers::mod` docs.

use std::collections::HashMap;

use crate::error::{ErpError, ErpResult};
use crate::parsers::exam_schedule::parse_exam_rows;
use crate::parsers::holidays::parse_holiday_rows;
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, PageBudget, has_mock_marker, mock_page_f32, mock_page_u32, mock_rows,
    parse_fields, parse_slot_range, short,
};
use crate::parsers::notices::parse_notice_rows;
use crate::parsers::placement::parse_placement_rows;
use crate::parsers::timetable::{parse_class_weekday, push_class_slot};
use crate::types::{
    DashboardAttendanceRow, DashboardData, ExamRegistrationKind, ExamSlot, Holiday, LabelValue,
    Notice, NoticeAttachment, PlacementDrive, TimetableSlot, TodayTimetableEntry,
};

pub const PAGE: &str = "dashboard";

/// Same bound as the attendance page: a widget percent above 100 is
/// drift, not a figure to store and render (the generic number
/// helper only rejects negative/NaN/inf).
fn checked_percent(value: Option<f32>, field: &str) -> ErpResult<Option<f32>> {
    match value {
        Some(percent) if percent > 100.0 => Err(ErpError::layout(
            PAGE,
            format!("{field} percent above 100: {percent}"),
        )),
        other => Ok(other),
    }
}

pub fn parse_dashboard(html: &str, fetched_at_unix: u64) -> ErpResult<DashboardData> {
    if has_mock_marker(html) {
        parse_dashboard_mock(html, fetched_at_unix)
    } else {
        parse_dashboard_real(html, fetched_at_unix)
    }
}

fn parse_dashboard_mock(html: &str, fetched_at_unix: u64) -> ErpResult<DashboardData> {
    // One budget for every widget kind scanned from this body plus
    // the institute-details field expansion: ten kinds must not each
    // retain a fresh MAX_ROWS / MAX_TOTAL_ATTRS / MAX_TOTAL_FIELDS.
    let mut budget = PageBudget::new();
    let mut today_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "today-timetable", &mut budget)? {
        today_timetable.push(TodayTimetableEntry {
            slot_label: row.require(PAGE, "slot")?.to_string(),
            course_code: row.require_identity(PAGE, "code")?.to_string(),
        });
    }

    let mut class_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "class-timetable", &mut budget)? {
        // Same Mon–Sat grid as the timetable page: a Sunday row is
        // drift there and here alike.
        let weekday = parse_class_weekday(PAGE, row.require(PAGE, "day")?)?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        class_timetable.push(TimetableSlot {
            weekday,
            slot_label,
            start_min,
            end_min,
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: None,
            faculty: None,
            room: None,
        });
    }

    let mut attendance_by_subject = Vec::new();
    for row in mock_rows(PAGE, html, "dashboard-attendance", &mut budget)? {
        let lectures_present = row.u32_field(PAGE, "present")?;
        let lectures_total = row.u32_field(PAGE, "total")?;
        // Present is a subset of total by definition (the types
        // layer already treats present > total as corrupt): storing
        // it would render >100% / negative absent downstream. Same
        // drift class as a percent above 100, checked above. The
        // printed percent itself is NOT cross-checked against
        // present/total — whether ERP % counts OD is unverified
        // (docs/ERP-DATA-LAYER.md), so it may legitimately differ.
        if lectures_present > lectures_total {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "subject lectures present {lectures_present} exceeds total {lectures_total}"
                ),
            ));
        }
        attendance_by_subject.push(DashboardAttendanceRow {
            subject: row.require(PAGE, "subject")?.to_string(),
            lectures_present,
            lectures_total,
            percent: checked_percent(row.opt_f32(PAGE, "percent")?, "subject")?,
        });
    }

    let mut institute = Vec::new();
    for row in mock_rows(PAGE, html, "institute-details", &mut budget)? {
        let fields = parse_fields(PAGE, row.get("fields"), &mut budget)?;
        // Labels with every value blank are the same drift as no
        // fields at all (as `mock_record_rows` and
        // `DashboardData::is_empty` already treat them): checking
        // `is_empty()` alone stored a blank institute block whenever
        // any other widget carried data.
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "mock institute-details row has no non-blank data-fields",
            ));
        }
        institute.extend(
            fields
                .into_iter()
                .filter(|field| !is_personal_or_payment_label(&field.label)),
        );
    }

    Ok(DashboardData {
        institute,
        attendance_overall_percent: checked_percent(
            mock_page_f32(PAGE, html, "attendance-overall-percent")?,
            "overall",
        )?,
        assignments_count: mock_page_u32(PAGE, html, "assignments-count")?,
        announcements: parse_notice_rows(PAGE, html, "announcement", &mut budget)?,
        notifications: parse_notice_rows(PAGE, html, "notification", &mut budget)?,
        today_timetable,
        class_timetable,
        attendance_by_subject,
        exam_timetable: parse_exam_rows(PAGE, html, "exam", &mut budget)?,
        placement: parse_placement_rows(PAGE, html, "placement-drive", &mut budget)?,
        holidays: parse_holiday_rows(PAGE, html, "holiday", &mut budget)?,
        notices: parse_notice_rows(PAGE, html, "notice", &mut budget)?,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real-layout extraction. The ERP dashboard is a grid of widgets in
// the order in the module docs; each prints its exact heading and,
// for tabular widgets, its exact header row. Those printed labels
// are the only anchors — no guessed synonyms (`Placement Scheduled`,
// `Holiday List`, `Attendance per subject`, … are NOT real headings
// and anchor nothing): ids, classes and session-encrypted hrefs are
// never read, so a re-login (new encrypted paths) cannot break the
// parse, and no session href is ever retained in the cached payload.
// A tabular widget whose table header differs from the verified one
// is layout drift, loudly — never read positionally on a guess.
// ---------------------------------------------------------------------------

/// Hard caps for the real scan, mirroring the mock budget's spirit:
/// a dashboard prints a handful of widgets, so anything past these
/// is a hostile/drifted body, not data to materialise.
const MAX_REAL_LINES: usize = 20_000;
const MAX_REAL_ROWS: usize = 10_000;
const MAX_REAL_TEXT: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Widget {
    Institute,
    /// Both the overall-% box and the later `Subject | Lectures | %`
    /// widget print this exact heading; occurrence order separates
    /// them (scalar first, subject table second).
    Attendance,
    Assignments,
    Announcements,
    Notifications,
    Today,
    Class,
    Exam,
    Placement,
    Holidays,
    Notices,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineKind {
    Text,
    Heading,
    ListItem,
    TableRow,
}

#[derive(Debug, Clone)]
struct Line {
    text: String,
    kind: LineKind,
}

#[derive(Debug, Clone)]
struct Table {
    rows: Vec<Vec<String>>,
    /// Index into `lines` of this table's first row line; the
    /// nearest widget anchor above it owns the table.
    first_line: usize,
    /// Any cell carries a rowspan: following rows' columns shift,
    /// so an exact-header widget must not read this table.
    has_rowspan: bool,
}

struct RealPage {
    lines: Vec<Line>,
    tables: Vec<Table>,
    /// (line index, widget) for every heading/label anchor, in order.
    anchors: Vec<(usize, Widget)>,
}

/// Lowercase, punctuation to spaces, collapsed — the form anchors
/// are matched in (`Today's`/`Today’s` and `Notice/News` both land
/// on one spelling; `Todays` without the apostrophe does not).
fn norm(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            last_space = false;
        } else if !last_space {
            out.push(' ');
            last_space = true;
        }
    }
    out.trim_end().to_string()
}

/// Which widget a printed line heads, if any — the exact real
/// headings only, no synonyms. The three scalar widgets may print
/// their value beside the label (`Attendance 89.23%`,
/// `Assignments 0`, `Announcement 0`); every other heading anchors
/// only as the whole line, so a notice title merely starting with a
/// widget word never splits the page.
fn widget_anchor(line: &str) -> Option<Widget> {
    // Table rows are data shape, never widget headings.
    if line.contains('|') {
        return None;
    }
    let n = norm(line);
    let scalar = |phrase: &str| {
        n == phrase
            || n.strip_prefix(phrase).is_some_and(|rest| {
                let rest = rest.trim();
                // A bare count (`0`) or a percent (`89 23` after
                // norm) beside the label — digits and spaces only.
                !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit() || b == b' ')
            })
    };
    match n.as_str() {
        "institute details" => Some(Widget::Institute),
        "notifications" => Some(Widget::Notifications),
        "today s time table" => Some(Widget::Today),
        "class time table" => Some(Widget::Class),
        "exam time table" => Some(Widget::Exam),
        "placement details" => Some(Widget::Placement),
        "holiday details" => Some(Widget::Holidays),
        "notice news" => Some(Widget::Notices),
        _ if scalar("attendance") => Some(Widget::Attendance),
        _ if scalar("assignments") => Some(Widget::Assignments),
        _ if scalar("announcement") => Some(Widget::Announcements),
        _ => None,
    }
}

/// Byte index of an ASCII needle, case-insensitively. Slicing the
/// original at the result is safe because the needle is ASCII —
/// unlike searching a lowercased copy, whose byte offsets can shift
/// on non-ASCII text.
fn find_ascii_ci(haystack: &str, needle: &str) -> Option<usize> {
    let (hay, needle) = (haystack.as_bytes(), needle.as_bytes());
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
            continue;
        };
        let entity = tail.get(1..end).unwrap_or_default();
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = tail.get(end + 1..).unwrap_or_default();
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

/// Collapse runs of whitespace (including the ERP's `&nbsp;` padding)
/// to single spaces and trim.
fn clean(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_end().chars().take(MAX_REAL_TEXT).collect()
}

/// One pass over the body: visible text lines (headings, list items
/// and table rows marked) plus every table's cell grid. Script/style
/// bodies and comments are skipped whole; attributes are never read,
/// so session hrefs cannot leak into the payload.
/// Open table builders: (rows, current row, current cell, line index
/// of the first row line actually emitted — blank rows emit no line
/// and text lines can interleave, so it cannot be derived from the
/// row count at close time).
type TableStack = Vec<(
    Vec<Vec<String>>,
    Option<Vec<String>>,
    Option<(String, usize, usize)>,
    Option<usize>,
    bool,
)>;

/// `colspan` from a cell tag's inner text, clamped to the row cap;
/// absent/malformed is 1. The spanned value occupies its first
/// column only — later columns get empty placeholders, never a
/// copy of the value (a merged cell must not satisfy two columns).
fn span_of(inner: &str, attr_name: &str) -> usize {
    let lower = inner.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut from = 0;
    loop {
        let Some(rel) = lower.get(from..).and_then(|tail| tail.find(attr_name)) else {
            return 1;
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
        // `colspan` inside a quoted value (`title="x colspan=9"`)
        // is not the attribute.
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
            let digits: String = after
                .strip_prefix('=')
                .unwrap_or_default()
                .trim_start()
                .trim_start_matches(['"', '\''])
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            return digits
                .parse::<usize>()
                .ok()
                .filter(|span| *span > 0)
                .map(|span| span.min(64))
                .unwrap_or(if attr_name == "rowspan" {
                    usize::MAX
                } else {
                    1
                });
        }
        from = pos + attr_name.len();
    }
}

/// `hidden` attribute, inline `display:none`/`visibility:hidden`,
/// or a hiding utility class on a tag's inner text.
fn is_hidden_inner(inner: &str) -> bool {
    let lower = inner.to_ascii_lowercase();
    let squashed: String = lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    // Attribute-position words only (not inside a quoted value).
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
                for word in ["hidden", "d-none", "sr-only", "visually-hidden"] {
                    if lower.get(index..index + word.len()) == Some(word)
                        && (index == 0
                            || bytes
                                .get(index - 1)
                                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/'))
                        && bytes.get(index + word.len()).is_none_or(|b| {
                            b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>')
                        })
                    {
                        return true;
                    }
                }
            }
        }
        index += 1;
    }
    // Class tokens are quoted, so check them as tokens.
    lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .any(|token| matches!(token, "d-none" | "sr-only" | "visually-hidden"))
}

fn scan_real(html: &str) -> ErpResult<RealPage> {
    let bytes = html.as_bytes();
    let mut lines: Vec<Line> = Vec::new();
    let mut tables: Vec<Table> = Vec::new();
    let mut text = String::new();
    let mut line_kind = LineKind::Text;
    let mut table_stack: TableStack = Vec::new();
    let mut element_stack: Vec<(String, bool)> = Vec::new();
    let mut hidden_depth = 0usize;
    let mut total_rows = 0usize;
    let mut i = 0usize;

    fn flush(lines: &mut Vec<Line>, text: &mut String, kind: LineKind) {
        let cleaned = clean(text);
        text.clear();
        if !cleaned.is_empty() {
            lines.push(Line {
                text: cleaned,
                kind,
            });
        }
    }

    // Omitted </td>/</tr> are legal HTML: a new cell/row, the
    // table end, or EOF closes whatever is open instead of
    // discarding its cells.
    fn finish_cell(stack: &mut TableStack) {
        if let Some((_, row, cell, _, has_rowspan)) = stack.last_mut()
            && let Some((cell, span, rowspan)) = cell.take()
        {
            if rowspan != 1 {
                *has_rowspan = true;
            }
            let row = row.get_or_insert_with(Vec::new);
            if row.len() < 64 {
                row.push(clean(&cell));
                for _ in 1..span.min(64 - row.len()) {
                    row.push(String::new());
                }
            }
        }
    }
    fn finish_row(
        stack: &mut TableStack,
        lines: &mut Vec<Line>,
        total_rows: &mut usize,
    ) -> ErpResult<()> {
        finish_cell(stack);
        if let Some((rows, row, _, first_line, _)) = stack.last_mut()
            && let Some(cells) = row.take()
        {
            *total_rows += 1;
            if *total_rows > MAX_REAL_ROWS {
                return Err(ErpError::layout(
                    PAGE,
                    "dashboard tables exceed the row cap",
                ));
            }
            if cells.iter().any(|cell| !cell.is_empty()) {
                if first_line.is_none() {
                    *first_line = Some(lines.len());
                }
                lines.push(Line {
                    text: cells.join(" | "),
                    kind: LineKind::TableRow,
                });
            }
            rows.push(cells);
        }
        Ok(())
    }

    while i < bytes.len() {
        if bytes.get(i).copied() != Some(b'<') {
            // Text run up to the next tag.
            let start = i;
            while bytes.get(i).is_some_and(|byte| *byte != b'<') {
                i += 1;
            }
            if hidden_depth > 0 {
                continue;
            }
            let chunk = decode_entities(html.get(start..i).unwrap_or_default());
            if let Some((_, _, Some((cell, _, _)), _, _)) = table_stack.last_mut() {
                cell.push_str(&chunk);
                cell.push(' ');
            } else {
                text.push_str(&chunk);
                text.push(' ');
            }
            continue;
        }
        // Comment: skip to -->.
        if html.get(i..).unwrap_or_default().starts_with("<!--") {
            match html.get(i + 4..).unwrap_or_default().find("-->") {
                Some(end) => i += 4 + end + 3,
                None => break,
            }
            continue;
        }
        // Tag end outside any quoted attribute value: an attribute
        // like title="marks > 40" must not end the tag early.
        let mut quote: Option<u8> = None;
        let mut tag_end = None;
        for (offset, byte) in bytes.get(i..).unwrap_or_default().iter().enumerate() {
            match quote {
                Some(open) if *byte == open => quote = None,
                Some(_) => {}
                None if *byte == b'"' || *byte == b'\'' => quote = Some(*byte),
                None if *byte == b'>' => {
                    tag_end = Some(offset);
                    break;
                }
                None => {}
            }
        }
        let Some(tag_end) = tag_end else {
            break;
        };
        let tag_inner = html.get(i + 1..i + tag_end).unwrap_or_default();
        let closing = tag_inner.starts_with('/');
        let name: String = tag_inner
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        i += tag_end + 1;
        // Hidden content is not printed content: a hidden widget,
        // table or notice must not anchor or supply data. Raw-text
        // elements are skipped by the match below either way.
        const VOID: [&str; 14] = [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ];
        let raw_text = matches!(
            name.as_str(),
            "script"
                | "style"
                | "noscript"
                | "template"
                | "textarea"
                | "title"
                | "select"
                | "xmp"
                | "iframe"
                | "noembed"
                | "noframes"
        );
        if closing {
            let was_hidden = hidden_depth > 0;
            if let Some(position) = element_stack.iter().rposition(|(tag, _)| *tag == name) {
                hidden_depth -= element_stack
                    .get(position..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|(_, hidden)| *hidden)
                    .count();
                element_stack.truncate(position);
            }
            if was_hidden && !raw_text {
                continue;
            }
        } else if !raw_text {
            let self_hidden = is_hidden_inner(tag_inner);
            if !VOID.contains(&name.as_str()) {
                if element_stack.len() >= 512 {
                    return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
                }
                element_stack.push((name.clone(), self_hidden));
                if self_hidden {
                    hidden_depth += 1;
                }
            }
            if hidden_depth > 0 {
                continue;
            }
        }
        match name.as_str() {
            "script" | "style" | "noscript" | "template" | "textarea" | "title" | "select"
            | "xmp" | "iframe" | "noembed" | "noframes"
                if !closing =>
            {
                // Skip the raw-text body whole.
                let close = format!("</{name}");
                match find_ascii_ci(html.get(i..).unwrap_or_default(), &close) {
                    Some(pos) => {
                        i += pos;
                        if let Some(end) = html.get(i..).unwrap_or_default().find('>') {
                            i += end + 1;
                        } else {
                            break;
                        }
                    }
                    None => break,
                }
            }
            "table" if !closing => {
                flush(&mut lines, &mut text, line_kind);
                line_kind = LineKind::Text;
                table_stack.push((Vec::new(), None, None, None, false));
            }
            "table" => {
                finish_row(&mut table_stack, &mut lines, &mut total_rows)?;
                if let Some((rows, _, _, first_line, has_rowspan)) = table_stack.pop() {
                    tables.push(Table {
                        rows,
                        first_line: first_line.unwrap_or(lines.len()),
                        has_rowspan,
                    });
                }
            }
            "tr" if !closing => {
                finish_row(&mut table_stack, &mut lines, &mut total_rows)?;
                if let Some((_, row, _, _, _)) = table_stack.last_mut() {
                    *row = Some(Vec::new());
                }
            }
            "tr" => {
                finish_row(&mut table_stack, &mut lines, &mut total_rows)?;
            }
            "td" | "th" if !closing => {
                finish_cell(&mut table_stack);
                if let Some((_, row, cell, _, _)) = table_stack.last_mut() {
                    if row.is_none() {
                        *row = Some(Vec::new());
                    }
                    *cell = Some((
                        String::new(),
                        span_of(tag_inner, "colspan"),
                        span_of(tag_inner, "rowspan"),
                    ));
                }
            }
            "td" | "th" => {
                finish_cell(&mut table_stack);
            }
            "br" => {
                if table_stack
                    .last()
                    .is_none_or(|(_, _, cell, _, _)| cell.is_none())
                {
                    text.push(' ');
                }
            }
            "li" if !closing => {
                flush(&mut lines, &mut text, line_kind);
                line_kind = LineKind::ListItem;
            }
            "li" => {
                flush(&mut lines, &mut text, LineKind::ListItem);
                line_kind = LineKind::Text;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" if !closing => {
                flush(&mut lines, &mut text, line_kind);
                line_kind = LineKind::Heading;
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                flush(&mut lines, &mut text, LineKind::Heading);
                line_kind = LineKind::Text;
            }
            // Block boundaries end the current line.
            "div" | "p" | "section" | "article" | "header" | "footer" | "ul" | "ol" | "form"
            | "fieldset" | "blockquote"
                if table_stack
                    .last()
                    .is_none_or(|(_, _, cell, _, _)| cell.is_none()) =>
            {
                flush(&mut lines, &mut text, line_kind);
                if line_kind == LineKind::Heading {
                    line_kind = LineKind::Text;
                }
            }
            _ => {}
        }
        if lines.len() > MAX_REAL_LINES {
            return Err(ErpError::layout(PAGE, "dashboard exceeds the line cap"));
        }
    }
    flush(&mut lines, &mut text, line_kind);
    // Unterminated tables still yield their rows, open cell/row
    // included (EOF closes them, as a browser renders them).
    while !table_stack.is_empty() {
        finish_row(&mut table_stack, &mut lines, &mut total_rows)?;
        let Some((rows, _, _, first_line, has_rowspan)) = table_stack.pop() else {
            break;
        };
        if !rows.is_empty() {
            tables.push(Table {
                rows,
                first_line: first_line.unwrap_or(lines.len()),
                has_rowspan,
            });
        }
    }

    let anchors = lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.kind != LineKind::TableRow)
        .filter_map(|(idx, line)| widget_anchor(&line.text).map(|widget| (idx, widget)))
        .collect();
    Ok(RealPage {
        lines,
        tables,
        anchors,
    })
}

impl RealPage {
    /// Line range of one anchor occurrence's section: from just
    /// after the heading to the next widget heading (or page end).
    fn section(&self, anchor_pos: usize) -> (usize, usize) {
        let start = self
            .anchors
            .get(anchor_pos)
            .map_or(self.lines.len(), |(idx, _)| idx + 1);
        let end = self
            .anchors
            .get(anchor_pos + 1)
            .map(|(idx, _)| *idx)
            .unwrap_or(self.lines.len());
        (start, end)
    }

    fn anchor_positions(&self, widget: Widget) -> Vec<usize> {
        self.anchors
            .iter()
            .enumerate()
            .filter(|(_, (_, found))| *found == widget)
            .map(|(pos, _)| pos)
            .collect()
    }

    /// Tables owned by a widget: the nearest anchor above the
    /// table's first row is that widget.
    fn tables_for(&self, widget: Widget) -> Vec<&Table> {
        self.tables
            .iter()
            .filter(|table| {
                self.anchors
                    .iter()
                    .rev()
                    .find(|(idx, _)| *idx < table.first_line)
                    .is_some_and(|(_, found)| *found == widget)
            })
            .collect()
    }
}

/// First strict percent (`89.23%`, `89.23 %`) printed in a line.
/// A bare number with no `%` is not a percent, and `1e2%`/`NaN%`
/// spellings never parse.
fn percent_in(line: &str) -> Option<f32> {
    let bytes = line.as_bytes();
    for (idx, byte) in bytes.iter().enumerate() {
        if *byte != b'%' {
            continue;
        }
        let mut end = idx;
        while end > 0 && bytes.get(end - 1).copied() == Some(b' ') {
            end -= 1;
        }
        let mut start = end;
        while start > 0
            && bytes
                .get(start - 1)
                .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
        {
            start -= 1;
        }
        let raw = line.get(start..end).unwrap_or_default();
        // The digits must be the whole printed number: a sign,
        // grouping comma, exponent or letter glued to them
        // (`-5%`, `1,000%`, `1e2%`) is a different figure, and
        // reading only the trailing digits would silently store
        // 5 / 0 / 2 instead.
        let boundary_ok = start == 0
            || line
                .get(..start)
                .and_then(|head| head.chars().next_back())
                .is_some_and(|c| !c.is_alphanumeric() && !matches!(c, '.' | ',' | '+' | '-' | '_'));
        let valid = boundary_ok
            && !raw.is_empty()
            && raw.matches('.').count() <= 1
            && raw.chars().next().is_some_and(|c| c.is_ascii_digit())
            && raw.chars().last().is_some_and(|c| c.is_ascii_digit());
        if valid
            && let Ok(value) = raw.parse::<f32>()
            && value.is_finite()
        {
            return Some(value);
        }
    }
    None
}

/// A bare count printed in a line: the line is just digits, or the
/// digits sit after the widget label (`Assignments 0`). Dates/years
/// inside longer text are not counts.
fn count_in(line: &str, label: &str) -> Option<u32> {
    let trimmed = line.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return trimmed.parse().ok();
    }
    let n = norm(line);
    let rest = n.strip_prefix(label).map(str::trim)?;
    if !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()) {
        return rest.parse().ok();
    }
    None
}

/// The one verified empty-state sentence (`No records to display`,
/// Notifications and Holiday Details), plus blank/dash cells. Other
/// empty wordings were guesses and are pruned: if the ERP prints a
/// different sentence it surfaces as data/drift, not silent empty.
fn is_empty_marker(text: &str) -> bool {
    matches!(norm(text).as_str(), "" | "no records to display") || matches!(text.trim(), "-" | "--")
}

fn cell(row: &[String], idx: usize) -> Option<String> {
    row.get(idx)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty() && !is_empty_marker(value))
}

/// Data rows of a table body: blank rows and a merged
/// `No records to display` row are the empty state, not data.
fn data_rows(rows: &[Vec<String>]) -> impl Iterator<Item = &Vec<String>> {
    rows.iter().filter(|row| {
        row.iter().any(|cell| !cell.trim().is_empty())
            && !row.iter().all(|cell| is_empty_marker(cell))
    })
}

/// Data rows of a tabular widget, anchored on its exact verified
/// header (case/whitespace-insensitive, punctuation as printed —
/// `Regular / Backlog`, `Degree & Branch`, `%`). No table under the
/// heading is the heading-only empty state and yields zero rows; a
/// table whose first row is any other header is drift, because
/// reading it positionally would be guessing at a new layout. A
/// headers-only table likewise yields zero rows — data, not drift.
fn exact_widget_rows(
    page: &RealPage,
    widget: Widget,
    widget_name: &str,
    expected_header: &[&str],
) -> ErpResult<Vec<Vec<String>>> {
    let Some(table) = page.tables_for(widget).into_iter().next() else {
        return Ok(Vec::new());
    };
    if table.has_rowspan {
        return Err(ErpError::layout(
            PAGE,
            format!("{widget_name} table carries a rowspan cell — columns would shift"),
        ));
    }
    let header_matches = table.rows.first().is_some_and(|header| {
        header.len() == expected_header.len()
            && header
                .iter()
                .zip(expected_header)
                .all(|(cell, expected)| clean(cell).eq_ignore_ascii_case(expected))
    });
    if !header_matches {
        let printed = table
            .rows
            .first()
            .map(|row| row.join(" | "))
            .unwrap_or_default();
        return Err(ErpError::layout(
            PAGE,
            format!(
                "{widget_name} header is not the verified [{}]: {:?}",
                expected_header.join(" | "),
                short(&printed)
            ),
        ));
    }
    Ok(data_rows(table.rows.get(1..).unwrap_or_default())
        .cloned()
        .collect())
}

/// A date-like token (`22-12-2026`, `22/12/2026`, `2026-12-22`) in a
/// line, kept verbatim as printed.
fn date_in(line: &str) -> Option<String> {
    line.split_whitespace().find_map(|token| {
        let token = token.trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '/');
        let parts: Vec<&str> = token.split(['-', '/']).collect();
        let date_like = parts.len() == 3
            && parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
            && parts.iter().any(|part| part.len() == 4);
        date_like.then(|| token.to_string())
    })
}

/// A line that is only a date — the first element of a Notice/News
/// article block. Numeric (`22-12-2026`) or month-name
/// (`22 Dec 2026`, `Dec 22, 2026`) spellings; kept verbatim.
fn date_line(line: &str) -> Option<String> {
    let line = clean(line);
    if date_in(&line).as_deref() == Some(line.as_str()) {
        return Some(line);
    }
    const MONTHS: [&str; 23] = [
        "jan",
        "january",
        "feb",
        "february",
        "mar",
        "march",
        "apr",
        "april",
        "may",
        "jun",
        "june",
        "jul",
        "july",
        "aug",
        "august",
        "sep",
        "september",
        "oct",
        "october",
        "nov",
        "november",
        "dec",
        "december",
    ];
    let words: Vec<String> = line
        .split_whitespace()
        .map(|word| word.trim_matches(',').to_ascii_lowercase())
        .collect();
    let is_day = |word: &str| {
        word.len() <= 2 && !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())
    };
    let is_year = |word: &str| word.len() == 4 && word.bytes().all(|b| b.is_ascii_digit());
    let month_name = match words.as_slice() {
        [first, second, third] => {
            (is_day(first) && MONTHS.contains(&second.as_str()) && is_year(third))
                || (MONTHS.contains(&first.as_str()) && is_day(second) && is_year(third))
        }
        _ => false,
    };
    month_name.then_some(line)
}

/// One notice entry from printed text: `View Attachment` becomes the
/// attachment label (its session href is never read, so the URL is
/// always `None`), a printed date lifts out of the title.
fn notice_from_text(raw: &str) -> Option<Notice> {
    let mut title = raw.trim().to_string();
    let attachment = if norm(&title).contains("view attachment") {
        // Drop the affordance wording from the title, whatever case
        // or separator the ERP printed around it.
        if let Some(pos) = find_ascii_ci(&title, "view attachment") {
            title = clean(&format!(
                "{} {}",
                title.get(..pos).unwrap_or_default(),
                title
                    .get(pos + "view attachment".len()..)
                    .unwrap_or_default()
            ));
        }
        Some(NoticeAttachment {
            label: Some("View Attachment".to_string()),
            url: None,
        })
    } else {
        None
    };
    let date = date_in(&title);
    if let Some(date) = &date {
        title = clean(&title.replace(date.as_str(), " "));
    }
    let title = clean(&title.replace('|', " "));
    let title = title
        .trim_matches(|c: char| matches!(c, '-' | ':' | '·' | '•'))
        .trim()
        .to_string();
    // A bare count (`Announcement 0`), the empty-state sentence and
    // a lone date are widget state, never a notice title.
    if title.is_empty()
        || is_empty_marker(&title)
        || title.bytes().all(|b| b.is_ascii_digit())
        || date_line(&title).is_some()
    {
        return None;
    }
    Some(Notice {
        id: None,
        title,
        date,
        category: None,
        body: None,
        attachment,
        source: None,
        expires_on: None,
    })
}

/// Notice-shaped widget (Notice/News, Announcement, Notifications).
/// Notice/News prints article blocks — a date line, a title-link
/// line, a `View Attachment` link line — and its auto-open modal
/// repeats the same entries in a headerless iframe grid (2 entries,
/// 1 per page), so both shapes are collected and exact duplicates
/// (same title + date) collapse to one: the modal must neither
/// double the list nor, showing one page, hide the widget's second
/// entry. Announcement prints a bare count (`0` = no entries, and
/// the type carries no count field) and Notifications the
/// `No records to display` line; both parse as empty, never as a
/// notice titled `0` / that sentence. Attachment hrefs are never
/// read, so the URL is always `None` and only the label survives.
fn real_notices(page: &RealPage, widget: Widget) -> Vec<Notice> {
    let mut notices: Vec<Notice> = Vec::new();
    let push = |notices: &mut Vec<Notice>, notice: Notice| {
        if !notices
            .iter()
            .any(|kept| kept.title == notice.title && kept.date == notice.date)
        {
            notices.push(notice);
        }
    };

    // Article blocks / plain lines under every heading occurrence
    // (the widget, plus the modal's own heading when it prints one).
    for pos in page.anchor_positions(widget) {
        let (start, end) = page.section(pos);
        // The block being assembled: date seen, title seen,
        // attachment still to come.
        let mut pending: Option<Notice> = None;
        let flush = |notices: &mut Vec<Notice>, pending: &mut Option<Notice>| {
            if let Some(notice) = pending.take()
                && !notice.title.is_empty()
            {
                push(notices, notice);
            }
        };
        for line in page.lines.get(start..end).unwrap_or_default() {
            if line.kind == LineKind::TableRow {
                continue;
            }
            let text = line.text.trim();
            if is_empty_marker(text) || text.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            if norm(text) == "view attachment" {
                if let Some(notice) = pending.as_mut() {
                    notice.attachment = Some(NoticeAttachment {
                        label: Some("View Attachment".to_string()),
                        url: None,
                    });
                }
                continue;
            }
            if let Some(date) = date_line(text) {
                flush(&mut notices, &mut pending);
                pending = Some(Notice {
                    id: None,
                    title: String::new(),
                    date: Some(date),
                    category: None,
                    body: None,
                    attachment: None,
                    source: None,
                    expires_on: None,
                });
                continue;
            }
            match notice_from_text(text) {
                // A whole entry on one line (or one list item).
                Some(mut notice)
                    if line.kind == LineKind::ListItem
                        || notice.date.is_some()
                        || notice.attachment.is_some() =>
                {
                    if notice.date.is_none() {
                        if let Some(mut held) = pending.take() {
                            notice.date = held.date.take();
                            if notice.attachment.is_none() {
                                notice.attachment = held.attachment.take();
                            }
                            if !held.title.is_empty() {
                                push(&mut notices, held);
                            }
                        }
                    } else {
                        flush(&mut notices, &mut pending);
                    }
                    push(&mut notices, notice);
                }
                // A bare title line: it completes a pending dated
                // block, or starts a block awaiting its attachment.
                Some(notice) => match pending.as_mut() {
                    Some(held) if held.title.is_empty() => held.title = notice.title,
                    _ => {
                        flush(&mut notices, &mut pending);
                        pending = Some(notice);
                    }
                },
                None => {}
            }
        }
        flush(&mut notices, &mut pending);
    }

    // Headerless grid rows (the modal): each row's cells together
    // are one entry — date, title and View Attachment in some
    // column order, lifted out by `notice_from_text`.
    for table in page.tables_for(widget) {
        for row in data_rows(&table.rows) {
            if let Some(notice) = notice_from_text(&row.join(" | ")) {
                push(&mut notices, notice);
            }
        }
    }
    notices
}

fn real_today(page: &RealPage) -> ErpResult<Vec<TodayTimetableEntry>> {
    // Verified header `Slot | CCode`, zero rows on the real check.
    let rows = exact_widget_rows(
        page,
        Widget::Today,
        "Today's Time Table",
        &["Slot", "CCode"],
    )?;
    let mut entries = Vec::new();
    for row in &rows {
        match (cell(row, 0), cell(row, 1)) {
            (Some(slot_label), Some(course_code)) => entries.push(TodayTimetableEntry {
                slot_label,
                course_code,
            }),
            // A printed row missing its slot or code is drift; a
            // header with no rows at all never reaches here.
            _ => {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "today's timetable row missing slot/code: {:?}",
                        short(&row.join(" | "))
                    ),
                ));
            }
        }
    }
    Ok(entries)
}

/// Class Time Table grid, dashboard-local: the verified shape is
/// `Time | Day | Monday | Tuesday | Wednesday | Thursday | Friday |
/// Saturday` with one row per time slot (7 on the real check) and
/// course codes in the weekday cells — NOT the `Day | Slot | CCode`
/// row shape the dedicated timetable parser anchors on, so that
/// parser cannot read this widget and this grid parse stays here.
/// The shared helpers are reused unchanged: `parse_class_weekday`
/// (Mon–Sat only) and `push_class_slot` (agreeing duplicates
/// collapse, conflicting duplicates are drift). The `Day` column's
/// cells carry no slot data and are ignored; blank/dash weekday
/// cells are free slots. A row with codes but no Time is drift.
fn real_class(page: &RealPage) -> ErpResult<Vec<TimetableSlot>> {
    let rows = exact_widget_rows(
        page,
        Widget::Class,
        "Class Time Table",
        &[
            "Time",
            "Day",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ],
    )?;
    const WEEKDAYS: [&str; 6] = [
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let mut slots = Vec::new();
    let mut seen = HashMap::new();
    for row in &rows {
        let codes: Vec<Option<String>> = (0..6).map(|day| cell(row, day + 2)).collect();
        if codes.iter().all(Option::is_none) {
            continue;
        }
        let Some(slot_label) = cell(row, 0) else {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "class timetable row has codes but no Time: {:?}",
                    short(&row.join(" | "))
                ),
            ));
        };
        let (start_min, end_min) = parse_slot_range(&slot_label);
        for (day, code) in WEEKDAYS.iter().zip(codes) {
            let Some(course_code) = code else { continue };
            push_class_slot(
                PAGE,
                &mut slots,
                &mut seen,
                TimetableSlot {
                    weekday: parse_class_weekday(PAGE, day)?,
                    slot_label: slot_label.clone(),
                    start_min,
                    end_min,
                    course_code,
                    course_name: None,
                    faculty: None,
                    room: None,
                },
            )?;
        }
    }
    Ok(slots)
}

fn parse_u32_cell(raw: &str) -> Option<u32> {
    let raw = raw.trim();
    (!raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()))
        .then(|| raw.parse().ok())
        .flatten()
}

/// A percent cell as printed (`89.23` or `89.23%`), strictly a
/// plain decimal — `1e2`/`NaN` spellings never parse.
fn parse_percent_cell(raw: &str) -> Option<f32> {
    let raw = raw.trim().strip_suffix('%').unwrap_or(raw.trim()).trim();
    let valid = !raw.is_empty()
        && raw.matches('.').count() <= 1
        && raw.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && raw.chars().next().is_some_and(|c| c.is_ascii_digit())
        && raw.chars().last().is_some_and(|c| c.is_ascii_digit());
    valid.then(|| raw.parse::<f32>().ok()).flatten()
}

fn real_attendance_subjects(page: &RealPage) -> ErpResult<Vec<DashboardAttendanceRow>> {
    // The second `Attendance` widget: verified header
    // `Subject | Lectures | %` with one combined row, the Lectures
    // cell printing present/total (`116/130` shape). Separate
    // Present/Total columns were a guess and are pruned — a table
    // under either Attendance heading with any other header is
    // drift via `exact_widget_rows`.
    let rows = exact_widget_rows(
        page,
        Widget::Attendance,
        "Attendance",
        &["Subject", "Lectures", "%"],
    )?;
    let mut subjects = Vec::new();
    for row in &rows {
        let (Some(subject), Some(lectures)) = (cell(row, 0), cell(row, 1)) else {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "attendance row missing subject/lectures: {:?}",
                    short(&row.join(" | "))
                ),
            ));
        };
        let mut parts = lectures.split('/');
        let (present, total) = match (
            parts.next().and_then(parse_u32_cell),
            parts.next().and_then(parse_u32_cell),
            parts.next(),
        ) {
            (Some(present), Some(total), None) => (present, total),
            _ => {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "attendance lectures cell is not present/total: {:?}",
                        short(&lectures)
                    ),
                ));
            }
        };
        if present > total {
            return Err(ErpError::layout(
                PAGE,
                format!("subject lectures present {present} exceeds total {total}"),
            ));
        }
        // The printed percent is kept verbatim, not cross-checked
        // against present/total (whether ERP % counts OD is
        // unverified); above 100 is drift.
        let percent = match cell(row, 2) {
            Some(raw) => {
                let value = parse_percent_cell(&raw).ok_or_else(|| {
                    ErpError::layout(
                        PAGE,
                        format!("attendance percent is not a number: {:?}", short(&raw)),
                    )
                })?;
                // A present value stays present unless it is drift.
                checked_percent(Some(value), "subject")?
            }
            None => None,
        };
        subjects.push(DashboardAttendanceRow {
            subject,
            lectures_present: present,
            lectures_total: total,
            percent,
        });
    }
    Ok(subjects)
}

/// Institute Details is institute data, not an identity/payment
/// record: a personal or payment label printed in the block is
/// stripped, never cached (same rule as the admit-card page).
fn is_personal_or_payment_label(label: &str) -> bool {
    let n = norm(label);
    if matches!(n.as_str(), "name" | "student name" | "candidate name") {
        return true;
    }
    n.split(' ').any(|token| {
        matches!(
            token,
            "student"
                | "candidate"
                | "prn"
                | "roll"
                | "enrollment"
                | "enrolment"
                | "email"
                | "mobile"
                | "phone"
                | "dob"
                | "birth"
                | "aadhaar"
                | "aadhar"
                | "photo"
                | "signature"
                | "gender"
                | "caste"
                | "religion"
                | "father"
                | "mother"
                | "guardian"
                | "blood"
                | "username"
                | "password"
                | "fee"
                | "fees"
                | "payment"
                | "pay"
                | "paid"
                | "receipt"
                | "transaction"
                | "gateway"
                | "upi"
                | "billing"
                | "invoice"
                | "amount"
                | "balance"
        )
    })
}

fn real_institute(page: &RealPage) -> Vec<LabelValue> {
    // Label/value block: table rows of two cells, `Label: value`
    // lines, or alternating label/value lines. No header row is
    // verified, so none is skipped on a guess.
    let mut fields = Vec::new();
    for table in page.tables_for(Widget::Institute) {
        for row in data_rows(&table.rows) {
            if let [label, value, ..] = row.as_slice()
                && !label.trim().is_empty()
                && !value.trim().is_empty()
            {
                fields.push(LabelValue {
                    label: label.trim().trim_end_matches(':').to_string(),
                    value: value.trim().to_string(),
                });
            }
        }
    }
    fields.retain(|field| !is_personal_or_payment_label(&field.label));
    if !fields.is_empty() {
        return fields;
    }
    if let Some(pos) = page.anchor_positions(Widget::Institute).last() {
        let (start, end) = page.section(*pos);
        let lines: Vec<&str> = page
            .lines
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .filter(|line| line.kind != LineKind::TableRow)
            .map(|line| line.text.trim())
            .filter(|line| !line.is_empty() && !is_empty_marker(line))
            .collect();
        for line in &lines {
            if let Some((label, value)) = line.split_once(':') {
                let (label, value) = (label.trim(), value.trim());
                if !label.is_empty() && !value.is_empty() && label.len() <= 64 {
                    fields.push(LabelValue {
                        label: label.to_string(),
                        value: value.to_string(),
                    });
                }
            }
        }
        if fields.is_empty() && lines.len() >= 2 && lines.len() % 2 == 0 {
            for pair in lines.as_chunks::<2>().0 {
                fields.push(LabelValue {
                    label: pair[0].trim_end_matches(':').to_string(),
                    value: pair[1].to_string(),
                });
            }
        }
    }
    fields.retain(|field| !is_personal_or_payment_label(&field.label));
    fields
}

fn real_exams(page: &RealPage) -> ErpResult<Vec<ExamSlot>> {
    // Verified header `Exam Date | Slot | CCode | Course | Semester
    // | Regular / Backlog` (4 rows, Sem III Regular, on the check).
    let rows = exact_widget_rows(
        page,
        Widget::Exam,
        "Exam Time Table",
        &[
            "Exam Date",
            "Slot",
            "CCode",
            "Course",
            "Semester",
            "Regular / Backlog",
        ],
    )?;
    let mut exams = Vec::new();
    for row in &rows {
        match (cell(row, 0), cell(row, 1), cell(row, 2), cell(row, 5)) {
            (Some(date), Some(slot_label), Some(course_code), Some(kind)) => {
                let (start_min, end_min) = parse_slot_range(&slot_label);
                exams.push(ExamSlot {
                    date,
                    slot_label,
                    start_min,
                    end_min,
                    course_code,
                    course_name: cell(row, 3),
                    semester: cell(row, 4),
                    registration_kind: ExamRegistrationKind::parse(&kind),
                });
            }
            _ => {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "exam timetable row missing date/slot/code/kind: {:?}",
                        short(&row.join(" | "))
                    ),
                ));
            }
        }
    }
    Ok(exams)
}

fn real_placement(page: &RealPage) -> ErpResult<Vec<PlacementDrive>> {
    // Verified header `Company Name | Scheduled Date | Salary /
    // Stipend | Eligibility | Degree & Branch`, zero rows on the
    // real check — headers-only is empty, not drift.
    let rows = exact_widget_rows(
        page,
        Widget::Placement,
        "Placement Details",
        &[
            "Company Name",
            "Scheduled Date",
            "Salary / Stipend",
            "Eligibility",
            "Degree & Branch",
        ],
    )?;
    let mut drives = Vec::new();
    for row in &rows {
        let Some(company) = cell(row, 0) else {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "placement row missing company name: {:?}",
                    short(&row.join(" | "))
                ),
            ));
        };
        drives.push(PlacementDrive {
            company,
            date: cell(row, 1),
            salary: cell(row, 2),
            eligibility: cell(row, 3),
            degree_branch: cell(row, 4),
        });
    }
    Ok(drives)
}

fn real_holidays(page: &RealPage) -> ErpResult<Vec<Holiday>> {
    // Verified shape is NO table: heading + `No records to display`.
    // A populated table's headers are unverified, so rows are read
    // positionally (title, date, optional day) with no header
    // synonyms; a first row whose second cell is not a date is the
    // header, any later such row is drift.
    let Some(table) = page.tables_for(Widget::Holidays).into_iter().next() else {
        return Ok(Vec::new());
    };
    if table.has_rowspan {
        return Err(ErpError::layout(
            PAGE,
            "holiday table carries a rowspan cell — columns would shift",
        ));
    }
    let mut holidays = Vec::new();
    for (index, row) in data_rows(&table.rows).enumerate() {
        match (cell(row, 0), cell(row, 1)) {
            (Some(title), Some(date)) if date_in(&date).is_some() || date_line(&date).is_some() => {
                holidays.push(Holiday {
                    title,
                    date,
                    day: cell(row, 2),
                });
            }
            _ if index == 0 => continue,
            _ => {
                return Err(ErpError::layout(
                    PAGE,
                    format!(
                        "holiday row missing title/date: {:?}",
                        short(&row.join(" | "))
                    ),
                ));
            }
        }
    }
    Ok(holidays)
}

/// Scalar widget value printed on its heading line or in the few
/// lines under it, before the next widget. `occurrence` picks which
/// heading of that name owns the value (the overall % is the FIRST
/// `Attendance`; the subject table is the second), so a later
/// same-named widget's figures are never borrowed.
fn scalar_at<T>(
    page: &RealPage,
    widget: Widget,
    occurrence: usize,
    extract: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let pos = *page.anchor_positions(widget).get(occurrence)?;
    let heading_idx = page.anchors.get(pos).map(|(idx, _)| *idx)?;
    if let Some(value) = page
        .lines
        .get(heading_idx)
        .and_then(|line| extract(&line.text))
    {
        return Some(value);
    }
    let (start, end) = page.section(pos);
    for line in page
        .lines
        .get(start..end.min(start + 10))
        .unwrap_or_default()
    {
        if line.kind == LineKind::TableRow {
            continue;
        }
        if let Some(value) = extract(&line.text) {
            return Some(value);
        }
    }
    None
}

/// Scalar value when every occurrence of the widget agrees; two
/// printed figures that disagree are unknown (`None`), never
/// first-wins — the same rule the assignments parser applies.
fn scalar_agreed<T: PartialEq>(
    page: &RealPage,
    widget: Widget,
    extract: impl Fn(&str) -> Option<T>,
) -> Option<T> {
    let mut agreed: Option<T> = None;
    for occurrence in 0..page.anchor_positions(widget).len() {
        if let Some(value) = scalar_at(page, widget, occurrence, &extract) {
            match &agreed {
                None => agreed = Some(value),
                Some(previous) if *previous != value => return None,
                Some(_) => {}
            }
        }
    }
    agreed
}

fn parse_dashboard_real(html: &str, fetched_at_unix: u64) -> ErpResult<DashboardData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let page = scan_real(html)?;
    // No exact widget heading at all = not the dashboard (login
    // page, drifted layout): loud error, never an empty payload
    // that could overwrite a good cache. Headings with no rows
    // under them ARE recognised — the real empty states print
    // exactly that.
    if page.anchors.is_empty() {
        return Err(ErpError::layout(
            PAGE,
            "no recognised dashboard widget heading",
        ));
    }
    Ok(DashboardData {
        institute: real_institute(&page),
        // The overall % is the FIRST Attendance widget; the
        // subject table is the second and prints its own percent
        // in a table row (never a scalar line), so agreement
        // across occurrences cannot borrow it.
        attendance_overall_percent: checked_percent(
            scalar_agreed(&page, Widget::Attendance, percent_in),
            "overall",
        )?,
        assignments_count: scalar_agreed(&page, Widget::Assignments, |line| {
            count_in(line, "assignments")
        }),
        announcements: real_notices(&page, Widget::Announcements),
        notifications: real_notices(&page, Widget::Notifications),
        today_timetable: real_today(&page)?,
        class_timetable: real_class(&page)?,
        attendance_by_subject: real_attendance_subjects(&page)?,
        exam_timetable: real_exams(&page)?,
        placement: real_placement(&page)?,
        holidays: real_holidays(&page)?,
        notices: real_notices(&page, Widget::Notices),
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One institute-details row carrying the per-row maximum of 256
    /// generic fields (~1.1 KiB of body per row).
    fn institute_row() -> String {
        format!(
            "<tr data-mock-row=\"institute-details\" data-fields=\"{}\">",
            "a=b;".repeat(256)
        )
    }

    #[test]
    fn institute_fields_share_the_page_total_cap() {
        // Normal body parses and retains every field.
        let html = format!("<!-- MOCK FIXTURE -->{}", institute_row().repeat(2));
        let data = parse_dashboard(&html, 0).expect("small dashboard parses");
        assert_eq!(data.institute.len(), 512);

        // Crafted body: 500 rows x 256 fields = 128_000 fields from
        // ~0.53 MiB — each row is within the per-row cap and the row
        // count within MAX_ROWS, but the page total exceeds
        // MAX_TOTAL_FIELDS (100_000). Before the shared budget this
        // materialised all 128k LabelValues; a full 16 MiB body
        // reached ~3.9M. Must now fail safe with a layout error.
        let html = format!("<!-- MOCK FIXTURE -->{}", institute_row().repeat(500));
        assert!(html.len() < 16 * 1024 * 1024);
        assert!(parse_dashboard(&html, 0).is_err());
    }

    #[test]
    fn row_kinds_share_the_page_row_cap() {
        // 6_000 rows of each of two kinds: each kind alone is under
        // MAX_ROWS (10_000), combined they exceed it. Before the
        // shared budget the dashboard retained all 12_000 (and up to
        // ~70k+ across its ten kinds).
        let today = "<tr data-mock-row=\"today-timetable\" data-slot=\"09:00-10:00\" data-code=\"MOCK101\">";
        let notice = "<tr data-mock-row=\"notice\" data-title=\"N\">";
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            today.repeat(6_000),
            notice.repeat(6_000)
        );
        assert!(parse_dashboard(&html, 0).is_err());

        // Same kinds at normal scale still parse.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            today.repeat(3),
            notice.repeat(2)
        );
        let data = parse_dashboard(&html, 0).expect("small dashboard parses");
        assert_eq!(data.today_timetable.len(), 3);
        assert_eq!(data.notices.len(), 2);
    }

    #[test]
    fn percent_above_100_is_drift() {
        let html = "<!-- MOCK FIXTURE --><body data-mock-attendance-overall-percent=\"100\">";
        assert!(parse_dashboard(html, 0).is_ok());
        let html = "<!-- MOCK FIXTURE --><body data-mock-attendance-overall-percent=\"100.01\">";
        assert!(parse_dashboard(html, 0).is_err());
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"dashboard-attendance\" \
                    data-subject=\"Mock\" data-present=\"40\" data-total=\"40\" \
                    data-percent=\"999\"></tr>";
        assert!(parse_dashboard(html, 0).is_err());
    }

    #[test]
    fn blank_institute_fields_are_drift_not_a_widget() {
        // Labels with every value blank: same drift as no fields,
        // even when another widget would make the page non-empty.
        let html = "<!-- MOCK FIXTURE --><body data-mock-assignments-count=\"3\">\
                    <tr data-mock-row=\"institute-details\" \
                    data-fields=\"Institute=;City=  \"></tr></body>";
        assert!(parse_dashboard(html, 0).is_err());
        // One real value among blanks still parses.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"institute-details\" \
                    data-fields=\"Institute=Mock Institute;City=\"></tr>";
        let data = parse_dashboard(html, 0).expect("institute row parses");
        assert_eq!(data.institute.len(), 2);
    }

    #[test]
    fn sunday_class_timetable_row_is_drift() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"class-timetable\" \
                    data-day=\"Sunday\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">";
        assert!(parse_dashboard(html, 0).is_err());
    }

    #[test]
    fn unknown_weekday_error_does_not_echo_the_whole_cell() {
        let day = "x".repeat(10_000);
        let html = format!(
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"class-timetable\" \
             data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
        );
        let err = parse_dashboard(&html, 0).expect_err("unknown weekday fails");
        assert!(
            err.to_string().len() < 200,
            "error must stay bounded: {} bytes",
            err.to_string().len()
        );
    }
    #[test]
    fn hidden_and_textarea_widgets_do_not_anchor() {
        // Hidden copy + textarea copy of a widget invent nothing;
        // the visible widget alone counts.
        let html = "<div style=\"display:none\"><h2>Assignments</h2><div>9</div></div>                    <textarea><h2>Assignments</h2>7</textarea>                    <h2>Assignments</h2><div>0</div>";
        let data = parse_dashboard(html, 0).expect("visible widget parses");
        assert_eq!(data.assignments_count, Some(0));
        // Two visible widgets disagreeing: unknown, never first.
        let html = "<h2>Assignments</h2><div>3</div><h2>Assignments</h2><div>5</div>";
        let data = parse_dashboard(html, 0).expect("conflict parses unknown");
        assert_eq!(data.assignments_count, None);
    }

    #[test]
    fn unclosed_cells_and_template_widgets() {
        // Omitted </td>/</tr> are legal HTML: the row still parses.
        let html = "<h2>Today's Time Table</h2><table>                    <tr><th>Slot<th>CCode                    <tr><td>09:00-10:00<td>MOCK301</table>";
        let data = parse_dashboard(html, 0).expect("unclosed cells parse");
        assert_eq!(data.today_timetable.len(), 1);
        assert_eq!(data.today_timetable[0].course_code, "MOCK301");
        // Template content is never rendered: no widget anchors.
        let html = "<template><h2>Assignments</h2><div>7</div></template>";
        assert!(parse_dashboard(html, 0).is_err());
    }
}
