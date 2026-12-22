//! Result Details tab parser, matched to the real structure seen
//! 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`).
//!
//! Real shape: the tab first prints Semester/Year radios `[I | II]`
//! and the table appears only after a radio is selected — selecting
//! it is the request builder's job; this parser reads the table
//! only and never invents the semester from the radio. The table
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
//! row for existing consumers; `semester` stays `None` on the real
//! path (the table prints no semester column) and `courses` stays
//! empty (the tab prints no per-course rows).
//!
//! Recognised empties: the anchored header with no data rows (or a
//! merged no-records row), and a Result Details page printing only
//! a no-records marker. The mock fixture format (`data-mock-row`,
//! see `parsers::mod` docs) remains as a fallback for fixtures
//! only, selected by its explicit marker.
//!
//! Contract pinned by `tests/parser_results.rs`.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_page_attr, mock_page_f32, mock_rows,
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
    if html.contains("MOCK FIXTURE") {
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

    let Some(header_index) = rows.iter().position(|row| is_results_header(&row.cells)) else {
        // No anchored table. The one recognised shape left is the
        // empty tab: a Result Details page whose only content is a
        // no-records marker. Anything else (login bounce, another
        // tab, the pre-radio-select page, drift) is loud, never
        // "not published".
        if is_recognised_empty_page(&cleaned) {
            return Ok(ResultData {
                semester: None,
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
    let table_end = lower
        .get(header_start..)
        .unwrap_or_default()
        .find("</table")
        .map_or(cleaned.len(), |offset| header_start + offset);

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
        // pager/footer: either way the summary rows are done.
        if row.elements == 1 {
            break;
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
    let last = summaries.last();
    Ok(ResultData {
        semester: None,
        session: last.and_then(|summary| summary.session.clone()),
        courses: Vec::new(),
        sgpa: last.and_then(|summary| summary.sgpa),
        cgpa: last.and_then(|summary| summary.cgpa),
        summaries,
        fetched_at_unix,
    })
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
            if normalise_header(&visible_text(
                cleaned.get(content_start..content_end).unwrap_or_default(),
            ))
            .contains("result")
            {
                return true;
            }
            from = content_end;
        }
    }
    // A table/grid whose id or class names the result grid.
    let mut from = 0;
    while let Some(offset) = lower.get(from..).unwrap_or_default().find("result") {
        let at = from + offset;
        let tag_start = lower.get(..at).unwrap_or_default().rfind('<');
        let in_tag = tag_start.is_some_and(|start| {
            let tag = lower.get(start..at).unwrap_or_default();
            !tag.contains('>') && (tag.contains("id=") || tag.contains("class="))
        });
        if in_tag {
            return true;
        }
        from = at + "result".len();
    }
    false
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
    if value.chars().any(char::is_control) {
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
        } else {
            None
        };
        match raw_close {
            Some((close, ends_at_gt)) => {
                let found = if ends_at_gt {
                    [
                        rest.get(1..).unwrap_or_default().find("-->"),
                        rest.get(1..).unwrap_or_default().find("--!>"),
                    ]
                    .into_iter()
                    .flatten()
                    .min()
                    .map(|offset| (offset, 3))
                } else {
                    rest.get(1..)
                        .unwrap_or_default()
                        .find(close)
                        .map(|offset| (offset, close.len()))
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
        let (cells, elements) = extract_cells(segment, segment_lower)?;
        rows.push(Row {
            start,
            cells,
            elements,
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
fn extract_cells(segment: &str, segment_lower: &str) -> ErpResult<(Vec<String>, usize)> {
    let mut cells = Vec::new();
    let mut elements = 0;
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
    Ok((cells, elements))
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
fn colspan_of(tag_lower: &str) -> usize {
    let Some(pos) = tag_lower.find("colspan") else {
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
