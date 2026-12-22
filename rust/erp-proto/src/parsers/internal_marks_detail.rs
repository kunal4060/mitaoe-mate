//! Internal Marks component popup parser (course-code click on the
//! Internal Marks tab). Recon-verified columns: Assessment Type,
//! Obtained, Max.
//!
//! Extraction is header-anchored against the real HTML table: the
//! first row whose cells name an **assessment** column and an
//! **obtained** marks column anchors the table, columns are mapped
//! by header text — never by position — and the data rows of that
//! table follow it. A **max** column ("Max", "Maximum Marks",
//! "Out Of") is mapped when the popup prints one; the real internal
//! marks pages show obtained marks only, with no maximum anywhere,
//! so an absent max column (or a blank max cell) is `None` on every
//! component — never invented, never 0. Layout/navigation tables
//! before the anchored table, comments and script/style bodies are
//! ignored. A body with no such header row (login bounce, drifted
//! layout) is a layout error, never a silent empty list; an anchored
//! table with no data rows (or a "no records" row) is a recognised
//! empty. The mock fixture format (`data-mock-row`, see
//! `parsers::mod` docs) remains as a fallback for fixtures only,
//! selected by its explicit marker.
//!
//! Contract (pinned by `tests/parser_internal_marks_detail.rs`):
//! - `course_code` is the popup identity: required, trimmed, and free
//!   of control characters — it keys the popup request and the cache
//!   path, so a missing/blank/conflicting/control-bearing code is
//!   layout drift, never a payload filed under no course. On the
//!   real popup it is read from a printed Course/Subject/Paper Code
//!   label above the table, or from a code column in the table
//!   itself (every row must agree); it is never invented. Course
//!   name is optional display text: absent or blank is `None`,
//!   conflicting duplicates read as unknown (`None`), never
//!   first-wins.
//! - Assessment Type is required per row (missing/blank is drift) and
//!   carried verbatim: the assessment vocabulary/scheme is unverified,
//!   so no label is classified, sorted or deduplicated. A printed
//!   Total row is the popup's own summary, not a component, and is
//!   skipped on the real table (storing it would double-count).
//! - Obtained/Max are optional printed numbers: absent or blank is
//!   `None` (unposted / not printed), never 0, and distinct from a
//!   posted 0. On the real table a dash/NA/AB cell is likewise
//!   unposted (`None`), matching the Internal Marks tab parser. A
//!   present value must be the plain non-negative decimal the ERP
//!   prints — negative, `+`-signed, exponent, `NaN`/`inf` or other
//!   non-numeric text is drift, not a guess. No cross-check against
//!   Max: obtained above max (bonus/grace) is preserved as printed,
//!   since no scheme is assumed.
//! - Empty is not failure: a recognised popup (anchored header +
//!   identity, or mock marker + identity) with zero component rows
//!   parses to an empty list — the page spec's `LegitimatelyEmpty`
//!   policy decides whether that may replace cache. No header, or no
//!   identity, is an `UnrecognisedLayout` error instead. Row order
//!   and duplicate rows are preserved as printed. Payment
//!   affordances are never parsed or stored.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, mock_page_attr, mock_page_require_identity, mock_rows,
};
use crate::types::{InternalMarkComponent, InternalMarksDetailData};

pub const PAGE: &str = "internal_marks_detail";

/// Most cells materialised from one real table row (the popup prints
/// a handful of columns); bounds a hostile row of tiny cells.
const MAX_CELLS_PER_ROW: usize = 64;
/// Most `<tr>` segments scanned in one body, all tables combined.
const MAX_SCANNED_ROWS: usize = 50_000;
/// Longest cell text retained; an assessment label is far below this.
const MAX_CELL_BYTES: usize = 64 * 1024;

pub fn parse_internal_marks_detail(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<InternalMarksDetailData> {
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

fn parse_mock(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksDetailData> {
    let mut budget = PageBudget::new();
    let mut components = Vec::new();
    for row in mock_rows(PAGE, html, "internal-mark-component", &mut budget)? {
        components.push(InternalMarkComponent {
            assessment_type: row.require(PAGE, "assessment-type")?.to_string(),
            // Absent = not posted yet, never 0.
            obtained: row.opt_f32(PAGE, "obtained")?,
            max: row.opt_f32(PAGE, "max")?,
        });
    }
    Ok(InternalMarksDetailData {
        course_code: mock_page_require_identity(PAGE, html, "course-code")?,
        course_name: mock_page_attr(html, "course-name"),
        components,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real HTML table extraction (header-anchored, no HTML parser dependency).
// ---------------------------------------------------------------------------

/// Column mapping read off the header row's own text. `max` is
/// optional: the real pages print obtained only, so no max column
/// means `None` on every component, never an invented maximum.
struct Columns {
    assessment: usize,
    obtained: usize,
    max: Option<usize>,
    code: Option<usize>,
    name: Option<usize>,
}

/// One `<tr>` segment: byte offset in the cleaned body plus its cells.
struct Row {
    start: usize,
    cells: Vec<String>,
}

fn parse_real_table(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksDetailData> {
    let cleaned = strip_comments_and_raw_text(html);
    let rows = extract_rows(&cleaned)?;
    let Some((header_index, columns)) = rows
        .iter()
        .enumerate()
        .find_map(|(index, row)| classify_header(&row.cells).map(|cols| (index, cols)))
    else {
        return Err(ErpError::layout(
            PAGE,
            "no internal-marks-detail table header (assessment + obtained marks columns) found",
        ));
    };
    // Data rows belong to the anchored table only: stop at its
    // closing tag so a following table's rows never leak in.
    let header_start = rows.get(header_index).map_or(0, |row| row.start);
    let table_end = anchored_table_end(&cleaned, header_start);

    // Popup identity printed above the table (label/value), if any.
    let (label_code, label_name) = printed_identity(
        cleaned.get(..header_start).unwrap_or_default(),
        rows.get(..header_index).unwrap_or_default(),
    );

    let mut components = Vec::new();
    let mut column_code: Option<String> = None;
    let mut column_name: Option<String> = None;
    let mut name_conflict = false;
    for row in rows.get(header_index + 1..).unwrap_or_default() {
        if row.start >= table_end {
            break;
        }
        if row.cells.iter().all(|cell| cell.is_empty()) {
            continue; // spacer row
        }
        // A repeated header (long tables) is not a component. A
        // one-cell "no records" row before any component is the
        // recognised empty state; any other one-cell row is a
        // pager/footer and the component rows are done.
        if classify_header(&row.cells).is_some() {
            continue;
        }
        if row.cells.len() == 1 {
            break;
        }
        // A colspan "no records" row pads to header width with empty
        // cells; it is the recognised empty state, not a component
        // whose assessment happens to read "No records found".
        let mut non_empty = row.cells.iter().filter(|cell| !cell.is_empty());
        if let (Some(only), None) = (non_empty.next(), non_empty.next())
            && is_no_records(only)
        {
            break;
        }
        let cell = |index: usize| row.cells.get(index).map_or("", String::as_str);
        let assessment_type = cell(columns.assessment).trim().to_string();
        if assessment_type.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                "internal-marks-detail assessment type contains control characters",
            ));
        }
        if is_total_label(&assessment_type) {
            continue;
        }
        if assessment_type.len() > 512 {
            return Err(ErpError::layout(
                PAGE,
                "internal-marks-detail assessment type exceeds parser size cap",
            ));
        }
        if assessment_type.is_empty() {
            return Err(ErpError::layout(
                PAGE,
                "internal-marks-detail row is missing its assessment type",
            ));
        }
        // A code/name column, when the table prints one, must agree
        // on every row: this popup is one course's breakdown.
        if let Some(index) = columns.code {
            let code = cell(index).trim();
            if !code.is_empty() {
                match &column_code {
                    None => column_code = Some(code.to_string()),
                    Some(existing) if existing == code => {}
                    Some(_) => {
                        return Err(ErpError::layout(
                            PAGE,
                            "internal-marks-detail rows disagree on the course code",
                        ));
                    }
                }
            }
        }
        if let Some(index) = columns.name {
            let name = cell(index).trim();
            if name.chars().any(char::is_control) {
                name_conflict = true;
            } else if !name.is_empty() {
                match &column_name {
                    None => column_name = Some(name.to_string()),
                    Some(existing) if existing == name => {}
                    Some(_) => name_conflict = true,
                }
            }
        }
        if components.len() >= MAX_ROWS {
            return Err(ErpError::layout(
                PAGE,
                format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
            ));
        }
        components.push(InternalMarkComponent {
            assessment_type,
            obtained: parse_mark(cell(columns.obtained), "obtained")?,
            // No max column printed = no maximum known: `None`,
            // never invented from the obtained marks or a scheme.
            max: match columns.max {
                Some(index) => parse_mark(cell(index), "max")?,
                None => None,
            },
        });
    }

    let (course_code, course_name) = resolve_identity(
        label_code,
        label_name,
        column_code,
        if name_conflict { None } else { column_name },
        name_conflict,
    )?;
    Ok(InternalMarksDetailData {
        course_code,
        course_name,
        components,
        fetched_at_unix,
    })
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

/// Merge the label-printed identity with any code/name column values.
/// The code is required and every source must agree; the name is
/// optional display text and any conflict reads as unknown.
fn resolve_identity(
    label_code: Option<String>,
    label_name: Option<String>,
    column_code: Option<String>,
    column_name: Option<String>,
    name_conflict: bool,
) -> ErpResult<(String, Option<String>)> {
    // Normalise each source before comparing: a label printing
    // "2310211T - Subject" and a column printing "2310211T" agree,
    // and "2310211-T" keeps its type suffix — joins key on the
    // full code+type, so the `T`/`L` is never split off as a name.
    let split = |raw: Option<String>| -> (Option<String>, Option<String>) {
        let Some(raw) = raw else {
            return (None, None);
        };
        if let Some((head, tail)) = raw.split_once(['-', '–', ':']) {
            let head = head.trim();
            let tail = tail.trim();
            if !head.is_empty()
                && !head.contains(char::is_whitespace)
                && head.chars().any(|c| c.is_ascii_digit())
                && !tail.is_empty()
            {
                if tail.len() == 1 && tail.chars().all(|c| matches!(c, 'T' | 'L' | 't' | 'l')) {
                    return (Some(format!("{head}{}", tail.to_ascii_uppercase())), None);
                }
                return (Some(head.to_string()), Some(tail.to_string()));
            }
        }
        (Some(raw), None)
    };
    let (label_code, label_tail_name) = split(label_code);
    let (column_code, column_tail_name) = split(column_code);
    let code = match (label_code, column_code) {
        (Some(label), Some(column)) if label != column => {
            return Err(ErpError::layout(
                PAGE,
                "internal-marks-detail popup identity conflicts with its table course code",
            ));
        }
        (Some(label), _) => label,
        (None, Some(column)) => column,
        (None, None) => {
            return Err(ErpError::layout(
                PAGE,
                "internal-marks-detail popup prints no course code identity",
            ));
        }
    };
    let mut name: Option<String> = None;
    let mut conflict = name_conflict;
    for candidate in [label_name, column_name, label_tail_name, column_tail_name]
        .into_iter()
        .flatten()
        .filter(|candidate| !candidate.trim().is_empty())
    {
        match &name {
            None => name = Some(candidate),
            Some(existing) if *existing == candidate => {}
            Some(_) => conflict = true,
        }
    }
    if conflict {
        name = None;
    }
    if code.is_empty() {
        return Err(ErpError::layout(
            PAGE,
            "internal-marks-detail popup prints no course code identity",
        ));
    }
    if code.chars().any(char::is_control) {
        return Err(ErpError::layout(
            PAGE,
            "course code identity contains control characters",
        ));
    }
    if code.chars().any(char::is_whitespace) {
        return Err(ErpError::layout(
            PAGE,
            "course code identity contains whitespace",
        ));
    }
    if code.len() > 64 {
        return Err(ErpError::layout(
            PAGE,
            "course code identity exceeds parser size cap",
        ));
    }
    Ok((
        code,
        name.filter(|name| !name.is_empty() && !name.chars().any(char::is_control)),
    ))
}

/// Course code/name printed as label/value above the anchored table:
/// a label cell followed by its value cell in an identity table, or
/// an inline `Course Code : 2310211T` line. Conflicting code labels
/// are ambiguous identity and read as absent, so the required-code
/// check fails loudly instead of filing under the first value;
/// conflicting names read as unknown. Only explicit code/name labels
/// count — a bare "Course" heading names neither.
fn printed_identity(above: &str, rows_above: &[Row]) -> (Option<String>, Option<String>) {
    const CODE_LABELS: [&str; 3] = ["course code", "subject code", "paper code"];
    const NAME_LABELS: [&str; 3] = ["course name", "subject name", "paper name"];
    let mut codes: Vec<String> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    let mut record = |is_code: bool, value: &str| {
        let value = value.trim().to_string();
        if value.is_empty() {
            return;
        }
        let bucket = if is_code { &mut codes } else { &mut names };
        if !bucket.contains(&value) {
            bucket.push(value);
        }
    };
    // Label cell -> next cell, in tables above the anchored one. The
    // value must not itself be a header label (a neighbouring table's
    // header row pairs "Course Code" with "Course Name").
    for row in rows_above {
        for (index, cell) in row.cells.iter().enumerate() {
            let label = normalise_header(cell);
            let is_code = CODE_LABELS.contains(&label.as_str());
            if !is_code && !NAME_LABELS.contains(&label.as_str()) {
                continue;
            }
            if let Some(value) = row.cells.get(index + 1) {
                let normalised = normalise_header(value);
                if !CODE_LABELS.contains(&normalised.as_str())
                    && !NAME_LABELS.contains(&normalised.as_str())
                {
                    record(is_code, value);
                }
            }
        }
    }
    // Inline `Label : value` lines in the visible text above.
    for line in visible_lines(above) {
        let lowered = line.to_ascii_lowercase();
        for (labels, is_code) in [(CODE_LABELS, true), (NAME_LABELS, false)] {
            for label in labels {
                let Some(rest) = lowered.strip_prefix(label) else {
                    continue;
                };
                let rest = rest.trim_start();
                let Some(value) = rest
                    .strip_prefix(':')
                    .or_else(|| rest.strip_prefix('='))
                    .or_else(|| rest.strip_prefix('-'))
                else {
                    continue;
                };
                // Cut a second label printed on the same line
                // (`Course Code: X Course Name: Y`) off the value.
                let mut value = value.trim();
                for other in CODE_LABELS.iter().chain(NAME_LABELS.iter()) {
                    if let Some(pos) = value.find(other) {
                        value = value.get(..pos).unwrap_or_default().trim_end();
                    }
                }
                // `value` is a slice of the lowercased line; codes
                // are case-carrying identity (the `T`/`L` suffix),
                // so recover the printed casing from the original
                // (ASCII-lowercasing preserves byte offsets).
                let start = value.as_ptr() as usize - lowered.as_ptr() as usize;
                record(
                    is_code,
                    line.get(start..start + value.len()).unwrap_or_default(),
                );
            }
        }
    }
    let code = match codes.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    };
    let name = match names.as_slice() {
        [only] => Some(only.clone()),
        _ => None,
    };
    (code, name)
}

/// Visible text lines of a fragment: tags become line breaks,
/// entities decoded once, whitespace collapsed per line.
fn visible_lines(fragment: &str) -> Vec<String> {
    let mut text = String::with_capacity(fragment.len());
    let mut rest = fragment;
    while let Some(open) = rest.find('<') {
        text.push_str(rest.get(..open).unwrap_or_default());
        let tail = rest.get(open..).unwrap_or_default();
        // Quote-aware: `title="a>b"` must not leak attribute
        // text (a session href fragment) into the cell value.
        match tag_close(tail, 0) {
            Some(close) => {
                text.push('\n');
                rest = tail.get(close + 1..).unwrap_or_default();
            }
            None => {
                rest = "";
                break;
            }
        }
    }
    text.push_str(rest);
    decode_entities(&text)
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect()
}

/// A mark as printed: blank / dash / NA / AB = not posted (`None`,
/// never 0); a posted 0 is `Some(0.0)`. Anything else must be the
/// plain non-negative decimal the ERP prints — `8/10`, `8%`, `1e2`,
/// `+8` and negatives are drift, not marks to store at face value.
/// The value is never echoed in the error.
fn parse_mark(raw: &str, field: &str) -> ErpResult<Option<f32>> {
    let text = raw.trim();
    let lowered = text.to_ascii_lowercase();
    if matches!(
        lowered.as_str(),
        "" | "-" | "—" | "–" | "na" | "n/a" | "not posted" | "not available" | "absent" | "ab"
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
            format!("{field} marks cell is not a plain number"),
        )),
    }
}

/// Header text normalised for anchor matching: lowercase alphanumerics
/// and single spaces (`Assessment Type`, `Marks Obtained`, …).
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

/// Map a row's cells to columns by header text, or `None` when the
/// row is not the component-popup header. Both anchors are required:
/// an assessment column and an obtained column. A max/out-of column
/// is never the obtained column, and is itself optional — absent
/// max is `None` per component, never invented. Duplicate anchors
/// are ambiguous and do not anchor — the page then fails loudly
/// instead of filing marks under a guessed column.
fn classify_header(cells: &[String]) -> Option<Columns> {
    let headers: Vec<String> = cells.iter().map(|cell| normalise_header(cell)).collect();
    let unique = |matches: &[usize]| match matches {
        [only] => Some(*only),
        _ => None,
    };
    let assessment_matches: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(_, h)| h.contains("assessment") || h.contains("component"))
        .map(|(index, _)| index)
        .collect();
    let assessment = unique(&assessment_matches)?;

    // Word-level matching: "Remarks" contains "marks" and must never
    // anchor as a marks column.
    let has_word = |h: &str, word: &str| h.split(' ').any(|token| token == word);
    let is_max = |h: &str| has_word(h, "max") || has_word(h, "maximum") || h.contains("out of");
    // Prefer an explicit "obtained" column, then a plain marks
    // column ("Marks", "Total Marks") — never a max/out-of column.
    // The first tier that matches must match exactly once.
    let tiers: [&dyn Fn(&str) -> bool; 2] = [&|h: &str| h.contains("obtained"), &|h: &str| {
        has_word(h, "marks") || has_word(h, "mark")
    }];
    let mut obtained = None;
    for tier in tiers {
        let matches: Vec<usize> = headers
            .iter()
            .enumerate()
            .filter(|(index, h)| *index != assessment && tier(h) && !is_max(h))
            .map(|(index, _)| index)
            .collect();
        if !matches.is_empty() {
            obtained = unique(&matches);
            break;
        }
    }
    let obtained = obtained?;

    // Max column when printed; duplicates are ambiguous, not
    // first-wins, so the row does not anchor at all.
    let max_matches: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(index, h)| *index != assessment && *index != obtained && is_max(h))
        .map(|(index, _)| index)
        .collect();
    let max = match max_matches.as_slice() {
        [] => None,
        [only] => Some(*only),
        _ => return None,
    };

    // Optional identity columns printed in the table itself.
    let code_matches: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(index, h)| {
            *index != assessment && *index != obtained && Some(*index) != max && h.contains("code")
        })
        .map(|(index, _)| index)
        .collect();
    let code = unique(&code_matches);
    let name_matches: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(index, h)| {
            *index != assessment
                && *index != obtained
                && Some(*index) != max
                && Some(*index) != code
                && (h.contains("subject") || h.contains("course") || h.contains("paper"))
                && (h.contains("name") || h.contains("title"))
        })
        .map(|(index, _)| index)
        .collect();
    // Duplicate name columns are ambiguous, never first-wins.
    let name = unique(&name_matches);
    Some(Columns {
        assessment,
        obtained,
        max,
        code,
        name,
    })
}

fn is_no_records(cell: &str) -> bool {
    let text = normalise_header(cell);
    text.contains("no record") || text.contains("no data") || text.contains("not found")
}

fn is_total_label(cell: &str) -> bool {
    let text = normalise_header(cell);
    text == "total" || text.starts_with("grand total") || text.starts_with("total ")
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
        // Quote-aware, like the tab parser: `title="a>b"` must not
        // leak attribute text (a session href fragment) into the
        // assessment/name/code value.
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
