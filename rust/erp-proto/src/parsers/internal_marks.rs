//! Internal Marks parser: the course table, in the two shapes the
//! real checks actually saw (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md,
//! docs/ERP-REAL-CHECK-2026-12-22.md). No assumed header is kept.
//!
//! **Shape A** — Student Complete Detail → Internal Marks tab
//! (Session DECEMBER 2026): headers exactly
//! `[Show | SESSION NAME | COURSE NAME | Internal Mark]`, 9 rows, no
//! summary row. The course code is the link text in the `Show`
//! column, the course name is verbatim (a `(Practical)` suffix is
//! part of the name, never stripped), and `Internal Mark` (singular)
//! is the obtained figure. The session name printed on every row is
//! the page's `session` when all rows agree; conflicting row
//! sessions make it `None` (never first-wins). The heading
//! parenthetical (`Internal Marks (Session DECEMBER 2026)`, the
//! shape the real checks printed) supplies the session when no row
//! prints one (an anchored-but-empty tab still names its term for
//! discovery composition) and must agree with the rows when both
//! print — a disagreement is `None`, never either side winning,
//! and a printed heading conflict is not resurrected by the rows.
//! Session labels canonicalise where the ERP's spellings are
//! proven equivalent (`December 2026` = `DECEMBER 2026`, the
//! printed form). `semester` is not printed on this tab and stays
//! `None` — discovery composes it from Course Registered /
//! Attendance — unless the anchored heading parenthetical itself
//! prints it (`(Sem III)`), in which case that fixed text is read
//! canonicalised (`III`), never invented. The heading scan is
//! anchored against poisoning: only visible, non-cell text
//! before the anchored table, the phrase starting its segment
//! and the parenthetical ending it — a notice, footer, hidden
//! pane or other-tab heading supplies nothing.
//!
//! **Shape B** — the earlier check's different page/shape (possibly
//! Academic → Assignment Marks or a popup; its headers were not
//! recorded): 9 subjects, obtained 20–24, theory codes included
//! (e.g. `2310211T`), no maximum. Because its headers are
//! unrecorded, only a narrow vocabulary anchors it — a
//! `Course Code`/`Subject Code` column, an optional
//! `Course Name`/`Subject Name`, an
//! `Obtained Marks`/`Marks Obtained`/`Internal Marks` column and an
//! optional `Sr. No.` — mapped by header text, never by position.
//! Guessed synonyms (`Paper …`, plain `Marks`, `Total Marks`, a
//! `Max Marks` column, any other extra column) do not anchor: they
//! were never seen on either shape, so they are drift, loudly.
//!
//! Neither shape prints a maximum, so max stays absent (`None` on
//! components) — never invented, and a max column is never read as
//! obtained. Component-wise marks are the row popup's grain
//! (`internal_marks_detail`), so `components` stays empty here.
//! Course codes are digits + `T`/`L` suffix and are kept verbatim:
//! the suffix is the theory/lab type (theory rows carry it too), so
//! `2310218T` and `2310218L` are different courses and joins key on
//! the full code. No assessment scheme/maxima are assumed.
//!
//! Extraction is header-anchored: the first row matching Shape A
//! exactly or the Shape B vocabulary anchors the table, and the data
//! rows of that table follow it. Layout/navigation tables before
//! it, comments and script/style bodies are ignored. A body with no
//! such header row (login bounce, drifted layout) is a layout
//! error, never a silent empty list; an anchored table with no data
//! rows (or a "no records" row) is a recognised empty. The mock
//! fixture format (`data-mock-row`, see `parsers::mod` docs) remains
//! as a fallback for fixtures only, selected by its explicit marker.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_page_attr, mock_rows};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{InternalMarksCourse, InternalMarksData};

pub const PAGE: &str = "internal_marks";

/// Most cells materialised from one real table row (the tab prints a
/// handful of columns); bounds a hostile row of tiny cells.
const MAX_CELLS_PER_ROW: usize = 64;
/// Most `<tr>` segments scanned in one body, all tables combined.
const MAX_SCANNED_ROWS: usize = 50_000;
/// Longest cell text retained; a course name is far below this.
const MAX_CELL_BYTES: usize = 64 * 1024;

/// Session/semester are term identity, not display text: this page is
/// term-scoped, and `TermKey::new` refuses control characters and
/// labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the page under an identity no
/// later fetch may use and pour raw controls into logs via `Debug` —
/// the same reasoning as `MockRow::require_identity` for the course
/// code. Absent stays `None` (never invented); present-but-malformed
/// is drift. The value itself is never echoed in the error.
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

const ROMAN_SEMESTERS: [&str; 12] = [
    "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
];

/// Canonical semester identity: the ERP prints the same semester
/// as `III` (course rows, attendance combobox) and as fixed text
/// `Sem III` / `Semester III`; those spellings are one term, so
/// they canonicalise to the bare roman numeral the rows print.
/// Anything else rides verbatim (whitespace collapsed) — no
/// other equivalence is assumed.
fn canonical_semester(label: &str) -> String {
    let collapsed = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut words = collapsed.split_whitespace();
    let roman = match (words.next(), words.next(), words.next()) {
        (Some(only), None, None) => Some(only),
        (Some(prefix), Some(value), None)
            if prefix
                .trim_end_matches(['.', ':', '-'])
                .eq_ignore_ascii_case("sem")
                || prefix
                    .trim_end_matches(['.', ':', '-'])
                    .eq_ignore_ascii_case("semester") =>
        {
            Some(value)
        }
        _ => None,
    };
    match roman {
        Some(value)
            if ROMAN_SEMESTERS
                .iter()
                .any(|want| value.eq_ignore_ascii_case(want)) =>
        {
            value.to_ascii_uppercase()
        }
        _ => collapsed,
    }
}

/// Canonical session identity: `December 2026` and the ERP's
/// printed `DECEMBER 2026` are one session; a month-name + year
/// label canonicalises to the printed uppercase form. Other
/// session shapes (`2025-26`) ride verbatim.
fn canonical_session(label: &str) -> String {
    const MONTHS: [&str; 12] = [
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
    ];
    let collapsed = label.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut words = collapsed.split_whitespace();
    if let (Some(month), Some(year), None) = (words.next(), words.next(), words.next())
        && MONTHS.iter().any(|want| month.eq_ignore_ascii_case(want))
        && year.len() == 4
        && year.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("{} {year}", month.to_ascii_uppercase());
    }
    collapsed
}

/// One printed term label from the page's own sources: absent,
/// one agreed canonical value, or conflicting prints. Conflict
/// is distinct from absent — it must not fall through to another
/// source (or the rows) and resurrect a guess.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PrintedTerm {
    Absent,
    Value(String),
    Conflict,
}

impl PrintedTerm {
    fn merge(&mut self, value: String) {
        match self {
            PrintedTerm::Absent => *self = PrintedTerm::Value(value),
            PrintedTerm::Value(existing) if *existing == value => {}
            PrintedTerm::Value(_) => *self = PrintedTerm::Conflict,
            PrintedTerm::Conflict => {}
        }
    }
}

pub fn parse_internal_marks(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    // Fixtures only: the explicit mock marker selects the mock format.
    // A real ERP body never carries it and goes through the
    // header-anchored table extraction below.
    if crate::parsers::mock_html::has_mock_marker(html) {
        return parse_mock(html, fetched_at_unix);
    }
    parse_real_table(html, fetched_at_unix)
}

fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "internal-marks-course", &mut budget)? {
        courses.push(InternalMarksCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            // Obtained as printed on the tab; absent = not posted,
            // never 0. There is no max column to read.
            obtained: row.opt_f32(PAGE, "obtained")?,
            components: Vec::new(),
        });
    }
    Ok(InternalMarksData {
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        courses,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real HTML table extraction (header-anchored, no HTML parser dependency).
// ---------------------------------------------------------------------------

/// Column mapping read off the header row's own text.
struct Columns {
    code: usize,
    name: Option<usize>,
    obtained: usize,
    /// Shape A's `SESSION NAME` column; Shape B prints none.
    session: Option<usize>,
}

/// One `<tr>` segment: byte offset in the cleaned body plus its cells.
struct Row {
    start: usize,
    cells: Vec<String>,
}

fn parse_real_table(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksData> {
    let cleaned = strip_comments_and_raw_text(html);
    let rows = extract_rows(&cleaned)?;
    let Some((header_index, columns)) = rows
        .iter()
        .enumerate()
        .find_map(|(index, row)| classify_header(&row.cells).map(|cols| (index, cols)))
    else {
        return Err(ErpError::layout(
            PAGE,
            "no internal-marks table header (Shape A Show/SESSION NAME/COURSE NAME/\
             Internal Mark, or Shape B code + obtained columns) found",
        ));
    };
    // Data rows belong to the anchored table only: stop at its
    // closing tag so a following table's rows never leak in.
    let header_start = rows.get(header_index).map_or(0, |row| row.start);
    let table_end = anchored_table_end(&cleaned, header_start);

    let mut courses = Vec::new();
    // Shape A prints the session on every row: collect the printed
    // values (blank cells carry no vote) and resolve after the loop.
    let mut printed_sessions: Vec<String> = Vec::new();
    for row in rows.iter().skip(header_index + 1) {
        if row.start >= table_end {
            break;
        }
        if row.cells.iter().all(|cell| cell.is_empty()) {
            continue; // spacer row
        }
        // A repeated header (long tables) or a one-cell footer/pager
        // row is not a course. A one-cell "no records" row before any
        // course is the recognised empty state.
        if classify_header(&row.cells).is_some() {
            continue;
        }
        let non_empty: Vec<&str> = row
            .cells
            .iter()
            .map(String::as_str)
            .filter(|cell| !cell.is_empty())
            .collect();
        let only_cell = non_empty.first().copied().unwrap_or_default();
        if non_empty.len() == 1
            && (row.cells.len() == 1
                || is_no_records(only_cell)
                || only_cell.bytes().all(|b| b.is_ascii_digit()))
        {
            // One-cell (or colspan-padded) message/pager/footer row:
            // a "no records" one before any course is the recognised
            // empty state; either way the course rows are done.
            break;
        }
        if is_total_row(&row.cells) {
            continue;
        }
        if courses.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        if let Some(index) = columns.session {
            let printed = row
                .cells
                .get(index)
                .map_or("", String::as_str)
                .trim()
                .to_string();
            // Canonical for identity: `December 2026` rows and a
            // `DECEMBER 2026` heading are one session, not a
            // conflict.
            let printed = canonical_session(&printed);
            if !printed.is_empty() && !printed_sessions.contains(&printed) {
                printed_sessions.push(printed);
            }
        }
        courses.push(parse_course_row(&row.cells, &columns)?);
    }
    // One agreed printed session is the page's session; the
    // heading parenthetical supplies it when no row prints one
    // and must agree when both print. Conflicting row sessions,
    // conflicting headings, or rows-vs-heading disagreement stay
    // `None` — a first-wins pick would file every course under a
    // guessed term identity, and the rows never resurrect a
    // heading conflict. The heading scan reads only the body
    // before the anchored table (see `heading_terms`).
    let (mut heading_session, mut heading_semester) =
        heading_terms(cleaned.get(..header_start).unwrap_or_default());
    // Live single-page shape (18:13 IST, 23 Dec 2026): every
    // pane rides in one body and the persistent summary prints
    // Semester as plain text / displays the current Session
    // (not in the combobox options). Those are optional labels
    // merged as equals with the heading print — a conflict
    // stays unknown, never a guess.
    for (key, target) in [
        ("session", &mut heading_session),
        ("semester", &mut heading_semester),
    ] {
        match crate::parsers::term_labels::displayed_term(&cleaned, key) {
            crate::parsers::term_labels::DisplayedTerm::Absent => {}
            crate::parsers::term_labels::DisplayedTerm::Value(value) => target.merge(value),
            crate::parsers::term_labels::DisplayedTerm::Conflict => {
                *target = PrintedTerm::Conflict;
            }
        }
    }
    let session = match (printed_sessions.as_slice(), heading_session) {
        ([only], PrintedTerm::Absent) => checked_term_label("session name", Some(only.clone()))?,
        ([only], PrintedTerm::Value(heading)) if *only == heading => {
            checked_term_label("session name", Some(only.clone()))?
        }
        ([], PrintedTerm::Value(heading)) => checked_term_label("heading session", Some(heading))?,
        _ => None,
    };
    Ok(InternalMarksData {
        // Semester is printed on neither shape's rows; only an
        // anchored heading parenthetical naming it supplies it.
        // Never invented.
        semester: checked_term_label(
            "heading semester",
            match heading_semester {
                PrintedTerm::Value(value) => Some(value),
                PrintedTerm::Absent | PrintedTerm::Conflict => None,
            },
        )?,
        session,
        courses,
        fetched_at_unix,
    })
}

/// Session/semester from the heading parenthetical the real tab
/// prints: `Internal Marks (Session DECEMBER 2026)` (a bare
/// `(DECEMBER 2026)` reads the same; `(Sem III)` names the fixed
/// semester). Poisoning guard: the caller passes only the body
/// before the anchored table, hidden and table-cell text is
/// excluded, the phrase must start its printed segment and the
/// parenthetical must end it — the tab list's bare
/// `Internal Marks` link, a notice sentence, a hidden other-tab
/// pane and a footer heading all supply nothing. A qualifier
/// parenthetical (`(Regular)`) names neither label. Conflicting
/// heading prints are a conflict, never first-wins. Reads the
/// comment/raw-text-stripped body, so a heading spelled inside a
/// script supplies nothing; tags are handled quote-aware, so
/// attribute text cannot either.
fn heading_terms(before_table: &str) -> (PrintedTerm, PrintedTerm) {
    let mut session = PrintedTerm::Absent;
    let mut semester = PrintedTerm::Absent;
    for segment in printed_segments(before_table) {
        let Some(inner) = heading_parenthetical(&segment, "internal marks") else {
            continue;
        };
        // One parenthetical may carry both labels, separated by
        // `,`/`;`; each part classifies on its own shape.
        for part in inner.split([',', ';']) {
            classify_heading_part(part.trim(), &mut session, &mut semester);
        }
    }
    (session, semester)
}

/// The parenthetical of an anchored heading segment:
/// `<phrase> (<inner>)` as the whole segment (bar trailing
/// sentence punctuation), phrase matched case-insensitively with
/// an optional leading `Student ` (the menu's page name). A
/// mid-sentence mention or trailing prose after the paren is
/// not a heading and supplies nothing.
fn heading_parenthetical(segment: &str, phrase: &str) -> Option<String> {
    let segment = segment.trim().trim_end_matches(['.', ':', ',']);
    let lower = segment.to_ascii_lowercase();
    let rest = lower
        .strip_prefix(phrase)
        .or_else(|| lower.strip_prefix(&format!("student {phrase}")))?;
    // Word boundary: `Internal Marksman (…)` is not the heading.
    if rest.chars().next().is_some_and(|c| c.is_alphanumeric()) {
        return None;
    }
    let inner = rest.trim_start().strip_prefix('(')?.strip_suffix(')')?;
    // A term label is a handful of characters; a long
    // parenthetical is prose, not term identity.
    if inner.len() > 64 {
        return None;
    }
    Some(inner.trim().to_string())
}

/// One heading-parenthetical part: `Session DECEMBER 2026`,
/// `DECEMBER 2026`, `Semester III`, `Sem III`, or a qualifier
/// that names neither label.
fn classify_heading_part(part: &str, session: &mut PrintedTerm, semester: &mut PrintedTerm) {
    if part.is_empty() || matches!(part, "-" | "–" | "—") || part.split_whitespace().count() > 4
    {
        return;
    }
    let strip_word = |word: &str| -> Option<String> {
        part.get(..word.len())
            .filter(|head| head.eq_ignore_ascii_case(word))
            .and_then(|_| part.get(word.len()..))
            .filter(|tail| tail.chars().next().is_none_or(|c| !c.is_alphanumeric()))
            .map(|tail| {
                tail.trim_start()
                    .trim_start_matches([':', '=', '-'])
                    .trim()
                    .to_string()
            })
    };
    if let Some(value) = strip_word("session") {
        if value.chars().any(|c| c.is_ascii_digit()) {
            session.merge(canonical_session(&value));
        }
        return;
    }
    if let Some(value) = strip_word("semester").or_else(|| strip_word("sem")) {
        let canonical = canonical_semester(&format!("Sem {value}"));
        if ROMAN_SEMESTERS.contains(&canonical.as_str()) {
            semester.merge(canonical);
        }
        return;
    }
    let canonical = canonical_semester(part);
    if ROMAN_SEMESTERS.contains(&canonical.as_str()) {
        semester.merge(canonical);
        return;
    }
    if part.chars().any(|c| c.is_ascii_digit()) && part.split_whitespace().count() <= 3 {
        session.merge(canonical_session(part));
    }
}

/// Visible printed segments of the cleaned body: text runs
/// between block-level tags, entities decoded, whitespace
/// collapsed. Inline tags (`span`, `b`, …) do not break a
/// segment, so a heading split across spans still reads whole;
/// hidden elements and table cells contribute nothing (a hidden
/// other-tab pane or a course-name cell cannot poison the term).
fn printed_segments(cleaned: &str) -> Vec<String> {
    const BLOCK: [&str; 24] = [
        "address",
        "article",
        "aside",
        "blockquote",
        "br",
        "caption",
        "dd",
        "div",
        "dl",
        "dt",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "header",
        "hr",
        "li",
    ];
    const BLOCK2: [&str; 10] = [
        "main", "nav", "ol", "p", "section", "table", "td", "th", "tr", "ul",
    ];
    let lower = cleaned.to_ascii_lowercase();
    let mut segments: Vec<String> = Vec::new();
    let mut current = String::new();
    // Open elements with their hidden flag; cell depth tracked
    // separately so cell text never joins a heading segment.
    let mut stack: Vec<(String, bool)> = Vec::new();
    let mut cell_depth = 0usize;
    let flush = |current: &mut String, segments: &mut Vec<String>| {
        let text = decode_entities(current)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !text.is_empty() {
            segments.push(text);
        }
        current.clear();
    };
    let mut i = 0;
    while i < cleaned.len() {
        let Some(rel) = cleaned.get(i..).and_then(|tail| tail.find('<')) else {
            if cell_depth == 0 && !stack.iter().any(|(_, hidden)| *hidden) {
                current.push_str(cleaned.get(i..).unwrap_or_default());
            }
            break;
        };
        let start = i + rel;
        if cell_depth == 0 && !stack.iter().any(|(_, hidden)| *hidden) {
            current.push_str(cleaned.get(i..start).unwrap_or_default());
        }
        let tail = lower.get(start..).unwrap_or_default();
        let (name, closing) = {
            let rest = tail.get(1..).unwrap_or_default();
            let (rest, closing) = match rest.strip_prefix('/') {
                Some(rest) => (rest, true),
                None => (rest, false),
            };
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
                .unwrap_or(rest.len());
            (rest.get(..end).unwrap_or_default().to_string(), closing)
        };
        let Some(close) = tag_close(cleaned, start) else {
            break;
        };
        let tag = lower.get(start..=close).unwrap_or_default();
        i = close + 1;
        if name.is_empty() {
            continue;
        }
        if BLOCK.contains(&name.as_str()) || BLOCK2.contains(&name.as_str()) {
            flush(&mut current, &mut segments);
        } else if !closing {
            current.push(' ');
        }
        if closing {
            if name == "td" || name == "th" {
                cell_depth = cell_depth.saturating_sub(1);
            }
            if let Some(position) = stack.iter().rposition(|(tag, _)| *tag == name) {
                stack.truncate(position);
            }
        } else {
            if name == "td" || name == "th" {
                cell_depth += 1;
            }
            const VOID: [&str; 10] = [
                "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
            ];
            if !VOID.contains(&name.as_str()) && stack.len() < 512 {
                stack.push((name, is_hidden_tag(tag)));
            }
        }
        // A heading segment is short; cap the accumulator so a
        // prose-heavy page cannot grow it unboundedly. Overlong
        // text is not a heading segment in any case.
        if current.len() > 512 {
            current.clear();
        }
    }
    flush(&mut current, &mut segments);
    segments
}

/// A tag carrying the `hidden` attribute, an inline
/// `display:none` / `visibility:hidden` style, or a hiding
/// utility class (lowercased tag text).
fn is_hidden_tag(tag_lower: &str) -> bool {
    let squashed: String = tag_lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    if squashed.contains("class=\"d-none\"")
        || squashed.contains("class='d-none'")
        || squashed.contains("class=\"hidden\"")
        || squashed.contains("class='hidden'")
        || squashed.contains("class=\"visually-hidden\"")
        || squashed.contains("class='visually-hidden'")
    {
        return true;
    }
    // `hidden` as an attribute name, not inside a quoted value.
    let bytes = tag_lower.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = 0;
    while index < bytes.len() {
        match quote {
            Some(open) if bytes.get(index) == Some(&open) => quote = None,
            Some(_) => {}
            None if matches!(bytes.get(index), Some(b'"' | b'\'')) => {
                quote = bytes.get(index).copied();
            }
            None if tag_lower
                .get(index..)
                .is_some_and(|t| t.starts_with("hidden"))
                && (index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/'))
                && bytes
                    .get(index + "hidden".len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>')) =>
            {
                return true;
            }
            None => {}
        }
        index += 1;
    }
    false
}

/// End of the anchored table: its own closing tag, counting nested
/// tables — a nested table's `</table>` (or a `</tablex>` lookalike)
/// must not truncate the real rows after it.
fn anchored_table_end(cleaned: &str, header_start: usize) -> usize {
    let lower = cleaned.to_ascii_lowercase();
    let mut depth = 1usize;
    let mut search = header_start;
    while let Some(offset) = lower.get(search..).and_then(|tail| tail.find('<')) {
        let at = search + offset;
        let tail = lower.get(at..).unwrap_or_default();
        let delimited = |len: usize| {
            tail.get(len..)
                .is_none_or(|rest| rest.starts_with([' ', '\t', '\n', '\r', '/', '>']))
        };
        if tail.starts_with("<table") && delimited(6) {
            depth += 1;
            search = at + 6;
        } else if tail.starts_with("</table") && delimited(7) {
            depth -= 1;
            if depth == 0 {
                return at;
            }
            search = at + 7;
        } else {
            search = at + 1;
        }
    }
    cleaned.len()
}

fn parse_course_row(cells: &[String], columns: &Columns) -> ErpResult<InternalMarksCourse> {
    let cell = |index: usize| cells.get(index).map_or("", String::as_str);
    // Shape A: the `Show` cell's link text is the code, verbatim.
    // Shape B: the code column likewise. No combined "code - name"
    // cell was seen on either shape, so none is split by guessing.
    let code = cell(columns.code).trim().to_string();
    // Course name verbatim as printed, `(Practical)` suffix included;
    // a blank name cell is `None`, never invented from the code.
    let name = columns
        .name
        .map(|index| cell(index).trim().to_string())
        .filter(|name| !name.is_empty());
    if code.is_empty() {
        return Err(ErpError::layout(
            PAGE,
            "internal-marks row is missing its course code",
        ));
    }
    if code.chars().any(char::is_whitespace) {
        return Err(ErpError::layout(
            PAGE,
            "course code identity contains whitespace",
        ));
    }
    if code.chars().any(char::is_control) {
        return Err(ErpError::layout(
            PAGE,
            "course code identity contains control characters",
        ));
    }
    if code.len() > 64 {
        return Err(ErpError::layout(
            PAGE,
            "course code identity exceeds parser size cap",
        ));
    }
    if name
        .as_deref()
        .is_some_and(|name| name.chars().any(char::is_control))
    {
        return Err(ErpError::layout(
            PAGE,
            "course name contains control characters",
        ));
    }
    Ok(InternalMarksCourse {
        course_code: code,
        course_name: name,
        obtained: parse_obtained(cell(columns.obtained))?,
        // Popup grain, not fetched here; max is absent on this page
        // and stays `None` there — never invented.
        components: Vec::new(),
    })
}

/// Obtained marks as printed: blank / dash / NA = not posted (`None`,
/// never 0); a posted 0 is `Some(0.0)`. Anything else must be the
/// plain non-negative decimal the ERP prints — `22/25`, `22%`, `1e2`,
/// `+22` and negatives are drift, not marks to store at face value.
fn parse_obtained(raw: &str) -> ErpResult<Option<f32>> {
    let text = raw.trim();
    let lowered = text.to_ascii_lowercase();
    if matches!(
        lowered.as_str(),
        "" | "-" | "—" | "–" | "na" | "n/a" | "not posted" | "not available"
    ) {
        return Ok(None);
    }
    // A leading '-' is drift (the bare dash placeholder returned
    // above); `-0` must not slip through `>= 0.0` as a posted mark.
    let digits = text;
    let (int_part, frac_part) = match digits.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (digits, None),
    };
    let plain = match frac_part {
        None => !int_part.is_empty() && int_part.bytes().all(|b| b.is_ascii_digit()),
        Some(frac) => {
            int_part.bytes().all(|b| b.is_ascii_digit())
                && frac.bytes().all(|b| b.is_ascii_digit())
                && !(int_part.is_empty() && frac.is_empty())
        }
    };
    let value = plain
        .then(|| text.parse::<f32>().ok())
        .flatten()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| if value == 0.0 { 0.0 } else { value });
    match value {
        Some(value) => Ok(Some(value)),
        None => Err(ErpError::layout(
            PAGE,
            "obtained marks cell is not a plain number",
        )),
    }
}

/// Header text normalised for anchor matching: lowercase alphanumerics
/// and single spaces (`Subject Code`, `Marks Obtained`, …).
fn normalise_header(cell: &str) -> String {
    let mut out = String::with_capacity(cell.len());
    for ch in cell.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}

/// Map a row's cells to columns by header text, or `None` when the row
/// is not an internal-marks header in either real shape.
///
/// Shape A anchors only on its exact printed header row —
/// `[Show | SESSION NAME | COURSE NAME | Internal Mark]`, word for
/// word and column for column (case/punctuation normalised): code
/// from the `Show` link column, session and course name from their
/// own columns, obtained from the singular `Internal Mark`. A plural
/// `Internal Marks`, an extra serial column, or any rewording is not
/// Shape A.
///
/// Shape B's headers were not recorded, so only a narrow vocabulary
/// anchors it, every header cell accounted for: exactly one code
/// column (`course code` / `subject code`), exactly one obtained
/// column (`obtained marks` / `marks obtained` / `internal marks`),
/// at most one name column (`course name` / `subject name`) and at
/// most one serial column (`sr no`), in any order. Anything else —
/// `paper …`, plain `marks`, `total marks`, a `max marks` column
/// (max is absent on both shapes and is never read as obtained), an
/// assessment-type column (the popup's grain), a bare `code`/`name`
/// — does not anchor. Duplicate anchors are ambiguous and do not
/// anchor either: the page then fails loudly instead of filing marks
/// under a guessed column.
fn classify_header(cells: &[String]) -> Option<Columns> {
    let headers: Vec<String> = cells.iter().map(|cell| normalise_header(cell)).collect();
    let shape_a: [&str; 4] = ["show", "session name", "course name", "internal mark"];
    if headers.iter().map(String::as_str).eq(shape_a) {
        return Some(Columns {
            code: 0,
            session: Some(1),
            name: Some(2),
            obtained: 3,
        });
    }
    let (mut code, mut name, mut obtained, mut serial) = (None, None, None, None);
    for (index, header) in headers.iter().enumerate() {
        let slot = match header.as_str() {
            "course code" | "subject code" => &mut code,
            "course name" | "subject name" => &mut name,
            "obtained marks" | "marks obtained" | "internal marks" => &mut obtained,
            "sr no" => &mut serial,
            _ => return None,
        };
        if slot.is_some() {
            return None; // duplicate anchor: ambiguous, never first-wins
        }
        *slot = Some(index);
    }
    Some(Columns {
        code: code?,
        name,
        obtained: obtained?,
        session: None,
    })
}

fn is_no_records(cell: &str) -> bool {
    let text = normalise_header(cell);
    text.contains("no record") || text.contains("no data") || text.contains("not found")
}

fn is_total_row(cells: &[String]) -> bool {
    cells
        .iter()
        .find(|cell| !cell.is_empty())
        .is_some_and(|cell| {
            let text = normalise_header(cell);
            text == "total" || text.starts_with("grand total") || text.starts_with("total ")
        })
}

/// Remove comments and script/style bodies: a fake table inside one
/// is text, never rows. Unterminated constructs swallow the rest of
/// the body, exactly as in HTML.
fn strip_comments_and_raw_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut index = 0;
    while index < html.len() {
        let rest = lower.get(index..).unwrap_or_default();
        let raw_name = ["script", "style", "textarea", "title"]
            .iter()
            .copied()
            .find(|name| {
                rest.starts_with(&format!("<{name}")) && tag_name_ends(rest, &format!("<{name}"))
            });
        if rest.starts_with("<!--") || raw_name.is_some() {
            let end = if rest.starts_with("<!--") {
                // Abrupt (`<!-->`) and bang (`--!>`) closes end a
                // comment too; searching only for `-->` swallowed
                // every real row after one.
                let tail = rest.get(4..).unwrap_or_default();
                if tail.starts_with('>') {
                    Some(index + 5)
                } else if tail.starts_with("->") {
                    Some(index + 6)
                } else {
                    let plain = tail.find("-->").map(|pos| pos + 3);
                    let bang = tail.find("--!>").map(|pos| pos + 4);
                    match (plain, bang) {
                        (Some(a), Some(b)) => Some(index + 4 + a.min(b)),
                        (Some(a), None) => Some(index + 4 + a),
                        (None, Some(b)) => Some(index + 4 + b),
                        (None, None) => None,
                    }
                }
            } else {
                // Delimited close only: `</scriptx>` is still script
                // text, and ending there would invent rows from it.
                let name = raw_name.unwrap_or_default();
                let needle = format!("</{name}");
                let mut search = index + 1;
                loop {
                    let Some(offset) = lower.get(search..).and_then(|t| t.find(&needle)) else {
                        break None;
                    };
                    let at = search + offset;
                    let after = at + needle.len();
                    if lower
                        .get(after..)
                        .is_none_or(|t| t.starts_with([' ', '\t', '\n', '\r', '/', '>']))
                    {
                        break Some(
                            lower
                                .get(after..)
                                .unwrap_or_default()
                                .find('>')
                                .map_or(html.len(), |gt| after + gt + 1),
                        );
                    }
                    search = after;
                }
            };
            match end {
                Some(end) => {
                    out.push(' ');
                    index = end;
                    continue;
                }
                None => break,
            }
        }
        let ch_len = html
            .get(index..)
            .unwrap_or_default()
            .chars()
            .next()
            .map_or(1, char::len_utf8);
        out.push_str(html.get(index..index + ch_len).unwrap_or_default());
        index += ch_len;
    }
    out
}

fn tag_name_ends(rest: &str, tag: &str) -> bool {
    rest.get(tag.len()..)
        .unwrap_or_default()
        .chars()
        .next()
        .is_none_or(|c| c.is_ascii_whitespace() || c == '/' || c == '>')
}

/// All `<tr>` segments with their cell texts, in document order.
fn extract_rows(html: &str) -> ErpResult<Vec<Row>> {
    let lower = html.to_ascii_lowercase();
    let mut rows = Vec::new();
    let mut from = 0;
    while let Some(start) = find_tag(&lower, "tr", from) {
        if rows.len() >= MAX_SCANNED_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_SCANNED_ROWS} table rows — refusing unbounded parse"),
            ));
        }
        let content_start = tag_close(&lower, start).map_or(html.len(), |end| end + 1);
        let next_row = find_tag(&lower, "tr", content_start).unwrap_or(html.len());
        let row_end = lower
            .get(content_start..)
            .unwrap_or_default()
            .find("</tr")
            .map_or(next_row, |offset| content_start + offset)
            .min(next_row);
        let segment = html.get(content_start..row_end).unwrap_or_default();
        let segment_lower = lower.get(content_start..row_end).unwrap_or_default();
        let cells = extract_cells(segment, segment_lower)?;
        rows.push(Row { start, cells });
        from = row_end.max(content_start);
        if from >= html.len() {
            break;
        }
    }
    Ok(rows)
}

/// Cells of one row segment: `<td>`/`<th>` texts in order. `colspan`
/// pads with empty cells so column indices stay aligned.
fn extract_cells(segment: &str, segment_lower: &str) -> ErpResult<Vec<String>> {
    let mut cells = Vec::new();
    let mut from = 0;
    loop {
        let td = find_tag(segment_lower, "td", from);
        let th = find_tag(segment_lower, "th", from);
        let (start, is_header) = match (td, th) {
            (Some(td), Some(th)) if th < td => (th, true),
            (Some(td), _) => (td, false),
            (None, Some(th)) => (th, true),
            (None, None) => break,
        };
        let Some(tag_end) = tag_close(segment_lower, start) else {
            return Err(ErpError::layout(PAGE, "table cell tag is unterminated"));
        };
        let colspan = colspan_of(segment_lower.get(start..=tag_end).unwrap_or_default());
        let content_start = tag_end + 1;
        let next_cell = [
            find_tag(segment_lower, "td", content_start),
            find_tag(segment_lower, "th", content_start),
        ]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(segment.len());
        let close = if is_header { "</th" } else { "</td" };
        let content_end = segment_lower
            .get(content_start..)
            .unwrap_or_default()
            .find(close)
            .map_or(next_cell, |offset| content_start + offset)
            .min(next_cell);
        if cells.len() + colspan > MAX_CELLS_PER_ROW {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_CELLS_PER_ROW} cells in one table row"),
            ));
        }
        cells.push(cell_text(
            segment.get(content_start..content_end).unwrap_or_default(),
        )?);
        for _ in 1..colspan {
            cells.push(String::new());
        }
        from = content_end.max(content_start);
        if from >= segment.len() {
            break;
        }
    }
    Ok(cells)
}

/// Visible text of a cell: inner tags dropped (`<br>` becomes a
/// space), entities decoded once, whitespace collapsed.
fn cell_text(raw: &str) -> ErpResult<String> {
    if raw.len() > MAX_CELL_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("table cell exceeds {MAX_CELL_BYTES} byte parser cap"),
        ));
    }
    let mut text = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(open) = rest.find('<') {
        text.push_str(rest.get(..open).unwrap_or_default());
        let tail = rest.get(open..).unwrap_or_default();
        // Quote-aware: `title="a>b"` must not leak attribute
        // text (a session href fragment) into the cell value.
        match tag_close(tail, 0) {
            Some(close) => {
                if tail
                    .get(..close)
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .starts_with("<br")
                {
                    text.push(' ');
                }
                rest = tail.get(close + 1..).unwrap_or_default();
            }
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);
    let decoded = decode_entities(&text);
    Ok(decoded.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// Decode the entities an ERP table prints, once, left to right
/// (`&amp;lt;` stays the literal text `&lt;`).
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(rest.get(..pos).unwrap_or_default());
        let tail = rest.get(pos..).unwrap_or_default();
        let Some(semi) = tail.find(';').filter(|semi| *semi <= 10) else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
            continue;
        };
        let entity = tail.get(1..semi).unwrap_or_default();
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" | "#x27" | "#X27" => Some('\''),
            "nbsp" => Some(' '),
            _ => entity
                .strip_prefix('#')
                .and_then(|digits| {
                    digits.strip_prefix(['x', 'X']).map_or_else(
                        || digits.parse::<u32>().ok(),
                        |hex| u32::from_str_radix(hex, 16).ok(),
                    )
                })
                .and_then(char::from_u32),
        };
        match decoded {
            Some(ch) => {
                out.push(ch);
                rest = tail.get(semi + 1..).unwrap_or_default();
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

/// Byte offset of the next `<name` opening tag at/after `from` in an
/// ASCII-lowercased body, where the name ends at a tag delimiter (so
/// `<track>` is not a row and `<tdx>` is not a cell).
fn find_tag(lower: &str, name: &str, from: usize) -> Option<usize> {
    let needle = format!("<{name}");
    let mut search = from;
    while let Some(offset) = lower.get(search..).unwrap_or_default().find(&needle) {
        let start = search + offset;
        if tag_name_ends(lower.get(start..).unwrap_or_default(), &needle) {
            return Some(start);
        }
        search = start + needle.len();
    }
    None
}

/// Offset of the `>` closing the tag at `start`, skipping `>` inside
/// quoted attribute values.
fn tag_close(lower: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in lower.get(start..).unwrap_or_default().bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Some(start + offset),
            None => {}
        }
    }
    None
}

/// `colspan` of a cell opening tag (lowercased), clamped to the row
/// cell cap; absent/malformed is 1.
fn colspan_of(tag_lower: &str) -> usize {
    // Attribute position only: `data-colspan=` / quoted
    // `title=" colspan=5"` must not shift the columns.
    let bytes = tag_lower.as_bytes();
    let mut quote: Option<u8> = None;
    let mut pos = None;
    for (index, &byte) in bytes.iter().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if tag_lower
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
    let rest = tag_lower
        .get(pos + "colspan".len()..)
        .unwrap_or_default()
        .trim_start();
    let Some(rest) = rest.strip_prefix('=') else {
        return 1;
    };
    let rest = rest.trim_start().trim_start_matches(['"', '\'']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse::<usize>()
        .unwrap_or(1)
        .clamp(1, MAX_CELLS_PER_ROW)
}
