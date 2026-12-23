//! Result Details tab parser, matched to the real structure seen
//! 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`).
//!
//! Real shape: the tab first prints Semester/Year radios `[I | II]`
//! (browser-proven 23 Dec 2026: I and II only, no radio for the
//! in-progress semester) and the table appears only after a radio
//! is selected. The radio postback mechanics are uncaptured, so
//! the generic tab GET (see `pagespec::RESULTS`) can land on the
//! pre-selection page: that shape — Result Details plus roman
//! radios, none checked, no table — is recognised and refused as
//! [`ErpError::ReconPending`], the honest unavailable state. It is
//! never a recognised empty (results may well be published behind
//! the radios) and never layout drift. Capture still needed: the
//! radio group's field name/values, postback event target/argument
//! and viewstate handling, and whether one selection returns one
//! row or every row. When the served page *does* print a checked
//! roman radio beside the table, that printed selection labels
//! the payload's `semester` (exactly one checked radio, roman
//! label only — an absent/ambiguous selection stays `None`, never
//! invented from row position). The table
//! has the exact headers `[Show | Session | Section | Registered
//! Courses | Failed Courses | Registered Credits | Earned Credits
//! | SGPA | CGPA | Result Date]`, one row per semester, and the
//! first `Show` cell is empty (an expand cell, never stored).
//!
//! Extraction anchors on that exact header sequence (normalised
//! for case/spacing/punctuation only). The earlier provisional
//! guesses — a course-code + grade/grade-points or credits +
//! total-marks table, SGPA/CGPA from label/value rows, summary
//! headers, footers or inline `SGPA : x` text — are pruned: a body
//! in any of those shapes, a neighbouring tab's table, a login
//! bounce, or a header with a missing/extra/reordered/renamed
//! column is loud layout drift, never a silent empty and never a
//! guessed mapping. Layout/navigation tables, comments and
//! script/style bodies are ignored.
//!
//! Every figure is the ERP's printed value, verbatim: SGPA/CGPA
//! are never recomputed from credits, course counts or each
//! other, and no scale is assumed or capped; registered and
//! earned credits stay separate; the failed-course count is its
//! own field; session, section and result date are verbatim text.
//! An absent/blank/dash optional is `None`, never `0`, while a
//! printed `0` stays `Some(0)`/`Some(0.0)`; a present-but-non-plain
//! number is a loud layout error, never coerced. One drifted row
//! fails the whole page rather than publishing a partial result.
//! The top-level `session`/`sgpa`/`cgpa` mirror the last summary
//! row for existing consumers; `semester` is the checked radio's
//! printed roman label when exactly one is checked (the table
//! itself prints no semester column), else `None`; `courses`
//! stays empty (the tab prints no per-course rows).
//!
//! Recognised empties: the anchored header with no data rows (or a
//! merged no-records row), and a Result Details page printing only
//! a no-records marker — but only once a selection is made (or no
//! radios print): unchecked radios plus a no-records marker is
//! still the pre-selection page, refused as above. The mock
//! fixture format (`data-mock-row`,
//! see `parsers::mod` docs) remains as a fallback for fixtures
//! only, selected by its explicit marker.
//!
//! Contract pinned by `tests/parser_results.rs`.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, has_mock_marker, mock_page_attr, mock_page_f32, mock_rows,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{ResultCourse, ResultData, ResultSummary};

pub const PAGE: &str = "results";

/// Most cells materialised from one real table row (the tab prints
/// ten columns); bounds a hostile row of tiny cells.
const MAX_CELLS_PER_ROW: usize = 64;
/// Most `<tr>` segments scanned in one body, all tables combined.
const MAX_SCANNED_ROWS: usize = 50_000;
/// Longest cell text retained; a session label is far below this.
const MAX_CELL_BYTES: usize = 64 * 1024;

/// The exact Result Details headers, normalised (see
/// `normalise_header`): Show, Session, Section, Registered
/// Courses, Failed Courses, Registered Credits, Earned Credits,
/// SGPA, CGPA, Result Date.
const HEADERS: [&str; 10] = [
    "show",
    "session",
    "section",
    "registered courses",
    "failed courses",
    "registered credits",
    "earned credits",
    "sgpa",
    "cgpa",
    "result date",
];

pub fn parse_results(html: &str, fetched_at_unix: u64) -> ErpResult<ResultData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    // Fixtures only: the explicit mock marker selects the mock format.
    // A real ERP body never carries it and goes through the
    // exact-header table extraction below.
    if has_mock_marker(html) {
        return parse_mock(html, fetched_at_unix);
    }
    parse_real_table(html, fetched_at_unix)
}

fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<ResultData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "results", &mut budget)? {
        courses.push(ResultCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            credits: row.opt_f32(PAGE, "credits")?,
            grade: row.opt_string("grade"),
            grade_points: row.opt_f32(PAGE, "points")?,
            total_marks: row.opt_f32(PAGE, "total")?,
        });
    }
    Ok(ResultData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        courses,
        sgpa: mock_page_f32(PAGE, html, "sgpa")?,
        cgpa: mock_page_f32(PAGE, html, "cgpa")?,
        summaries: Vec::new(),
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real HTML table extraction (exact-header anchored, no HTML parser dep).
// ---------------------------------------------------------------------------

/// One `<tr>` segment: byte offset in the cleaned body plus its cells.
struct Row {
    start: usize,
    cells: Vec<String>,
    /// Number of `<td>`/`<th>` elements before colspan padding: a
    /// merged no-records/pager row is one element spanning the grid,
    /// unlike a sparse data row of many blank cells.
    elements: usize,
    has_rowspan: bool,
}

/// The anchor: a row whose cells are exactly the ten verified
/// headers, in order. No synonyms, no extra/missing/reordered
/// column — anything else is another shape and does not anchor.
fn is_results_header(cells: &[String]) -> bool {
    cells.len() == HEADERS.len()
        && cells
            .iter()
            .zip(HEADERS)
            .all(|(cell, header)| normalise_header(cell) == header)
}

fn parse_real_table(html: &str, fetched_at_unix: u64) -> ErpResult<ResultData> {
    let cleaned = strip_comments_and_raw_text(html);
    let rows = extract_rows(&cleaned)?;
    // The printed Semester/Year selection, when the page carries
    // one: exactly one checked roman radio labels the payload.
    let radios = roman_radios(&cleaned);
    let checked_semester = checked_radio_semester(&radios);

    let Some(header_index) = rows.iter().position(|row| is_results_header(&row.cells)) else {
        // No anchored table. First the pre-selection page (FIX E):
        // Result Details with its roman radios printed and none
        // checked — the generic tab GET landed before a selection
        // the app cannot yet post (mechanics uncaptured). That is
        // honestly unavailable, never "not published": it wins
        // over the empty shape below even if the page also prints
        // a no-records placeholder grid.
        if is_pre_selection_page(&cleaned, &radios) {
            return Err(ErpError::ReconPending(PAGE.to_string()));
        }
        // The one recognised shape left is the empty tab: a Result
        // Details page whose only content is a no-records marker.
        // Anything else (login bounce, another tab, drift) is
        // loud, never "not published".
        if is_recognised_empty_page(&cleaned) {
            return Ok(ResultData {
                semester: checked_semester,
                session: None,
                courses: Vec::new(),
                sgpa: None,
                cgpa: None,
                summaries: Vec::new(),
                fetched_at_unix,
            });
        }
        return Err(ErpError::layout(
            PAGE,
            "no results table header (Show | Session | Section | \
             Registered Courses | Failed Courses | Registered Credits | \
             Earned Credits | SGPA | CGPA | Result Date) found",
        ));
    };
    // Data rows belong to the anchored table only: stop at its
    // closing tag so a following table's rows never leak in.
    let lower = cleaned.to_ascii_lowercase();
    let header_start = rows.get(header_index).map_or(0, |row| row.start);
    if rows.get(header_index).is_some_and(|row| row.has_rowspan) {
        return Err(ErpError::layout(
            PAGE,
            "results table header uses rowspan — refusing to guess column alignment",
        ));
    }
    // Matching close, counting nested tables: the first `</table`
    // may close a table nested in a cell, and stopping there would
    // silently truncate the summaries after it.
    let table_end = matching_table_end(&lower, header_start).unwrap_or(cleaned.len());

    let mut summaries = Vec::new();
    for row in rows.get(header_index + 1..).unwrap_or_default() {
        if row.start >= table_end {
            break;
        }
        if row.cells.iter().all(|cell| cell.is_empty()) {
            continue; // spacer row
        }
        // A repeated header (long tables) is not a summary.
        if is_results_header(&row.cells) {
            continue;
        }
        // A merged one-element row is a no-records marker
        // (recognised empty when it precedes any summary) or a
        // pager/footer: skipped, and later rows still read. Any
        // other single-cell row (a section divider, a session
        // message) must not silently truncate the summaries after
        // it — that is drift, loudly.
        if row.elements == 1 {
            let text = row
                .cells
                .iter()
                .find(|cell| !cell.is_empty())
                .map_or("", String::as_str);
            if is_no_records(&text.to_ascii_lowercase()) || is_pager(text) {
                // Skip the marker, never stop: a pager between
                // pages (or an empty marker above real rows) must
                // not silently truncate the summaries after it.
                continue;
            }
            return Err(ErpError::layout(
                PAGE,
                "results table has a single-cell message row that is not an empty state",
            ));
        }
        if row.has_rowspan {
            return Err(ErpError::layout(
                PAGE,
                "results table row uses rowspan — refusing to guess column alignment",
            ));
        }
        if summaries.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        summaries.push(parse_summary_row(&row.cells)?);
    }
    // Mirror the last (latest printed) row into the legacy
    // top-level fields; per-semester figures stay in `summaries`.
    // `semester` is the checked radio's printed label (the row's
    // semester identity when one selection produced this page),
    // never inferred from row position or count.
    let last = summaries.last();
    Ok(ResultData {
        semester: checked_semester,
        session: last.and_then(|summary| summary.session.clone()),
        courses: Vec::new(),
        sgpa: last.and_then(|summary| summary.sgpa),
        cgpa: last.and_then(|summary| summary.cgpa),
        summaries,
        fetched_at_unix,
    })
}

/// Offset of the `</table` matching the table the header sits in,
/// counting nested `<table` opens after `from`.
fn matching_table_end(lower: &str, from: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut index = from;
    while index < lower.len() {
        let open = lower.get(index..).unwrap_or_default().find("<table");
        let close = lower.get(index..).unwrap_or_default().find("</table");
        match (open, close) {
            (_, None) => return None,
            (Some(open), Some(close)) if open < close => {
                depth += 1;
                index += open + "<table".len();
            }
            (_, Some(close)) => {
                depth -= 1;
                if depth == 0 {
                    return Some(index + close);
                }
                index += close + "</table".len();
            }
        }
    }
    None
}

fn parse_summary_row(cells: &[String]) -> ErpResult<ResultSummary> {
    if cells.len() != HEADERS.len() {
        return Err(ErpError::layout(
            PAGE,
            format!(
                "results row has {} cells, header has {}",
                cells.len(),
                HEADERS.len()
            ),
        ));
    }
    // cells[0] is the empty Show/expand cell: never stored.
    let cell = |idx: usize| cells.get(idx).map_or("", String::as_str);
    let session = opt_text(cell(1));
    if let Some(session) = &session {
        checked_term_label("session", session)?;
    }
    let section = opt_text(cell(2));
    if let Some(section) = &section {
        checked_text("section", section)?;
    }
    let result_date = opt_text(cell(9));
    if let Some(result_date) = &result_date {
        checked_text("result date", result_date)?;
    }
    Ok(ResultSummary {
        session,
        section,
        registered_courses: parse_count(cell(3), "registered courses")?,
        failed_courses: parse_count(cell(4), "failed courses")?,
        registered_credits: parse_number(cell(5), "registered credits")?,
        earned_credits: parse_number(cell(6), "earned credits")?,
        // Printed figures verbatim: never recomputed from the
        // credits/counts above or from each other.
        sgpa: parse_number(cell(7), "sgpa")?,
        cgpa: parse_number(cell(8), "cgpa")?,
        result_date,
    })
}

/// Optional printed text: blank / dash / NA placeholders are absent
/// (`None`), anything else is carried verbatim.
fn opt_text(raw: &str) -> Option<String> {
    let text = raw.trim();
    if is_placeholder(text) {
        None
    } else {
        Some(text.to_string())
    }
}

fn is_placeholder(text: &str) -> bool {
    matches!(
        text.to_ascii_lowercase().as_str(),
        "" | "-" | "—" | "–" | "na" | "n/a" | "not declared" | "not published" | "not available"
    )
}

/// A printed figure: placeholder = not printed (`None`, never 0); a
/// printed 0 is `Some(0.0)`. Anything else must be the plain
/// non-negative decimal the ERP prints — sign, exponent, comma,
/// percent, ratio, placeholder words and overflow are drift, never
/// coerced. No upper cap: the printed value is carried as-is.
fn parse_number(raw: &str, field: &str) -> ErpResult<Option<f32>> {
    let text = raw.trim();
    if is_placeholder(text) {
        return Ok(None);
    }
    let (int_part, frac_part) = match text.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (text, None),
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
            format!("{field} cell is not a plain number"),
        )),
    }
}

/// A printed course count: placeholder = not printed (`None`, never
/// 0); a printed 0 is `Some(0)`. Only plain digits — a decimal,
/// sign or grouped count is drift, never truncated or coerced.
fn parse_count(raw: &str, field: &str) -> ErpResult<Option<u32>> {
    let text = raw.trim();
    if is_placeholder(text) {
        return Ok(None);
    }
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(ErpError::layout(
            PAGE,
            format!("{field} cell is not a plain count"),
        ));
    }
    text.parse::<u32>()
        .map(Some)
        .map_err(|_| ErpError::layout(PAGE, format!("{field} cell is not a plain count")))
}

/// Header text normalised for anchor matching: lowercase
/// alphanumerics and single spaces (`Registered  Courses` and
/// `Registered Courses` are the same printed header; a renamed
/// column is not).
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

/// A pager footer ("1 2 3", "Page 1 of 4") spanning the grid.
fn is_pager(text: &str) -> bool {
    let normalised: String = text
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect();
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

fn is_no_records(text: &str) -> bool {
    text.contains("no record")
        || text.contains("no data")
        || text.contains("not found")
        || text.contains("not declared")
        || text.contains("not published")
        || text.contains("no result")
}

/// The empty tab without a table: a no-records marker on a page
/// that identifies itself as the results page — a heading naming
/// Result(s), or a grid id/class naming the result table (ASP.NET
/// `gvResult`-style). A mere nav/tab link saying "Result Details"
/// (present in the chrome of every tab) plus some other grid's
/// empty marker must not collapse into "not published", and
/// neither half alone is enough.
fn is_recognised_empty_page(cleaned: &str) -> bool {
    let text = normalise_header(&visible_text(cleaned));
    if !is_no_records(&text) {
        return false;
    }
    let lower = cleaned.to_ascii_lowercase();
    // Heading naming the page.
    for level in ["h1", "h2", "h3", "h4"] {
        let mut from = 0;
        while let Some(start) = find_tag(&lower, level, from) {
            let Some(open_end) = tag_close(&lower, start) else {
                break;
            };
            let content_start = open_end + 1;
            let content_end = lower
                .get(content_start..)
                .unwrap_or_default()
                .find(&format!("</{level}"))
                .map_or(cleaned.len(), |offset| content_start + offset);
            // Whole word only: a "Resultant Forces" heading is not
            // the results page.
            if normalise_header(&visible_text(
                cleaned.get(content_start..content_end).unwrap_or_default(),
            ))
            .split(' ')
            .any(|word| word == "result" || word == "results")
            {
                return true;
            }
            from = content_end;
        }
    }
    // A table/grid whose id or class *value* names the result grid.
    // The word merely appearing later in a tag that also carries an
    // id/class — a nav link `<a class="nav" href="/result">`, present
    // in the chrome of every tab — proves nothing.
    let mut from = 0;
    while let Some(rel) = lower.get(from..).unwrap_or_default().find('<') {
        let start = from + rel;
        let Some(end) = tag_close(&lower, start) else {
            break;
        };
        let tag = lower.get(start..=end).unwrap_or_default();
        if ["id", "class"]
            .iter()
            .any(|attr| attr_value_in_tag(tag, attr).is_some_and(|value| value.contains("result")))
        {
            return true;
        }
        from = end + 1;
    }
    false
}

/// One printed Semester/Year radio: its roman label text and
/// whether the served page marks it checked. Generic HTML only —
/// the label is the visible text beside the input (ASP.NET
/// RadioButtonList shape `<input type="radio" …><label>II</label>`
/// or a wrapping `<label>`), never the input's `value` (uncaptured
/// mechanics: a value could be an id, not the semester) and never
/// a guessed field name.
struct RomanRadio {
    label: String,
    checked: bool,
}

/// Roman semester labels the tab may print (I | II proven 23 Dec
/// 2026; later semesters join as the ERP offers them — the app
/// reflects printed options, it never synthesises one).
fn is_roman_semester(token: &str) -> bool {
    matches!(
        token,
        "I" | "II" | "III" | "IV" | "V" | "VI" | "VII" | "VIII" | "IX" | "X" | "XI" | "XII"
    )
}

/// Every radio input whose printed label is a roman semester, in
/// document order. A radio with no roman label beside it (the
/// attendance Semester/Session radios, an unlabelled control) is
/// not a semester option and is ignored, so neighbouring tabs
/// never label a result.
fn roman_radios(cleaned: &str) -> Vec<RomanRadio> {
    let lower = cleaned.to_ascii_lowercase();
    let mut radios = Vec::new();
    let mut from = 0;
    while radios.len() < 64 {
        let Some(start) = find_tag(&lower, "input", from) else {
            break;
        };
        let Some(tag_end) = tag_close(&lower, start) else {
            break;
        };
        let tag = lower.get(start..=tag_end).unwrap_or_default();
        if attr_value_in_tag(tag, "type") == Some("radio") {
            // Label text: visible text after the input, cut at the
            // next input so an unlabelled radio never steals the
            // next option's label. Bounded; a label is one token.
            let after = tag_end + 1;
            let segment_end = lower
                .get(after..)
                .and_then(|tail| tail.find("<input"))
                .map_or(cleaned.len(), |offset| after + offset)
                .min(after + 512)
                .min(cleaned.len());
            let segment = cleaned.get(after..segment_end).unwrap_or_default();
            let label = visible_text(segment)
                .split_whitespace()
                .next()
                .map(|token| {
                    token
                        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
                        .to_ascii_uppercase()
                })
                .filter(|token| is_roman_semester(token));
            if let Some(label) = label {
                radios.push(RomanRadio {
                    label,
                    checked: has_attr_in_tag(tag, "checked"),
                });
            }
        }
        from = tag_end + 1;
    }
    radios
}

/// The printed selection: exactly one checked roman radio labels
/// the payload. None checked (pre-selection page) or several
/// checked (ambiguous groups) stays `None` — the semester is
/// never inferred from row position, count or session text.
fn checked_radio_semester(radios: &[RomanRadio]) -> Option<String> {
    let mut checked = radios.iter().filter(|radio| radio.checked);
    match (checked.next(), checked.next()) {
        (Some(only), None) => Some(only.label.clone()),
        _ => None,
    }
}

/// The pre-selection Result Details page: the page names itself,
/// prints at least two distinct roman semester radios (I | II as
/// proven), and none is checked — so no table can have been
/// selected yet. Refused as `ReconPending` by the caller: the
/// radio postback mechanics are uncaptured, and this shape must
/// never collapse into a recognised empty ("not published") or
/// layout drift. A single-radio page (a first-semester student)
/// is not recognised here and stays loud layout drift until the
/// capture confirms its shape.
fn is_pre_selection_page(cleaned: &str, radios: &[RomanRadio]) -> bool {
    if radios.iter().any(|radio| radio.checked) {
        return false;
    }
    let mut labels: Vec<&str> = radios.iter().map(|radio| radio.label.as_str()).collect();
    labels.sort_unstable();
    labels.dedup();
    labels.len() >= 2 && normalise_header(&visible_text(cleaned)).contains("result details")
}

/// Whether a lowercased tag carries attribute `wanted` at an
/// attribute position, bare or valued (`checked`, `checked=""`,
/// `checked="checked"` all count — presence is the HTML
/// semantics). Quoted values are skipped whole, as in
/// [`attr_value_in_tag`].
fn has_attr_in_tag(tag: &str, wanted: &str) -> bool {
    let bytes = tag.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if matches!(bytes.get(index), Some(b'"' | b'\'')) {
            let quote = bytes.get(index).copied().unwrap_or(b'"');
            index += 1;
            while bytes.get(index).is_some_and(|byte| *byte != quote) {
                index += 1;
            }
            index += 1;
            continue;
        }
        let at_name = tag
            .get(index..index + wanted.len())
            .is_some_and(|word| word == wanted);
        let before_ok = index == 0
            || bytes
                .get(index - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after_ok = bytes
            .get(index + wanted.len())
            .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
        if at_name && before_ok && after_ok {
            return true;
        }
        index += 1;
    }
    false
}

/// One attribute's value in a lowercased tag, parsed at attribute
/// positions (quoted values skipped whole, so `title=" id=x"` names
/// no id and `data-id` is not `id`).
fn attr_value_in_tag<'a>(tag: &'a str, wanted: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        // Skip a quoted value whole.
        if matches!(bytes.get(index), Some(b'"' | b'\'')) {
            let quote = bytes.get(index).copied().unwrap_or(b'"');
            index += 1;
            while bytes.get(index).is_some_and(|byte| *byte != quote) {
                index += 1;
            }
            index += 1;
            continue;
        }
        let at_name = tag
            .get(index..index + wanted.len())
            .is_some_and(|word| word == wanted);
        let before_ok = index == 0
            || bytes
                .get(index - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
        let after_ok = bytes
            .get(index + wanted.len())
            .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
        if at_name && before_ok && after_ok {
            let rest = tag.get(index + wanted.len()..).unwrap_or_default();
            let rest = rest.trim_start().strip_prefix('=')?.trim_start();
            if let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
                let inner = rest.get(quote.len_utf8()..).unwrap_or_default();
                let end = inner.find(quote).unwrap_or(inner.len());
                return inner.get(..end);
            }
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(rest.len());
            return rest.get(..end);
        }
        index += 1;
    }
    None
}

/// Session is a term identity (it keys the term-scoped cache): a
/// present-but-malformed label (control characters, overlong) can
/// never form a term identity, so it is drift. The verbatim value
/// is never echoed in the error.
fn checked_term_label(field: &str, value: &str) -> ErpResult<()> {
    checked_text(field, value)?;
    if value.chars().count() > MAX_TERM_LABEL_CHARS {
        return Err(ErpError::layout(
            PAGE,
            format!("{field} identity exceeds {MAX_TERM_LABEL_CHARS} characters"),
        ));
    }
    Ok(())
}

fn checked_text(field: &str, value: &str) -> ErpResult<()> {
    // Bidi overrides / zero-width format characters are not
    // `is_control`, but can spoof the printed session/section/date
    // in the UI while keying a different identity (see `term`).
    let spoofing = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    if value.chars().any(spoofing) {
        return Err(ErpError::layout(
            PAGE,
            format!("{field} identity contains control characters"),
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Generic table scanning (comments/script/style ignored, entities once).
// ---------------------------------------------------------------------------

/// Remove comments and script/style bodies: a fake table inside one
/// is text, never rows. Unterminated constructs swallow the rest of
/// the body, exactly as in HTML.
fn strip_comments_and_raw_text(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let mut out = String::with_capacity(html.len());
    let mut index = 0;
    while index < html.len() {
        let rest = lower.get(index..).unwrap_or_default();
        // A comment close (`-->`/`--!>`) already ends at its '>';
        // a raw-text close (`</script`) still needs its '>' skipped.
        // Skipping a further '>' after a comment would eat the next
        // tag whole — e.g. a following `<script>` opener, exposing
        // the script body as page text.
        let raw_close = if rest.starts_with("<!--") {
            Some(("-->", true))
        } else if rest.starts_with("<script") && tag_name_ends(rest, "<script") {
            Some(("</script", false))
        } else if rest.starts_with("<style") && tag_name_ends(rest, "<style") {
            Some(("</style", false))
        } else if rest.starts_with("<textarea") && tag_name_ends(rest, "<textarea") {
            Some(("</textarea", false))
        } else if rest.starts_with("<title") && tag_name_ends(rest, "<title") {
            Some(("</title", false))
        } else if rest.starts_with("<template") && tag_name_ends(rest, "<template") {
            // Inert content: a templated table is not a printed one.
            Some(("</template", false))
        } else if rest.starts_with("<noscript") && tag_name_ends(rest, "<noscript") {
            Some(("</noscript", false))
        } else {
            None
        };
        match raw_close {
            Some((close, ends_at_gt)) => {
                let found = if ends_at_gt {
                    // `-->` is 3 bytes, `--!>` is 4: using 3 for both
                    // left the final `>` behind as page text.
                    [
                        rest.get(1..)
                            .unwrap_or_default()
                            .find("-->")
                            .map(|offset| (offset, 3)),
                        rest.get(1..)
                            .unwrap_or_default()
                            .find("--!>")
                            .map(|offset| (offset, 4)),
                    ]
                    .into_iter()
                    .flatten()
                    .min_by_key(|(offset, _)| *offset)
                } else {
                    // `</scriptx>` is script text, not a close tag:
                    // only a close at a tag delimiter ends raw text.
                    find_raw_close(rest, close).map(|offset| (offset - 1, close.len()))
                };
                match found {
                    Some((offset, close_len)) => {
                        let end = index + 1 + offset + close_len;
                        index = if ends_at_gt {
                            end
                        } else {
                            lower
                                .get(end..)
                                .unwrap_or_default()
                                .find('>')
                                .map_or(html.len(), |gt| end + gt + 1)
                        };
                    }
                    None => break,
                }
            }
            None => {
                // Copy one char (UTF-8 safe; offsets stay aligned
                // because ASCII-lowercasing preserves byte length).
                let ch_len = html
                    .get(index..)
                    .unwrap_or_default()
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
                out.push_str(html.get(index..index + ch_len).unwrap_or_default());
                index += ch_len;
            }
        }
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

/// Offset (relative to `rest`, which starts at the raw-text opener)
/// of `close` (`</script`/`</style`) at a tag delimiter.
fn find_raw_close(rest: &str, close: &str) -> Option<usize> {
    let mut search = 1;
    while let Some(offset) = rest.get(search..).and_then(|tail| tail.find(close)) {
        let at = search + offset;
        if rest
            .as_bytes()
            .get(at + close.len())
            .is_none_or(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>'))
        {
            return Some(at);
        }
        search = at + close.len();
    }
    None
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
        let (cells, elements, has_rowspan) = extract_cells(segment, segment_lower)?;
        rows.push(Row {
            start,
            cells,
            elements,
            has_rowspan,
        });
        from = row_end.max(content_start);
        if from >= html.len() {
            break;
        }
    }
    Ok(rows)
}

/// Cells of one row segment: `<td>`/`<th>` texts in order. `colspan`
/// pads with empty cells so column indices stay aligned.
fn extract_cells(segment: &str, segment_lower: &str) -> ErpResult<(Vec<String>, usize, bool)> {
    let mut cells = Vec::new();
    let mut elements = 0;
    let mut has_rowspan = false;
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
        let colspan = span_of(
            segment_lower.get(start..=tag_end).unwrap_or_default(),
            "colspan",
        );
        if span_of(
            segment_lower.get(start..=tag_end).unwrap_or_default(),
            "rowspan",
        ) > 1
        {
            has_rowspan = true;
        }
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
        elements += 1;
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
    Ok((cells, elements, has_rowspan))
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
        match tail.find('>') {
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

/// Visible text of the whole cleaned body: tags become spaces,
/// entities decoded once, whitespace collapsed.
fn visible_text(cleaned: &str) -> String {
    let mut text = String::with_capacity(cleaned.len());
    let mut rest = cleaned;
    while let Some(open) = rest.find('<') {
        text.push_str(rest.get(..open).unwrap_or_default());
        text.push(' ');
        let tail = rest.get(open..).unwrap_or_default();
        match tail.find('>') {
            Some(close) => rest = tail.get(close + 1..).unwrap_or_default(),
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);
    let decoded = decode_entities(&text);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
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
fn span_of(tag_lower: &str, attr: &str) -> usize {
    // Attribute position only: `colspan=9` inside a quoted title or a
    // `data-colspan` attribute must not pad the row and shift columns.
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
                    .get(index..index + attr.len())
                    .is_some_and(|word| word == attr);
                let before_ok = index == 0
                    || bytes
                        .get(index - 1)
                        .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/');
                let after_ok = bytes
                    .get(index + attr.len())
                    .is_none_or(|b| b.is_ascii_whitespace() || matches!(b, b'=' | b'/' | b'>'));
                if at_name && before_ok && after_ok {
                    let rest = tag_lower.get(index + attr.len()..).unwrap_or_default();
                    let Some(rest) = rest.trim_start().strip_prefix('=') else {
                        return 1;
                    };
                    let rest = rest
                        .trim_start()
                        .trim_start_matches(['"', '\''])
                        .trim_start();
                    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                    return digits
                        .parse::<usize>()
                        .unwrap_or(1)
                        .clamp(1, MAX_CELLS_PER_ROW);
                }
            }
        }
        index += 1;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_link_to_result_is_not_an_empty_results_page() {
        // Chrome on every tab: a classed nav link whose href names
        // the result page, plus another grid's empty marker.
        let html = "<a class=\"nav\" href=\"/result\">Result Details</a>                    <p>No records to display</p>";
        assert!(parse_results(html, 0).is_err());
        // A grid whose id actually names the result grid is the
        // recognised empty tab.
        let html = "<table id=\"gvResult\"><tr><td>No records</td></tr></table>";
        let data = parse_results(html, 0).expect("recognised empty");
        assert!(data.summaries.is_empty());
    }

    #[test]
    fn single_cell_divider_does_not_truncate_summaries() {
        let header = "<tr><th>Show</th><th>Session</th><th>Section</th>            <th>Registered Courses</th><th>Failed Courses</th>            <th>Registered Credits</th><th>Earned Credits</th>            <th>SGPA</th><th>CGPA</th><th>Result Date</th></tr>";
        let row = "<tr><td></td><td>2026-27</td><td>A</td><td>5</td><td>0</td>            <td>20</td><td>20</td><td>9.0</td><td>9.0</td><td>2027-01-01</td></tr>";
        let html = format!(
            "<table>{header}{row}<tr><td colspan=\"10\">Semester II</td></tr>{row}</table>"
        );
        assert!(parse_results(&html, 0).is_err());
        let html =
            format!("<table>{header}{row}<tr><td colspan=\"10\">Page 1 of 1</td></tr></table>");
        assert_eq!(parse_results(&html, 0).expect("parses").summaries.len(), 1);
        // A pager between summary rows must not truncate the rest.
        let html = format!(
            "<table>{header}{row}<tr><td colspan=\"10\">Page 1 of 2</td></tr>{row}</table>"
        );
        assert_eq!(parse_results(&html, 0).expect("parses").summaries.len(), 2);
    }
}
