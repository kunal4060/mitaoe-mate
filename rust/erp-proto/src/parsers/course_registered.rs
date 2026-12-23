//! Course Registered tab parser (Student Complete Detail > Course
//! Registered). Real structure verified 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md, session DECEMBER 2026):
//! exactly nine columns — Course Code | Course Name | Course Credit |
//! Semester | Section | Course Status | Course Type | Exam Type |
//! Registration Type — first cell a link, every row Semester III /
//! Registered / Regular in the verified sample, credits 1–3, plus a
//! Registration Slip button (availability flag only — the slip
//! document itself is never fetched or parsed here). There are NO
//! Audit/Honor/Backlog columns on the real page; those guessed
//! columns are not part of the anchor (the mock fixture format
//! below still carries them, for the fixture suite only).
//!
//! Extraction anchors on that exact nine-header sequence: a header
//! row with any other shape (missing, extra, reordered or renamed
//! columns) does not anchor, so a neighbouring grid (Exam
//! Registration shares Code/Name/Credit/Type/Exam Type) can never
//! be read as this tab, and drift fails loudly instead of storing
//! a partial course list. The code cell's link text is stored
//! verbatim (whitespace removed) as the join identity. Credits are
//! required and strict plain decimals; no total/footer value is
//! stored or invented. Page session/semester come from the page's
//! own selected dropdown / `Session :` label / heading
//! parenthetical (`Course Registered (DECEMBER 2026)`, the shape
//! the 23 Dec 2026 browser check printed — no `Session :` label
//! and no picker on the real page) when printed, else from the
//! rows when they unanimously agree — never invented. Printed
//! sources that disagree leave the label unknown, never
//! first-wins.
//! Bodies carrying the mock marker still parse through the mock
//! fixture format (fallback for the fixture suite); a body with
//! neither the marker nor the exact header is layout drift, never
//! a silent empty course list.
//!
//! Section, Course Status, Exam Type and Registration Type are
//! preserved verbatim per row (`None` when blank/`-`);
//! `is_audit`/`is_honor`/`is_backlog` have no real column and stay
//! `false` on the real path rather than being inferred from
//! unobserved values.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, has_mock_marker, mock_page_attr, mock_page_bool,
    mock_rows, short,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{CourseRegisteredData, CourseType, RegisteredCourse};

pub const PAGE: &str = "course_registered";

pub fn parse_course_registered(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<CourseRegisteredData> {
    if has_mock_marker(html) {
        parse_mock_course_registered(html, fetched_at_unix)
    } else {
        parse_real_course_registered(html, fetched_at_unix)
    }
}

/// Session/semester are term identity, not display text: they key the
/// term-scoped cache, and `TermKey::new` refuses control characters
/// and labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the row/page under an identity
/// no later fetch may use and pour raw controls into logs via
/// `Debug` — the same reasoning as `MockRow::require_identity` for
/// the course code. Absent stays `None` (never invented);
/// present-but-malformed is drift, exactly like a malformed credits
/// or flag value on this page. The value itself is never echoed in
/// the error.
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

/// Mock-fixture extraction (fallback; see module docs).
fn parse_mock_course_registered(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<CourseRegisteredData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "registered-course", &mut budget)? {
        courses.push(RegisteredCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.require(PAGE, "name")?.to_string(),
            credits: row.opt_f32(PAGE, "credits")?,
            is_audit: row.bool_field(PAGE, "audit")?,
            is_honor: row.bool_field(PAGE, "honor")?,
            is_backlog: row.bool_field(PAGE, "backlog")?,
            course_type: row.get("type").map(CourseType::parse),
            session: checked_term_label("data-session", row.opt_string("session"))?,
            semester: checked_term_label("data-semester", row.opt_string("semester"))?,
            section: row.opt_string("section"),
            course_status: row.opt_string("course-status"),
            exam_type: row.opt_string("exam-type"),
            registration_type: row.opt_string("registration-type"),
        });
    }
    Ok(CourseRegisteredData {
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        courses,
        registration_slip_available: mock_page_bool(PAGE, html, "registration-slip")?,
        fetched_at_unix,
    })
}

/// The exact real header sequence (22 Dec 2026), normalised:
/// Course Code | Course Name | Course Credit | Semester | Section |
/// Course Status | Course Type | Exam Type | Registration Type.
const REAL_HEADERS: [&str; 9] = [
    "coursecode",
    "coursename",
    "coursecredit",
    "semester",
    "section",
    "coursestatus",
    "coursetype",
    "examtype",
    "registrationtype",
];

// Column indices under the exact header above.
const COL_CODE: usize = 0;
const COL_NAME: usize = 1;
const COL_CREDIT: usize = 2;
const COL_SEMESTER: usize = 3;
const COL_SECTION: usize = 4;
const COL_STATUS: usize = 5;
const COL_COURSE_TYPE: usize = 6;
const COL_EXAM_TYPE: usize = 7;
const COL_REGISTRATION_TYPE: usize = 8;

/// Header text reduced to lowercase alphanumerics, so spacing /
/// punctuation / `&nbsp;` print drift still matches the exact
/// column name itself — and nothing looser does.
fn norm_header(cell: &str) -> String {
    cell.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// A row anchors the course table only when it is exactly the nine
/// real headers in order. The guessed Audit/Honor/Backlog columns
/// are not required (they do not exist on the real page), and a
/// partial or neighbouring grid never anchors.
fn is_real_header(cells: &[String]) -> bool {
    cells.len() == REAL_HEADERS.len()
        && cells
            .iter()
            .zip(REAL_HEADERS)
            .all(|(cell, want)| norm_header(cell) == want)
}

fn parse_real_course_registered(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<CourseRegisteredData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    // Rows count only under the exact header, inside its table: a
    // new table resets the anchor, so another tab's grid rows never
    // inherit these columns.
    let mut in_course_table = false;
    let mut anchored = false;
    let mut table_index = 0usize;
    let mut course_table: Option<usize> = None;
    let mut courses: Vec<RegisteredCourse> = Vec::new();
    for event in table_events(PAGE, html)? {
        match event {
            TableEvent::TableStart => {
                in_course_table = false;
                table_index += 1;
            }
            TableEvent::Row(cells, has_rowspan) => {
                if is_real_header(&cells) {
                    if has_rowspan {
                        return Err(ErpError::layout(
                            PAGE,
                            "course header row carries a rowspan cell",
                        ));
                    }
                    if course_table.is_some_and(|first| first != table_index) {
                        return Err(ErpError::layout(
                            PAGE,
                            "more than one course registered table on the page — refusing to merge course lists",
                        ));
                    }
                    course_table = Some(table_index);
                    in_course_table = true;
                    anchored = true;
                    continue;
                }
                if !in_course_table {
                    continue;
                }
                if has_rowspan {
                    return Err(ErpError::layout(PAGE, "course row carries a rowspan cell"));
                }
                if courses.len() >= MAX_ROWS {
                    return Err(ErpError::layout(
                        PAGE,
                        format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
                    ));
                }
                // Every printed row is kept as printed (no dedupe):
                // rows differing only in Section/Status/Exam or
                // Registration Type are distinct registrations.
                if let Some(course) = parse_course_row(&cells)? {
                    courses.push(course);
                }
            }
        }
    }
    if !anchored {
        return Err(ErpError::layout(
            PAGE,
            "no exact Course Code/Course Name/Course Credit/Semester/Section/\
             Course Status/Course Type/Exam Type/Registration Type header row \
             (unrecognised course registered layout)",
        ));
    }
    let visible = visible_html(html);
    // Session sources, in print order of authority: the page's own
    // dropdown/`Session :` label and the heading parenthetical.
    // Both printed and disagreeing (or two headings disagreeing)
    // is ambiguous — unknown, and the rows do not resurrect a
    // guess over a printed conflict. Neither printed falls back
    // to unanimous rows (the real grid prints no session column,
    // so that is `None` there — term discovery then composes the
    // session from another page's label).
    let session = checked_term_label(
        "session",
        match (page_term(&visible, "session"), heading_session(&visible)) {
            (Some(printed), Some(Some(heading))) if printed != heading => None,
            (Some(printed), None) | (Some(printed), Some(Some(_))) => Some(printed),
            (None, Some(Some(heading))) => Some(heading),
            (None, None) => unanimous(courses.iter().map(|c| &c.session)),
            // Conflicting heading prints: one of them necessarily
            // disagrees with any other source, so no source wins.
            (_, Some(None)) => None,
        },
    )?;
    let semester = checked_term_label(
        "semester",
        page_term(&visible, "semester").or_else(|| unanimous(courses.iter().map(|c| &c.semester))),
    )?;
    Ok(CourseRegisteredData {
        session,
        semester,
        courses,
        registration_slip_available: slip_available(&visible),
        fetched_at_unix,
    })
}

/// The one distinct printed value, when every row that prints the
/// term agrees; conflicting rows (a backlog row from an earlier
/// semester) leave the page term unknown, never first-wins.
fn unanimous<'a>(values: impl Iterator<Item = &'a Option<String>>) -> Option<String> {
    let mut found: Option<&str> = None;
    for value in values.flatten() {
        match found {
            None => found = Some(value),
            Some(existing) if existing == value => {}
            Some(_) => return None,
        }
    }
    found.map(str::to_string)
}

/// Page-level term as the page itself prints it: the selected option
/// of a session/semester dropdown, else a `Session : 2025-26` label.
/// Conflicting prints are ambiguous and read as absent.
fn page_term(visible: &str, key: &str) -> Option<String> {
    // A conflicting dropdown print is ambiguous, not absent: it
    // must not fall through to the label, which would mask the
    // conflict with whichever value the label happens to print.
    match selected_option(visible, key) {
        Some(value) => value,
        None => labelled_term(visible, key),
    }
}

/// Outer `None` = no matching dropdown printed a value; inner
/// `None` = matching dropdowns conflict (ambiguous, see
/// [`page_term`]).
fn selected_option(visible: &str, key: &str) -> Option<Option<String>> {
    let lower = visible.to_ascii_lowercase();
    let mut found: Option<String> = None;
    let mut i = 0;
    while let Some(rel) = lower.get(i..).unwrap_or_default().find("<select") {
        let start = i + rel;
        let Some(open_end) = tag_end(visible, start) else {
            break;
        };
        let select_end = lower
            .get(open_end..)
            .unwrap_or_default()
            .find("</select")
            .map_or(visible.len(), |end| open_end + end);
        if lower.get(start..open_end).unwrap_or_default().contains(key) {
            let mut j = open_end + 1;
            while let Some(rel) = lower.get(j..select_end).unwrap_or_default().find("<option") {
                let opt_start = j + rel;
                let Some(opt_end) = tag_end(visible, opt_start) else {
                    break;
                };
                if has_attr_name(
                    lower.get(opt_start..opt_end).unwrap_or_default(),
                    "selected",
                ) {
                    let text_end = lower
                        .get(opt_end + 1..select_end)
                        .unwrap_or_default()
                        .find('<')
                        .map_or(select_end, |end| opt_end + 1 + end);
                    let text = cell_text(visible.get(opt_end + 1..text_end).unwrap_or_default());
                    let value = if text.is_empty() {
                        attr_value(visible.get(opt_start..opt_end).unwrap_or_default(), "value")
                            .unwrap_or_default()
                    } else {
                        text
                    };
                    let value = value.trim().to_string();
                    if !value.is_empty() && !is_dash(&value) {
                        match &found {
                            None => found = Some(value),
                            Some(existing) if *existing == value => {}
                            Some(_) => return Some(None),
                        }
                    }
                }
                j = opt_end + 1;
            }
        }
        i = select_end;
    }
    found.map(Some)
}

/// `Session : 2025-26` / `Semester = Sem 5` printed as page text.
/// The colon/equals is required, so the table's own Session/Semester
/// headers never supply a value; the capture stops at the next tag
/// or term label and is at most three words, so surrounding chrome
/// cannot pour into the term identity.
fn labelled_term(visible: &str, key: &str) -> Option<String> {
    // Text only: a `Session :` spelled inside an attribute value
    // (a title, a session-encrypted href) is not a printed label,
    // and its tail must never become the term identity.
    let visible = &text_only(visible);
    let lower = visible.to_ascii_lowercase();
    let mut found: Option<String> = None;
    let mut i = 0;
    while let Some(rel) = lower.get(i..).unwrap_or_default().find(key) {
        let start = i + rel;
        let after = start + key.len();
        // Word boundary before the label: `obsession:` contains
        // `session` but is not the term label.
        if start > 0
            && lower
                .get(..start)
                .and_then(|head| head.chars().next_back())
                .is_some_and(|c| c.is_alphanumeric())
        {
            i = after;
            continue;
        }
        let rest = visible.get(after..).unwrap_or_default();
        // `|` is the tag boundary `text_only` leaves behind; an
        // inline tag between label and colon (`Session</span> :`)
        // is print furniture, exactly as the space it replaced was.
        let trimmed = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '|');
        if let Some(value) = trimmed.strip_prefix([':', '=']) {
            // The capture is the label's own text segment: it stops
            // at the next tag boundary, so the following element's
            // text (the course table's `Course Code` header after
            // `<div>Session : DECEMBER 2026</div>`) can never pour
            // into the term identity. Only blank segments are
            // crossed, and only a few, for a value printed in a
            // child element (`Session : <span>DECEMBER 2026</span>`);
            // the first non-blank segment is the whole capture,
            // digit or not.
            let mut text = String::new();
            for segment in value.split('|').take(4) {
                text = cell_text(segment);
                if !text.is_empty() {
                    break;
                }
            }
            // `Session : 2025-26 Semester : Sem 5` in one text node:
            // the next label ends this value.
            let text_lower = text.to_ascii_lowercase();
            for label in [" session", " semester"] {
                if let Some(pos) = text_lower.find(label) {
                    text.truncate(pos);
                }
            }
            // Sentence/parenthetical punctuation closing the
            // print (`(Session : DECEMBER 2026)`) is furniture,
            // not part of the label identity.
            let text = text
                .split_whitespace()
                .take(3)
                .collect::<Vec<_>>()
                .join(" ")
                .trim_end_matches([')', ']', '.', ','])
                .to_string();
            if text.chars().any(|c| c.is_ascii_digit()) {
                match &found {
                    None => found = Some(text),
                    Some(existing) if *existing == text => {}
                    Some(_) => return None,
                }
            }
        }
        i = after;
    }
    found
}

/// Session from the heading parenthetical the real tab prints:
/// `Course Registered (DECEMBER 2026)` (23 Dec 2026 browser
/// check; `Course Registered (Session DECEMBER 2026)` and
/// `(Session : DECEMBER 2026)` spellings read the same). The
/// parenthetical must immediately follow the heading phrase —
/// the tab list's bare `Course Registered` link carries none and
/// supplies nothing — and must carry a digit, so a parenthetical
/// qualifier (`(Regular)`) is never read as a session. Outer
/// `None` = no heading parenthetical printed; inner `None` =
/// heading prints conflict (ambiguous, see the caller).
fn heading_session(visible: &str) -> Option<Option<String>> {
    // Printed text only, whitespace collapsed: a heading split by
    // inline tags (`Course <span>Registered</span> (…)` ) or
    // `&nbsp;` still reads as the one phrase, and attribute text
    // (a session-encrypted href) can never supply the label.
    let text = text_only(visible)
        .replace('|', " ")
        .replace("&nbsp;", " ")
        .replace("&#160;", " ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = text.to_ascii_lowercase();
    const PHRASE: &str = "course registered";
    let mut found: Option<String> = None;
    let mut i = 0;
    while let Some(rel) = lower.get(i..).unwrap_or_default().find(PHRASE) {
        let start = i + rel;
        let after = start + PHRASE.len();
        i = after;
        // Word boundaries: `Course Registeredness (…)` is not the
        // heading, and neither is a longer word containing it.
        let before_ok = start == 0
            || lower
                .get(..start)
                .and_then(|head| head.chars().next_back())
                .is_some_and(|c| !c.is_alphanumeric());
        let after_ok = lower
            .get(after..)
            .and_then(|tail| tail.chars().next())
            .is_none_or(|c| !c.is_alphanumeric());
        if !before_ok || !after_ok {
            continue;
        }
        let rest = text.get(after..).unwrap_or_default().trim_start();
        let Some(inner) = rest.strip_prefix('(') else {
            continue;
        };
        // A session label is a handful of characters; a long
        // parenthetical is prose, not term identity.
        let Some(close) = inner.find(')').filter(|close| *close <= 64) else {
            continue;
        };
        let inner = cell_text(inner.get(..close).unwrap_or_default());
        // Optional `Session` word and separator inside the parens.
        let label = match inner
            .get(.."session".len())
            .filter(|head| head.eq_ignore_ascii_case("session"))
            .and_then(|_| inner.get("session".len()..))
            .filter(|tail| tail.chars().next().is_none_or(|c| !c.is_alphanumeric()))
        {
            Some(tail) => tail
                .trim_start()
                .trim_start_matches([':', '=', '-'])
                .trim()
                .to_string(),
            None => inner,
        };
        if label.is_empty()
            || is_dash(&label)
            || label.split_whitespace().count() > 3
            || !label.chars().any(|c| c.is_ascii_digit())
        {
            continue;
        }
        match &found {
            None => found = Some(label),
            Some(existing) if *existing == label => {}
            Some(_) => return Some(None),
        }
    }
    found.map(Some)
}

/// The Registration Slip affordance as printed link/button text.
/// Availability only; nothing is fetched through it.
fn slip_available(visible: &str) -> bool {
    // Text only: `registration-slip` inside an href/attribute is
    // not the printed button.
    let visible = &text_only(visible);
    // Punctuation between the words (`Registration Slip: Not
    // Available`, `registration-slip`) is print furniture: match
    // on the word sequence, not the exact spacing.
    let lower: String = visible
        .to_ascii_lowercase()
        .replace("&nbsp;", " ")
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let lower = lower.split_whitespace().collect::<Vec<_>>().join(" ");
    // A printed refusal names the slip too (`Registration Slip
    // Not Available`, `No registration slip`): counting the mere
    // mention would claim an affordance the ERP withholds.
    let refused = [
        "registration slip not available",
        "registration slip is not available",
        "registration slip unavailable",
        "no registration slip",
        "registration slip not generated",
        "registration slip not issued",
        "registration slip not yet available",
        "registration slip will be available",
        "registration slip coming soon",
    ]
    .iter()
    .any(|phrase| lower.contains(phrase));
    !refused && lower.contains("registration slip")
}

/// Printed text only: tags (and therefore every attribute value,
/// session hrefs included) replaced by a `|` boundary, quote-aware
/// so a `>` inside an attribute cannot leak its tail as text. The
/// boundary (not a space) is what lets `labelled_term` stop its
/// capture at the next tag as documented; `slip_available`
/// normalises it back to a space with all other punctuation.
fn text_only(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        match html.get(i..).and_then(|tail| tail.find('<')) {
            Some(rel) => {
                out.push_str(html.get(i..i + rel).unwrap_or_default());
                out.push('|');
                i = tag_end(html, i + rel).map_or(html.len(), |end| end + 1);
            }
            None => {
                out.push_str(html.get(i..).unwrap_or_default());
                break;
            }
        }
    }
    out
}

/// Page HTML with comments and script/style bodies removed, so a
/// term label or slip mention inside code is never read as printed
/// page content.
fn visible_html(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut stack: Vec<(String, bool)> = Vec::new();
    let mut i = 0;
    while i < html.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            if !stack.iter().any(|(_, hidden)| *hidden) {
                out.push_str(html.get(i..).unwrap_or_default());
            }
            break;
        };
        let start = i + rel;
        if !stack.iter().any(|(_, hidden)| *hidden) {
            out.push_str(html.get(i..start).unwrap_or_default());
        }
        if lower.get(start..).unwrap_or_default().starts_with("<!--") {
            i = lower
                .get(start + 4..)
                .unwrap_or_default()
                .find("-->")
                .map_or(html.len(), |end| start + 4 + end + 3);
            continue;
        }
        let (name, closing) = tag_name(&lower, start);
        if !closing
            && matches!(
                name,
                "script"
                    | "style"
                    | "template"
                    | "noscript"
                    | "textarea"
                    | "title"
                    | "xmp"
                    | "iframe"
                    | "noembed"
                    | "noframes"
            )
        {
            let close = format!("</{name}");
            i = lower
                .get(start..)
                .unwrap_or_default()
                .find(&close)
                .map_or(html.len(), |end| start + end);
            continue;
        }
        let end = tag_end(html, start).map_or(html.len(), |end| end + 1);
        const VOID: [&str; 14] = [
            "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
            "source", "track", "wbr",
        ];
        if closing {
            if let Some(position) = stack.iter().rposition(|(tag, _)| tag == name) {
                stack.truncate(position);
            }
            if !stack.iter().any(|(_, hidden)| *hidden) {
                out.push_str(html.get(start..end).unwrap_or_default());
            }
        } else {
            let self_hidden = is_hidden_tag(lower.get(start..end).unwrap_or_default());
            let ancestor_hidden = stack.iter().any(|(_, hidden)| *hidden);
            if !VOID.contains(&name) && stack.len() < 512 {
                stack.push((name.to_string(), self_hidden));
            }
            if !ancestor_hidden && !self_hidden {
                out.push_str(html.get(start..end).unwrap_or_default());
            }
        }
        i = end;
    }
    out
}

/// True when `key` appears as an attribute name in a lowercased
/// tag, not inside another name or a quoted value's spelling
/// (`class="unselected"` does not select an option, and
/// `data-value` is not `value`).
fn has_attr_name(tag_lower: &str, key: &str) -> bool {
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
            None => {
                let at_name = tag_lower
                    .get(index..index + key.len())
                    .is_some_and(|word| word == key);
                let before_ok = index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
                let after_ok = bytes
                    .get(index + key.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/'));
                if at_name && before_ok && after_ok {
                    return true;
                }
            }
        }
        index += 1;
    }
    false
}

fn attr_value(tag: &str, key: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    // Attribute-name boundary, as in `has_attr_name`: the first
    // substring hit may be `data-value`, whose value is not this
    // attribute's.
    let bytes = lower.as_bytes();
    let mut from = 0;
    let pos = loop {
        let rel = lower.get(from..)?.find(key)?;
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after = lower.get(pos + key.len()..).unwrap_or_default();
        if before_ok && after.trim_start().starts_with('=') {
            break pos + key.len();
        }
        from = pos + key.len();
    };
    let rest = tag
        .get(pos..)
        .unwrap_or_default()
        .trim_start()
        .strip_prefix('=')?
        .trim_start();
    // A quoted value keeps its spaces (`value="DECEMBER 2026"`);
    // only an unquoted value ends at whitespace.
    let (value, _) = match rest.chars().next() {
        Some(quote @ ('"' | '\'')) => {
            let inner = rest.get(quote.len_utf8()..).unwrap_or_default();
            let end = inner.find(quote).unwrap_or(inner.len());
            (inner.get(..end).unwrap_or_default(), end)
        }
        _ => {
            let end = rest.find([' ', '>']).unwrap_or(rest.len());
            (rest.get(..end).unwrap_or_default(), end)
        }
    };
    Some(cell_text(value))
}

fn is_dash(text: &str) -> bool {
    matches!(text.trim(), "-" | "–" | "—")
}

/// One data row under the exact header; `None` for filler rows
/// (blank, `No records found`, a Total footer) that ride inside
/// the table. Any other row must carry all nine cells: code, name,
/// credit and semester are required, and a short or half-printed
/// row is drift, never a half-stored course.
fn parse_course_row(cells: &[String]) -> ErpResult<Option<RegisteredCourse>> {
    let distinct: Vec<&String> = cells.iter().filter(|c| !c.is_empty()).collect();
    if distinct.len() <= 1
        || distinct
            .first()
            .is_some_and(|first| distinct.iter().all(|c| c == first))
    {
        return Ok(None);
    }
    if distinct.iter().take(2).any(|cell| {
        matches!(
            norm_header(cell).as_str(),
            "total" | "grandtotal" | "totalcredits" | "totalcredit"
        )
    }) {
        // A footer total is never stored or invented as data.
        return Ok(None);
    }
    if cells.len() != REAL_HEADERS.len() {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "course row has {} cells, expected {}",
                cells.len(),
                REAL_HEADERS.len()
            ),
        ));
    }
    let cell = |idx: usize| -> Option<&str> {
        cells
            .get(idx)
            .map(|c| c.trim())
            .filter(|c| !c.is_empty() && !is_dash(c))
    };
    let required = |idx: usize, field: &str| -> ErpResult<&str> {
        cell(idx).ok_or_else(|| {
            ErpError::layout(PAGE, format!("course row missing its {field} column value"))
        })
    };
    // First cell is a link; its text is the code, the join identity
    // (timetable/marks print the same code): padding inside the
    // cell is print layout, not part of the code.
    let course_code: String = required(COL_CODE, "course code")?
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if course_code.chars().any(char::is_control) {
        return Err(ErpError::layout(
            PAGE,
            "course code identity contains control characters",
        ));
    }
    let course_name = required(COL_NAME, "course name")?.to_string();
    // Credits are strict and required on the real grid (1–3 in the
    // verified sample; no cap is invented for other semesters).
    let credit_raw = required(COL_CREDIT, "course credit")?;
    let credits = parse_credits(credit_raw).ok_or_else(|| {
        ErpError::layout(
            PAGE,
            format!(
                "course credit column is not a number: {:?}",
                short(credit_raw)
            ),
        )
    })?;
    let semester = checked_term_label(
        "semester column",
        Some(required(COL_SEMESTER, "semester")?.to_string()),
    )?;
    // Section / Course Status / Exam Type / Registration Type are
    // preserved verbatim (blank/`-` reads as not printed), checked
    // for control characters like every other stored label.
    let verbatim = |idx: usize, field: &str| -> ErpResult<Option<String>> {
        match cell(idx) {
            None => Ok(None),
            Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
                PAGE,
                format!("{field} column contains control characters"),
            )),
            Some(value) => Ok(Some(value.to_string())),
        }
    };
    let section = verbatim(COL_SECTION, "section")?;
    let course_status = verbatim(COL_STATUS, "course status")?;
    let exam_type = verbatim(COL_EXAM_TYPE, "exam type")?;
    let registration_type = verbatim(COL_REGISTRATION_TYPE, "registration type")?;
    Ok(Some(RegisteredCourse {
        course_code,
        course_name,
        credits: Some(credits),
        // No Audit/Honor/Backlog column exists on the real page;
        // never inferred from unobserved values.
        is_audit: false,
        is_honor: false,
        is_backlog: false,
        course_type: cell(COL_COURSE_TYPE).map(parse_course_type),
        // No session column on the real grid; the page term (when
        // the page prints one) is carried at page level only.
        session: None,
        semester,
        section,
        course_status,
        exam_type,
        registration_type,
    }))
}

/// Credits as printed: plain non-negative decimal (`3`, `1.5`, `.5`),
/// the same strict shape the mock path enforces — sign, exponent,
/// NaN/inf or words are a drifted column, not a credit value. `-0`
/// normalises to `+0.0`.
fn parse_credits(raw: &str) -> Option<f32> {
    let text = raw.trim();
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (int_part, frac_part) = match unsigned.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (unsigned, None),
    };
    let digits_only = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    let plain = match frac_part {
        None => !int_part.is_empty() && digits_only(int_part),
        Some(frac) => {
            digits_only(int_part) && digits_only(frac) && !(int_part.is_empty() && frac.is_empty())
        }
    };
    if !plain {
        return None;
    }
    text.parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| if value == 0.0 { 0.0 } else { value })
}

/// Type as printed: full labels, plus the single-letter `T`/`L`
/// shape that matches the subject-code suffix.
fn parse_course_type(raw: &str) -> CourseType {
    match raw.trim().to_ascii_lowercase().as_str() {
        "t" | "th" => CourseType::Theory,
        "l" | "pr" => CourseType::Lab,
        _ => CourseType::parse(raw),
    }
}

enum TableEvent {
    TableStart,
    /// Cell texts plus whether any cell carries a rowspan (the
    /// caller judges: a spanned cell in an anchored grid shifts
    /// every following row's columns).
    Row(Vec<String>, bool),
}

/// `<table>` starts and `<tr>` cell-text rows in document order.
/// Plain scanning (no HTML dependency in this crate): tag names match
/// ASCII-case-insensitively, `>` inside quoted attributes does not
/// end a tag, comments/scripts are skipped, cell text has inner tags
/// stripped and entities decoded. A new table resets the caller's
/// column mode, so an unrelated table's rows never inherit the
/// course columns. Nested tables inside a cell are not unfolded —
/// the outer row ends at the first `</tr>`, which header anchoring
/// then judges.
fn table_events(page: &str, html: &str) -> ErpResult<Vec<TableEvent>> {
    let lower = html.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut events = Vec::new();
    let mut row_events = 0usize;
    // Open elements with their hidden flag: hidden content is not
    // printed content, so a hidden ledger/grid (a template copy, a
    // collapsed duplicate) must never anchor or supply rows.
    let mut stack: Vec<(String, bool)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            break;
        };
        let start = i + rel;
        if lower.get(start..).unwrap_or_default().starts_with("<!--") {
            i = lower
                .get(start + 4..)
                .unwrap_or_default()
                .find("-->")
                .map_or(bytes.len(), |end| start + 4 + end + 3);
            continue;
        }
        let (name, closing) = tag_name(&lower, start);
        if name.is_empty() {
            i = start + 1;
            continue;
        }
        let hidden_now = stack.iter().any(|(_, hidden)| *hidden);
        match (name, closing) {
            (
                "script" | "style" | "template" | "noscript" | "textarea" | "title" | "select"
                | "xmp" | "iframe" | "noembed" | "noframes",
                false,
            ) => {
                let close = format!("</{name}");
                i = lower
                    .get(start..)
                    .unwrap_or_default()
                    .find(&close)
                    .map_or(bytes.len(), |end| start + end);
            }
            (_, true) => {
                if let Some(position) = stack.iter().rposition(|(tag, _)| tag == name) {
                    stack.truncate(position);
                }
                i = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
            }
            ("table", false) => {
                let end = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
                let self_hidden = is_hidden_tag(lower.get(start..end).unwrap_or_default());
                if !hidden_now && !self_hidden {
                    events.push(TableEvent::TableStart);
                }
                if stack.len() >= 512 {
                    return Err(ErpError::layout(page, "element nesting exceeds parser cap"));
                }
                stack.push((name.to_string(), self_hidden));
                i = end;
            }
            ("tr", false) => {
                let Some(open_end) = tag_end(html, start) else {
                    break;
                };
                let self_hidden = is_hidden_tag(lower.get(start..open_end).unwrap_or_default());
                let body_start = open_end + 1;
                let body_end = lower
                    .get(body_start..)
                    .unwrap_or_default()
                    .find("</tr")
                    .map(|end| body_start + end)
                    .unwrap_or_else(|| {
                        lower
                            .get(body_start..)
                            .unwrap_or_default()
                            .find("<tr")
                            .map_or(bytes.len(), |next| body_start + next)
                    });
                if !hidden_now && !self_hidden {
                    row_events += 1;
                    if row_events > MAX_ROWS {
                        return Err(ErpError::layout(
                            page,
                            format!(
                                "more than {MAX_ROWS} table rows on one page — refusing unbounded parse"
                            ),
                        ));
                    }
                    let (cells, has_rowspan) = row_cells(
                        html.get(body_start..body_end).unwrap_or_default(),
                        lower.get(body_start..body_end).unwrap_or_default(),
                    );
                    events.push(TableEvent::Row(cells, has_rowspan));
                }
                i = body_end;
            }
            _ => {
                // Jump the whole tag (quote-aware): a `<tr>` spelled
                // inside an attribute value is not a row.
                let end = tag_end(html, start).map_or(bytes.len(), |end| end + 1);
                const VOID: [&str; 14] = [
                    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
                    "param", "source", "track", "wbr",
                ];
                if !VOID.contains(&name) {
                    if stack.len() >= 512 {
                        return Err(ErpError::layout(page, "element nesting exceeds parser cap"));
                    }
                    let self_hidden = is_hidden_tag(lower.get(start..end).unwrap_or_default());
                    stack.push((name.to_string(), self_hidden));
                }
                i = end;
            }
        }
    }
    Ok(events)
}

/// A tag carrying the `hidden` attribute or an inline
/// `display:none` / `visibility:hidden` style (lowercased tag text).
fn is_hidden_tag(tag_lower: &str) -> bool {
    let squashed: String = tag_lower.chars().filter(|c| !c.is_whitespace()).collect();
    if squashed.contains("display:none") || squashed.contains("visibility:hidden") {
        return true;
    }
    let bytes = tag_lower.as_bytes();
    let mut from = 0;
    while let Some(rel) = tag_lower.get(from..).and_then(|tail| tail.find("hidden")) {
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after_ok = bytes
            .get(pos + "hidden".len())
            .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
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
        if before_ok && after_ok && !in_quotes {
            return true;
        }
        from = pos + "hidden".len();
    }
    false
}

/// Tag name at `<` (lowercased input) and whether it closes.
fn tag_name(lower: &str, start: usize) -> (&str, bool) {
    let rest = lower.get(start + 1..).unwrap_or_default();
    let (rest, closing) = match rest.strip_prefix('/') {
        Some(rest) => (rest, true),
        None => (rest, false),
    };
    let end = rest
        .find(|c: char| !c.is_ascii_alphanumeric())
        .unwrap_or(rest.len());
    (rest.get(..end).unwrap_or_default(), closing)
}

/// Index of the `>` closing the tag at `start`, skipping quoted `>`.
fn tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html.get(start..).unwrap_or_default().bytes().enumerate() {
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

/// Cell texts of one row body; `colspan` repeats the cell so column
/// indices stay aligned with the header. Capped: a row wider than
/// any real course grid is drift the caller rejects via its length.
fn row_cells(body: &str, lower: &str) -> (Vec<String>, bool) {
    const MAX_CELLS: usize = 64;
    let mut cells = Vec::new();
    let mut has_rowspan = false;
    let mut i = 0;
    while i < lower.len() && cells.len() < MAX_CELLS {
        let Some(rel) = lower.get(i..).unwrap_or_default().find('<') else {
            break;
        };
        let start = i + rel;
        let (name, closing) = tag_name(lower, start);
        if closing || (name != "td" && name != "th") {
            i = start + 1;
            continue;
        }
        let Some(open_end) = tag_end(body, start) else {
            break;
        };
        let span = colspan(lower.get(start..open_end).unwrap_or_default());
        if span_attr(lower.get(start..open_end).unwrap_or_default(), "rowspan")
            .is_some_and(|rowspan| rowspan != 1)
        {
            has_rowspan = true;
        }
        let cell_start = open_end + 1;
        // Cell ends at its close tag or the next cell/row tag.
        let mut cell_end = lower.len();
        let mut j = cell_start;
        while j < lower.len() {
            let Some(rel) = lower.get(j..).unwrap_or_default().find('<') else {
                break;
            };
            let tag_at = j + rel;
            let (inner, inner_closing) = tag_name(lower, tag_at);
            if (inner_closing && (inner == "td" || inner == "th" || inner == "tr"))
                || (!inner_closing && (inner == "td" || inner == "th" || inner == "tr"))
            {
                cell_end = tag_at;
                break;
            }
            j = tag_at + 1;
        }
        let text = cell_text(body.get(cell_start..cell_end).unwrap_or_default());
        // A spanned cell occupies its first column only; the rest
        // are empty placeholders. Repeating the text would let one
        // merged cell satisfy several required columns at once.
        cells.push(text);
        for _ in 1..span.min(MAX_CELLS - cells.len() + 1) {
            if cells.len() >= MAX_CELLS {
                break;
            }
            cells.push(String::new());
        }
        i = cell_end;
    }
    (cells, has_rowspan)
}

fn colspan(tag_lower: &str) -> usize {
    span_attr(tag_lower, "colspan").unwrap_or(1)
}

/// One span attribute's value: `None` absent, `usize::MAX` for a
/// present-but-malformed print (never silently one column/row).
fn span_attr(tag_lower: &str, attr_name: &str) -> Option<usize> {
    // Attribute-name boundary: `colspan` inside another attribute
    // name (`data-colspan`) or a quoted value (`title="colspan=9"`)
    // must not repeat this cell across columns — in a money/course
    // grid that silently overwrites neighbouring columns.
    let bytes = tag_lower.as_bytes();
    let mut from = 0;
    let rest = loop {
        let rel = tag_lower
            .get(from..)
            .and_then(|tail| tail.find(attr_name))?;
        let pos = from + rel;
        let before_ok = pos == 0
            || bytes
                .get(pos - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after = tag_lower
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
    let Some(rest) = rest.strip_prefix('=') else {
        return Some(usize::MAX);
    };
    let rest = rest.trim_start().trim_start_matches(['"', '\'']);
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits
        .parse::<usize>()
        .ok()
        .filter(|span| *span > 0)
        .map_or(Some(usize::MAX), |span| Some(span.min(64)))
}

/// Visible text of a cell: tags stripped, entities decoded,
/// whitespace (including `&nbsp;`) collapsed to single spaces.
fn cell_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    while i < html.len() {
        match html.get(i..).unwrap_or_default().chars().next() {
            Some('<') => {
                let (name, closing) = tag_name(&lower, i);
                let end = tag_end(html, i).map_or(html.len(), |end| end + 1);
                let raw = matches!(
                    name,
                    "script"
                        | "style"
                        | "textarea"
                        | "select"
                        | "template"
                        | "noscript"
                        | "title"
                        | "xmp"
                        | "iframe"
                        | "noembed"
                        | "noframes"
                );
                let hidden = !closing
                    && !name.is_empty()
                    && is_hidden_tag(lower.get(i..end).unwrap_or_default());
                if !closing && (raw || hidden) {
                    // Raw-text and hidden content inside a cell is
                    // not printed cell text: a scripted/hidden
                    // figure must not join the visible amount/name.
                    let close = format!("</{name}");
                    i = lower.get(end..).and_then(|tail| tail.find(&close)).map_or(
                        html.len(),
                        |pos| {
                            let close_at = end + pos;
                            tag_end(html, close_at).map_or(html.len(), |e| e + 1)
                        },
                    );
                } else {
                    i = end;
                }
                out.push(' ');
            }
            Some('&') => {
                let (decoded, consumed) = decode_entity(html.get(i..).unwrap_or_default());
                out.push(decoded);
                i += consumed;
            }
            Some(c) => {
                out.push(c);
                i += c.len_utf8();
            }
            None => break,
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One entity at the head of `text`; unknown entities stay literal.
fn decode_entity(text: &str) -> (char, usize) {
    const NAMED: [(&str, char); 7] = [
        ("&nbsp;", '\u{a0}'),
        ("&amp;", '&'),
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&#39;", '\''),
    ];
    for (entity, decoded) in NAMED {
        if text.starts_with(entity) {
            return (decoded, entity.len());
        }
    }
    if let Some(rest) = text.strip_prefix("&#")
        && let Some(semi) = rest.find(';').filter(|end| *end <= 8)
    {
        let code = rest.get(..semi).unwrap_or_default();
        let value = match code.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => code.parse::<u32>().ok(),
        };
        if let Some(c) = value.and_then(char::from_u32) {
            return (c, 2 + semi + 1);
        }
    }
    ('&', 1)
}
