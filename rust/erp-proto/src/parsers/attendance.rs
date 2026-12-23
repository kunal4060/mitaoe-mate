//! Attendance parser — two real shapes (22 Dec 2026 checks; source of
//! truth `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`). No assumed headers:
//! only the exact printed headers below anchor columns, by header
//! text, never by position.
//!
//! Shape A — Student Complete Detail → Attendance Details tab
//! (Semester III): Attendance Type radios [Semester checked | Session],
//! Semester combobox `III`; summary label/value `Total Classes` /
//! `Present` / `Absent` / `OD` / `%`; nine-column subject table
//! `Course Code` (link cell) | `Course Name` | `Component` |
//! `Course Type` | `Faculty Name` | `Total Classes` | `Present` |
//! `Absent` | `%`, 7 rows. There is NO per-subject OD column in this
//! shape (OD is summary-only), so `classes_od` is `None` — never
//! zero and never distributed from the summary. `Component` and
//! `Faculty Name` are stored verbatim (`component` / `faculty_name`);
//! their value vocabularies are unverified, so neither is guessed
//! into another field.
//!
//! Shape B — Student Attendance Details page (earlier check): 5x2
//! summary `Total Classes` / `Present` / `Absent` / `OD` /
//! `Total Attendance (%)`; eight-column subject table inside the
//! ASP.NET ListView `lvAttendanceDetails` — `Course Code` (the
//! `lnkccode` link cell) | `Course Name` | `Subject Type` |
//! `Total Classes` | `Total Present` | `Total Absent` | `Total OD` |
//! `Total Attendance(%)` (no space before the parenthesis, unlike the
//! summary label), 7 subjects. No Component/Faculty Name column, so
//! both stay `None` there.
//!
//! A header row mixing both shapes' distinguishing headers, or
//! carrying neither, is layout drift — the shape is never guessed.
//! Course codes (digits + `T`/`L` suffix) and names ride verbatim,
//! including ERP spellings such as `ENVORONMENTAL SCIENCE` — never
//! "corrected". ERP-printed numbers are the truth, stored as printed;
//! computed figures live in `types` under their own names. ASP.NET
//! control ids are matched by `_`-separated segment
//! (`..._lvAttendanceDetails_...`, `..._lnkccode`), never by full
//! generated id. Semester/session come from the selected option of
//! the page's own semester/session combobox when printed (23 Dec
//! 2026 browser check: Attendance Type [Semester checked |
//! Session], semester dropdown selected `III` with `I`/`II` also
//! offered — there is no global term picker); a combobox whose
//! id/name names neither is read as the semester combobox only
//! when its options are the consecutive roman sequence
//! `I, II, III, …`. No explicit `selected` option, a blank/dash
//! selection, or conflicting comboboxes leave the label `None` —
//! never invented, never the first option. Summary
//! geometry beyond label/value cells (Shape B's 5x2 block) is
//! unverified for Shape A, so label/value pairs and a labels-row /
//! values-row block are both read, anchored on the exact labels.
//!
//! Mock fallback: a body carrying the mock marker still takes the
//! mock extraction path (see `parsers::mod` docs) so the mock fixture
//! suite keeps pinning the same contract. NOTE: remove the mock path
//! before shipping — a real ERP body must never be parsed as mock.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    MAX_BODY_BYTES, MAX_ROWS, PageBudget, has_mock_marker, mock_page_attr, mock_page_f32,
    mock_page_u32_required, mock_rows,
};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{AttendanceCourse, AttendanceData, AttendanceSummary, CourseType};

pub const PAGE: &str = "attendance";

/// An attendance percent above 100 cannot be a printed attendance
/// figure (the generic number helper only rejects negative/NaN/inf,
/// since it also serves credits and marks). Accepting it would store
/// a value `AttendanceCourse::percent` already treats as corrupt and
/// the summary has no such display guard, so it is layout drift.
fn checked_percent(value: Option<f32>, field: &str) -> ErpResult<Option<f32>> {
    match value {
        Some(percent) if percent > 100.0 => Err(ErpError::layout(
            PAGE,
            format!("{field} percent above 100: {percent}"),
        )),
        other => Ok(other),
    }
}

/// Semester/session are term identity, not display text: this page is
/// term-scoped, and `TermKey::new` refuses control characters and
/// labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the page under an identity no
/// later fetch may use and pour raw controls into logs via `Debug` —
/// the same reasoning as `MockRow::require_identity` for the course
/// code, and the same check `course_registered` applies to its
/// toggle labels. Absent stays `None` (never invented);
/// present-but-malformed is drift, exactly like a malformed count or
/// percent on this page. The value itself is never echoed in the
/// error.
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

pub fn parse_attendance(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceData> {
    // Mock fallback kept for the fixture suite; remove before ship.
    if has_mock_marker(html) {
        parse_mock_attendance(html, fetched_at_unix)
    } else {
        parse_real_attendance(html, fetched_at_unix)
    }
}

fn parse_mock_attendance(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "attendance", &mut budget)? {
        courses.push(AttendanceCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.require(PAGE, "name")?.to_string(),
            course_type: CourseType::parse(row.require(PAGE, "type")?),
            // The mock shape prints neither Component nor Faculty Name.
            component: None,
            faculty_name: None,
            classes_total: row.u32_field(PAGE, "total")?,
            classes_present: row.u32_field(PAGE, "present")?,
            classes_absent: row.u32_field(PAGE, "absent")?,
            classes_od: Some(row.u32_field(PAGE, "od")?),
            erp_percent: checked_percent(row.opt_f32(PAGE, "percent")?, "course")?,
            // Date-wise history is the course-code popup's grain
            // (`attendance_history` page), not this table's.
            history: Vec::new(),
        });
    }
    Ok(AttendanceData {
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        summary: AttendanceSummary {
            total: mock_page_u32_required(PAGE, html, "summary-total")?,
            present: mock_page_u32_required(PAGE, html, "summary-present")?,
            absent: mock_page_u32_required(PAGE, html, "summary-absent")?,
            od: mock_page_u32_required(PAGE, html, "summary-od")?,
            percent: checked_percent(mock_page_f32(PAGE, html, "summary-percent")?, "summary")?,
        },
        courses,
        fetched_at_unix,
    })
}

// ---------------------------------------------------------------------------
// Real-layout extraction: header-text-anchored HTML table parsing.
//
// A purpose-built table scanner, not a general HTML parser: it only
// materialises `<tr>` rows of `<td>`/`<th>` cell text (comments and
// raw-text elements are skipped, so lookalike markup in a script can
// invent no courses), tracks the innermost enclosing table and
// whether an ancestor id carries the `lvAttendanceDetails` segment,
// and notes `lnkccode` link cells and password inputs (the login
// bounce). Caps mirror the mock path: body size, row count, cell
// count/text — a hostile body fails typed, never allocates unbounded.
// ---------------------------------------------------------------------------

/// Which real shape a subject table is (see module docs). The shape
/// is read off the distinguishing headers themselves; a table mixing
/// both shapes' distinguishing headers, or carrying neither, is
/// drift — never guessed into one shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubjectShape {
    /// Attendance Details tab: Component / Course Type / Faculty
    /// Name / Present / Absent / %, no per-subject OD.
    A,
    /// Student Attendance Details page: Subject Type / Total
    /// Present / Total Absent / Total OD / Total Attendance(%).
    B,
}

impl SubjectShape {
    /// Required columns: internal key, header as the ERP prints it
    /// (for drift messages). Matching is on the normalised header
    /// text, so column order is free.
    fn columns(self) -> &'static [(&'static str, &'static str)] {
        match self {
            SubjectShape::A => &[
                ("code", "Course Code"),
                ("name", "Course Name"),
                ("component", "Component"),
                ("type", "Course Type"),
                ("faculty", "Faculty Name"),
                ("total", "Total Classes"),
                ("present", "Present"),
                ("absent", "Absent"),
                ("percent", "%"),
            ],
            SubjectShape::B => &[
                ("code", "Course Code"),
                ("name", "Course Name"),
                ("type", "Subject Type"),
                ("total", "Total Classes"),
                ("present", "Total Present"),
                ("absent", "Total Absent"),
                ("od", "Total OD"),
                ("percent", "Total Attendance(%)"),
            ],
        }
    }

    fn printed(self, key: &str) -> &'static str {
        self.columns()
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, printed)| *printed)
            .unwrap_or("unknown column")
    }
}

/// One recognised subject-table header: its internal key and, for
/// headers only one shape prints, that shape. `Course Code` /
/// `Course Name` / `Total Classes` are common to both (`None`).
struct SubjectHeader {
    key: &'static str,
    shape: Option<SubjectShape>,
}

/// Exact real headers only — no guessed synonyms. A bare `OD`
/// subject column is recognised as its own key so it can be
/// reported as drift: neither shape prints it (Shape A OD is
/// summary-only, Shape B prints `Total OD`).
fn subject_header(normalised_header: &str) -> Option<SubjectHeader> {
    let (key, shape) = match normalised_header {
        "course code" => ("code", None),
        "course name" => ("name", None),
        "total classes" => ("total", None),
        "component" => ("component", Some(SubjectShape::A)),
        "course type" => ("type", Some(SubjectShape::A)),
        "faculty name" => ("faculty", Some(SubjectShape::A)),
        "present" => ("present", Some(SubjectShape::A)),
        "absent" => ("absent", Some(SubjectShape::A)),
        "%" => ("percent", Some(SubjectShape::A)),
        "subject type" => ("type", Some(SubjectShape::B)),
        "total present" => ("present", Some(SubjectShape::B)),
        "total absent" => ("absent", Some(SubjectShape::B)),
        "total od" => ("od", Some(SubjectShape::B)),
        // Printed without a space in the Shape B subject table, with
        // one in its summary; normalisation folds the space before
        // `(`, so the summary spelling lands here too — but summary
        // labels are read by `summary_key`, never as subject columns
        // outside a candidate header row.
        "total attendance(%)" => ("percent", Some(SubjectShape::B)),
        "od" => ("bare_od", None),
        _ => return None,
    };
    Some(SubjectHeader { key, shape })
}

/// Label/value summary keys, exact printed labels only: both shapes
/// print `Total Classes` / `Present` / `Absent` / `OD`; the percent
/// label is `%` in Shape A and `Total Attendance (%)` in Shape B
/// (normalisation folds the space before `(`). The subject table's
/// `Total Present` / `Total Absent` / `Total OD` spellings are NOT
/// summary labels and are not accepted as aliases.
fn summary_key(normalised_label: &str) -> Option<&'static str> {
    match normalised_label {
        "total classes" => Some("total"),
        "present" => Some("present"),
        "absent" => Some("absent"),
        "od" => Some("od"),
        "%" | "total attendance(%)" => Some("percent"),
        _ => None,
    }
}

/// Header/label comparison form: lowercased, whitespace collapsed,
/// space before `(` folded, one trailing `:` (label style) dropped.
/// Cell text itself is never stored in this form — names and codes
/// ride verbatim.
fn normalise_label(text: &str) -> String {
    let collapsed = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase();
    let folded = collapsed.replace(" (", "(");
    folded
        .strip_suffix(':')
        .unwrap_or(&folded)
        .trim()
        .to_string()
}

struct RealCell {
    text: String,
    /// The cell contains a link (Shape A's course-code cell is a
    /// link; its control id is unverified, unlike Shape B's
    /// `lnkccode`).
    has_link: bool,
    rowspan: usize,
}

struct RealRow {
    cells: Vec<RealCell>,
    /// Innermost enclosing `<table>` (0 = row outside any table).
    table: usize,
    /// An ancestor (or the row/table itself) carries the
    /// `lvAttendanceDetails` id segment.
    in_list_view: bool,
    /// A descendant link id carries the `lnkccode` segment.
    has_code_link: bool,
}

/// One term label as the page's comboboxes print it: absent,
/// one agreed selected value, or conflicting selections
/// (ambiguous — reads as absent, never first-wins).
#[derive(Debug, Clone, PartialEq, Eq)]
enum PrintedLabel {
    Absent,
    Value(String),
    Conflict,
}

impl PrintedLabel {
    fn merge(&mut self, value: String) {
        match self {
            PrintedLabel::Absent => *self = PrintedLabel::Value(value),
            PrintedLabel::Value(existing) if *existing == value => {}
            PrintedLabel::Value(_) => *self = PrintedLabel::Conflict,
            PrintedLabel::Conflict => {}
        }
    }

    fn into_option(self) -> Option<String> {
        match self {
            PrintedLabel::Value(value) => Some(value),
            PrintedLabel::Absent | PrintedLabel::Conflict => None,
        }
    }
}

struct RealScan {
    rows: Vec<RealRow>,
    has_list_view: bool,
    has_password_input: bool,
    /// Selected semester/session combobox values (see module docs).
    semester: PrintedLabel,
    session: PrintedLabel,
}

fn parse_real_attendance(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceData> {
    if html.len() > MAX_BODY_BYTES {
        return Err(ErpError::layout(
            PAGE,
            format!("body exceeds {MAX_BODY_BYTES} byte parser cap"),
        ));
    }
    let scan = scan_table_rows(html)?;

    // The subject header row: a row whose cells name at least half
    // the smaller shape's columns. Half, not all — a table that lost
    // one column must be recognised as this table and reported as
    // drift naming the missing header, not shrugged off as some
    // other table (which would misreport as "no table found").
    // Headers are kept with their shape so the table's shape is read
    // off its distinguishing headers, never assumed.
    let mut candidates: Vec<(usize, Vec<Option<SubjectHeader>>)> = Vec::new();
    for (index, row) in scan.rows.iter().enumerate() {
        let headers: Vec<Option<SubjectHeader>> = row
            .cells
            .iter()
            .map(|cell| subject_header(&normalise_label(&cell.text)))
            .collect();
        let mut distinct: Vec<&str> = headers.iter().flatten().map(|header| header.key).collect();
        distinct.sort_unstable();
        distinct.dedup();
        // A summary row (Total Classes/Present/Absent/OD/% labels)
        // names several subject headers too; requiring Course Code
        // or Course Name keeps it from candidating as the subject
        // table, while a subject table missing one of those two is
        // still recognised and reported by name.
        if distinct.len() >= SubjectShape::B.columns().len() / 2
            && (distinct.contains(&"code") || distinct.contains(&"name"))
        {
            candidates.push((index, headers));
        }
    }
    // Prefer the header inside the ListView when the page carries
    // one; a lookalike table elsewhere (a dashboard widget) must not
    // shadow the real subject table.
    let in_list_view: Vec<_> = candidates
        .iter()
        .filter(|(index, _)| scan.rows.get(*index).is_some_and(|row| row.in_list_view))
        .collect();
    let chosen: Vec<_> = if in_list_view.is_empty() {
        candidates.iter().collect()
    } else {
        in_list_view
    };
    let (header_index, headers) = match chosen.as_slice() {
        [] => {
            // No subject table at all. A password field means the
            // session bounced to the login page — that is
            // SessionExpired (sign in again), not layout drift.
            if scan.has_password_input {
                return Err(ErpError::SessionExpired);
            }
            return Err(ErpError::layout(
                PAGE,
                "no attendance subject table (Course Code/Course Name header row) found",
            ));
        }
        [only] => (only.0, &only.1),
        _ => {
            return Err(ErpError::layout(
                PAGE,
                "more than one attendance subject table header row",
            ));
        }
    };
    if scan.has_list_view
        && !scan
            .rows
            .get(header_index)
            .is_some_and(|row| row.in_list_view)
    {
        return Err(ErpError::layout(
            PAGE,
            "subject table is outside the lvAttendanceDetails ListView",
        ));
    }
    // Shape from the distinguishing headers. Both shapes present is
    // a hybrid neither check saw; neither present cannot be told
    // apart — both are drift, never a guessed shape.
    if headers
        .iter()
        .flatten()
        .any(|header| header.key == "bare_od")
    {
        return Err(ErpError::layout(
            PAGE,
            "subject table has a bare OD column, which neither real shape prints",
        ));
    }
    let has_shape = |shape: SubjectShape| {
        headers
            .iter()
            .flatten()
            .any(|header| header.shape == Some(shape))
    };
    let shape = match (has_shape(SubjectShape::A), has_shape(SubjectShape::B)) {
        (true, false) => SubjectShape::A,
        (false, true) => SubjectShape::B,
        (true, true) => {
            return Err(ErpError::layout(
                PAGE,
                "subject table mixes Shape A and Shape B headers",
            ));
        }
        (false, false) => {
            return Err(ErpError::layout(
                PAGE,
                "subject table carries neither shape's distinguishing headers",
            ));
        }
    };
    // Every column of that shape exactly once. An extra unknown
    // column is tolerated (its cells are skipped by header mapping);
    // a missing or duplicated shape column is drift.
    let header_keys: Vec<Option<&'static str>> = headers
        .iter()
        .map(|header| header.as_ref().map(|header| header.key))
        .collect();
    let mut column_index: Vec<(&'static str, usize)> = Vec::new();
    for (key, printed) in shape.columns() {
        let positions: Vec<usize> = header_keys
            .iter()
            .enumerate()
            .filter(|(_, found)| **found == Some(*key))
            .map(|(position, _)| position)
            .collect();
        match positions.as_slice() {
            [position] => column_index.push((key, *position)),
            [] => {
                return Err(ErpError::layout(
                    PAGE,
                    format!("subject table is missing the {printed} column"),
                ));
            }
            _ => {
                return Err(ErpError::layout(
                    PAGE,
                    format!("subject table repeats the {printed} column"),
                ));
            }
        }
    }
    fn cell_at<'a>(row: &'a RealRow, column_index: &[(&'static str, usize)], key: &str) -> &'a str {
        let position = column_index
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, position)| *position)
            .unwrap_or(usize::MAX);
        row.cells
            .get(position)
            .map(|cell| cell.text.as_str())
            .unwrap_or_default()
    }
    fn cell_has_link(row: &RealRow, column_index: &[(&'static str, usize)], key: &str) -> bool {
        let position = column_index
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, position)| *position)
            .unwrap_or(usize::MAX);
        row.cells.get(position).is_some_and(|cell| cell.has_link)
    }
    // A printed-but-blank Component/Faculty Name cell is "not shown"
    // (`None`), never an invented value; the column itself is
    // required above.
    fn optional_cell(
        row: &RealRow,
        column_index: &[(&'static str, usize)],
        key: &str,
    ) -> Option<String> {
        let text = cell_at(row, column_index, key);
        (!text.is_empty()).then(|| text.to_string())
    }

    let header_row = scan
        .rows
        .get(header_index)
        .ok_or_else(|| ErpError::layout(PAGE, "attendance subject table header row vanished"))?;
    let header_table = header_row.table;
    let header_width = header_row.cells.len();
    if scan
        .rows
        .iter()
        .filter(|row| row.table == header_table)
        .any(|row| row.cells.iter().any(|cell| cell.rowspan != 1))
    {
        return Err(ErpError::layout(
            PAGE,
            "subject table carries a rowspan cell — columns would shift",
        ));
    }
    let mut courses = Vec::new();
    let mut any_code_link = false;
    for row in scan.rows.iter().skip(header_index + 1) {
        if row.table != header_table {
            continue;
        }
        // Blank spacer rows and single-cell rows (the ListView empty
        // template / pager / footnote shape) carry no course; a
        // multi-cell row of the wrong width is a drifted data row.
        // The empty template's spanning cell arrives colspan-expanded
        // (its text in the first position, blank placeholders after),
        // so it is recognised by that shape too: one non-blank cell
        // carrying an exact empty-grid phrase and nothing else. A
        // spanning message that is not that phrase stays a data row
        // and drifts on its blank required cells below.
        let mut non_blank = row.cells.iter().filter(|cell| !cell.text.is_empty());
        let empty_grid = match (non_blank.next(), non_blank.next()) {
            (Some(only), None) => is_empty_grid_text(&only.text),
            _ => false,
        };
        if row.cells.iter().all(|cell| cell.text.is_empty()) || row.cells.len() == 1 || empty_grid {
            continue;
        }
        if row.cells.len() != header_width {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "subject row has {} cells, header has {header_width}",
                    row.cells.len()
                ),
            ));
        }
        // A second header row inside the table is drift, not a
        // course named "Course Name".
        let header_like = row
            .cells
            .iter()
            .filter(|cell| subject_header(&normalise_label(&cell.text)).is_some())
            .count();
        if header_like >= SubjectShape::B.columns().len() / 2 {
            return Err(ErpError::layout(
                PAGE,
                "subject table repeats its header row among the data rows",
            ));
        }
        any_code_link |= row.has_code_link || cell_has_link(row, &column_index, "code");
        let code = required_cell(cell_at(row, &column_index, "code"), "Course Code")?;
        if code.chars().any(char::is_control) {
            // The code keys the popup request and cache path; the
            // value itself is never echoed (mock-path rule).
            return Err(ErpError::layout(
                PAGE,
                "Course Code identity contains control characters",
            ));
        }
        let name = required_cell(cell_at(row, &column_index, "name"), "Course Name")?;
        let course_type =
            required_cell(cell_at(row, &column_index, "type"), shape.printed("type"))?;
        courses.push(AttendanceCourse {
            course_code: code.to_string(),
            course_name: name.to_string(),
            course_type: CourseType::parse(course_type),
            component: optional_cell(row, &column_index, "component"),
            faculty_name: optional_cell(row, &column_index, "faculty"),
            classes_total: real_count(
                cell_at(row, &column_index, "total"),
                shape.printed("total"),
            )?,
            classes_present: real_count(
                cell_at(row, &column_index, "present"),
                shape.printed("present"),
            )?,
            classes_absent: real_count(
                cell_at(row, &column_index, "absent"),
                shape.printed("absent"),
            )?,
            // Shape A prints no per-subject OD: `None`, never zero
            // and never the summary OD distributed across subjects.
            classes_od: match shape {
                SubjectShape::A => None,
                SubjectShape::B => Some(real_count(
                    cell_at(row, &column_index, "od"),
                    shape.printed("od"),
                )?),
            },
            erp_percent: checked_percent(
                real_percent(
                    cell_at(row, &column_index, "percent"),
                    shape.printed("percent"),
                )?,
                "course",
            )?,
            history: Vec::new(),
        });
    }

    if !courses.is_empty() && !any_code_link {
        // Both real shapes render the course code as a link (Shape B
        // the `lnkccode` link inside `lvAttendanceDetails`, Shape A a
        // link cell whose control id is unverified); a
        // header-matching table with no code link at all is a
        // different grid wearing these headers.
        return Err(ErpError::layout(
            PAGE,
            "subject rows carry no course-code link",
        ));
    }

    // Summary block: exact label/value pairs anywhere except the
    // subject table's own header/data rows (its `Present` / `Absent`
    // / `%` headers must never alias summary labels). Shape B is a
    // 5x2 label/value block; Shape A's geometry is unverified, so a
    // row of adjacent label/value pairs and a labels-row followed by
    // a values-row are read too, anchored on the exact labels.
    // Conflicting duplicates are ambiguous (which total is this
    // page's?) — drift, never first-wins; agreeing duplicates fine.
    let mut summary_values: Vec<(&'static str, String)> = Vec::new();
    let mut push_summary = |key: &'static str, value: &str| -> ErpResult<()> {
        match summary_values.iter().find(|(found, _)| *found == key) {
            Some((_, existing)) if existing != value => Err(ErpError::layout(
                PAGE,
                format!("summary block repeats {key} with conflicting values"),
            )),
            Some(_) => Ok(()),
            None => {
                summary_values.push((key, value.to_string()));
                Ok(())
            }
        }
    };
    let mut index = 0;
    while index < scan.rows.len() {
        let Some(row) = scan.rows.get(index) else {
            break;
        };
        index += 1;
        if row.table == header_table && index > header_index {
            continue;
        }
        // Labels-row / values-row block: every cell a summary label,
        // the next row of the same table the values at the same
        // width. Checked before pair scanning so the labels are not
        // read as each other's values.
        let label_keys: Vec<Option<&'static str>> = row
            .cells
            .iter()
            .map(|cell| summary_key(&normalise_label(&cell.text)))
            .collect();
        if row.cells.len() >= 2
            && label_keys.iter().all(Option::is_some)
            && let Some(values) = scan
                .rows
                .get(index)
                .filter(|values| values.table == row.table && values.cells.len() == row.cells.len())
        {
            for (key, value) in label_keys.iter().flatten().zip(&values.cells) {
                push_summary(key, &value.text)?;
            }
            index += 1;
            continue;
        }
        // Adjacent label/value pairs (the 5x2 block is one pair per
        // row; a horizontal block is several pairs in one row). A
        // wide row must carry at least two pairs: one stray summary
        // label inside some other table's header row must not alias
        // its neighbour as a summary value.
        let mut pairs: Vec<(&'static str, &str)> = Vec::new();
        let mut cell = 0;
        while cell + 1 < row.cells.len() {
            let key = row
                .cells
                .get(cell)
                .and_then(|found| summary_key(&normalise_label(&found.text)));
            if let Some(key) = key {
                if let Some(value) = row.cells.get(cell + 1) {
                    pairs.push((key, &value.text));
                }
                cell += 2;
            } else {
                cell += 1;
            }
        }
        if row.cells.len() == 2 || pairs.len() >= 2 {
            for (key, value) in pairs {
                push_summary(key, value)?;
            }
        }
    }
    let summary_raw = |key: &str| -> Option<&str> {
        summary_values
            .iter()
            .find(|(found, _)| *found == key)
            .map(|(_, value)| value.as_str())
    };
    let summary_count = |key: &str, label: &str| -> ErpResult<u32> {
        // Summary counts defaulting to zero when their layout drifted
        // is exactly the silent failure the drift guard prevents.
        let raw = summary_raw(key)
            .ok_or_else(|| ErpError::layout(PAGE, format!("summary block is missing {label}")))?;
        real_count(raw, label)
    };
    // Summary percent label as this shape prints it; the value is
    // the ERP's own, stored verbatim — never recomputed from counts.
    let summary_percent_label = match shape {
        SubjectShape::A => "%",
        SubjectShape::B => "Total Attendance (%)",
    };
    let summary = AttendanceSummary {
        total: summary_count("total", "Total Classes")?,
        present: summary_count("present", "Present")?,
        absent: summary_count("absent", "Absent")?,
        od: summary_count("od", "OD")?,
        percent: checked_percent(
            match summary_raw("percent") {
                None => None,
                Some(raw) => real_percent(raw, summary_percent_label)?,
            },
            "summary",
        )?,
    };

    Ok(AttendanceData {
        // Selected combobox options as printed (see module docs);
        // absent/conflicting stays `None`, never invented.
        semester: checked_term_label("semester combobox", scan.semester.into_option())?,
        session: checked_term_label("session combobox", scan.session.into_option())?,
        summary,
        courses,
        fetched_at_unix,
    })
}

/// The ListView empty-template wording, whole phrase only: a
/// spanning message (`Session expired, login again`) is not an
/// empty subject table and must drift, never parse as zero courses.
fn is_empty_grid_text(text: &str) -> bool {
    matches!(
        normalise_label(text).as_str(),
        "no records found"
            | "no record found"
            | "no records to display"
            | "no record to display"
            | "no records"
            | "no data found"
            | "no data"
    )
}

fn required_cell<'a>(text: &'a str, column: &str) -> ErpResult<&'a str> {
    if text.is_empty() {
        Err(ErpError::layout(
            PAGE,
            format!("subject row has a blank {column} cell"),
        ))
    } else {
        Ok(text)
    }
}

/// A count cell as the ERP prints it: plain decimal digits only
/// (same shape rule as the mock path — `+40`, `4.0`, `1,000` are a
/// drifted column, not a count). The raw value is not echoed.
fn real_count(raw: &str, column: &str) -> ErpResult<u32> {
    let text = raw.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(ErpError::layout(
            PAGE,
            format!("{column} cell is not a count"),
        ));
    }
    text.parse()
        .map_err(|_| ErpError::layout(PAGE, format!("{column} cell is not a count")))
}

/// A percent cell: blank or a dash placeholder is `None` (the ERP
/// didn't show it — never zero); one trailing `%` is print dressing
/// and stripped; the rest must be a plain decimal (`85`, `85.0`,
/// `.5`) — exponent/sign shapes are a drifted column.
fn real_percent(raw: &str, column: &str) -> ErpResult<Option<f32>> {
    let text = raw.trim();
    if text.is_empty() || matches!(text, "-" | "--") {
        return Ok(None);
    }
    let digits = text.strip_suffix('%').unwrap_or(text).trim();
    if !is_plain_decimal(digits) {
        return Err(ErpError::layout(
            PAGE,
            format!("{column} cell is not a percent"),
        ));
    }
    digits
        .parse::<f32>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
        .map(|value| Some(if value == 0.0 { 0.0 } else { value }))
        .ok_or_else(|| ErpError::layout(PAGE, format!("{column} cell is not a percent")))
}

fn is_plain_decimal(text: &str) -> bool {
    let (int_part, frac_part) = match text.split_once('.') {
        Some((int_part, frac_part)) => (int_part, Some(frac_part)),
        None => (text, None),
    };
    let digits_only = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    match frac_part {
        None => !int_part.is_empty() && digits_only(int_part),
        Some(frac_part) => {
            digits_only(int_part)
                && digits_only(frac_part)
                && !(int_part.is_empty() && frac_part.is_empty())
        }
    }
}

/// Most cells materialised on one row (the subject table prints 8).
const MAX_CELLS_PER_ROW: usize = 64;
/// Longest cell text retained; a course name is far below this.
const MAX_CELL_BYTES: usize = 64 * 1024;

struct RowBuilder {
    cells: Vec<RealCell>,
    table: usize,
    in_list_view: bool,
    has_code_link: bool,
}

struct CellBuilder {
    text: String,
    /// Depth of the row stack this cell belongs to (nested tables
    /// inside a cell push their own rows above it).
    row_depth: usize,
    has_link: bool,
    colspan: usize,
    rowspan: usize,
}

/// ASP.NET generated ids join naming containers with `_` (client id)
/// or `$` (unique id): match the control's own segment, so
/// `ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl0_lnkccode`
/// matches both `lvAttendanceDetails` and `lnkccode` whatever prefix
/// the master page adds.
fn id_has_segment(id: &str, segment: &str) -> bool {
    id.split(['_', '$'])
        .any(|part| part.eq_ignore_ascii_case(segment))
}

/// One attribute's value from a tag's attribute text. Names match
/// ASCII-case-insensitively; values may be double-quoted,
/// single-quoted or unquoted. Only `id`/`type` are ever read.
fn attr_value<'a>(attrs: &'a str, wanted: &str) -> Option<&'a str> {
    let bytes = attrs.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace() || *byte == b'/')
        {
            index += 1;
        }
        if index >= bytes.len() {
            break;
        }
        let name_start = index;
        while bytes
            .get(index)
            .is_some_and(|byte| !byte.is_ascii_whitespace() && *byte != b'=' && *byte != b'/')
        {
            index += 1;
        }
        let name = attrs.get(name_start..index).unwrap_or_default();
        while bytes
            .get(index)
            .is_some_and(|byte| byte.is_ascii_whitespace())
        {
            index += 1;
        }
        let mut value: Option<&str> = None;
        if bytes.get(index) == Some(&b'=') {
            index += 1;
            while bytes
                .get(index)
                .is_some_and(|byte| byte.is_ascii_whitespace())
            {
                index += 1;
            }
            match bytes.get(index) {
                Some(quote @ (b'"' | b'\'')) => {
                    let start = index + 1;
                    let tail = attrs.get(start..).unwrap_or_default();
                    let end = tail.find(*quote as char).unwrap_or(tail.len());
                    value = tail.get(..end);
                    index = start + end + 1;
                }
                Some(_) => {
                    let start = index;
                    while bytes
                        .get(index)
                        .is_some_and(|byte| !byte.is_ascii_whitespace())
                    {
                        index += 1;
                    }
                    value = attrs.get(start..index);
                }
                None => value = Some(""),
            }
        }
        if name.eq_ignore_ascii_case(wanted) {
            // Present without a value (`hidden`) is still present.
            return Some(value.unwrap_or_default());
        }
    }
    None
}

/// Offset of the `>` closing the tag starting at `from`, skipping
/// `>` inside quoted attribute values; `None` when it never closes.
fn tag_close(html: &str, from: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    for (offset, byte) in html.get(from..)?.bytes().enumerate() {
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if matches!(byte, b'"' | b'\'') => quote = Some(byte),
            None if byte == b'>' => return Some(from + offset),
            None => {}
        }
    }
    None
}

/// Case-insensitive search for an ASCII needle (raw-text close tags).
fn find_ascii_ci(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || bytes.len() < needle.len() {
        return None;
    }
    (from..=bytes.len() - needle.len()).find(|&index| {
        bytes
            .get(index..index + needle.len())
            .is_some_and(|window| window.eq_ignore_ascii_case(needle))
    })
}

/// Entity decoding for cell text: the named set ASP.NET emits plus
/// numeric references. Unknown entities ride verbatim; each entity
/// decodes exactly once (`&amp;lt;` stays the literal `&lt;`).
fn decode_cell_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    const NAMED: [(&str, char); 7] = [
        ("&lt;", '<'),
        ("&gt;", '>'),
        ("&quot;", '"'),
        ("&apos;", '\''),
        ("&#39;", '\''),
        ("&nbsp;", ' '),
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
        } else if let Some(numeric) = tail.strip_prefix("&#") {
            let (digits, radix) = match numeric.strip_prefix(['x', 'X']) {
                Some(hex) => (hex, 16),
                None => (numeric, 10),
            };
            let end = digits
                .find(|ch: char| !ch.is_ascii_alphanumeric())
                .unwrap_or(digits.len());
            let decoded = digits
                .get(..end)
                .filter(|part| {
                    !part.is_empty() && digits.get(end..).is_some_and(|t| t.starts_with(';'))
                })
                .and_then(|part| u32::from_str_radix(part, radix).ok())
                .and_then(char::from_u32);
            match decoded {
                Some(ch) => {
                    out.push(ch);
                    rest = digits.get(end + 1..).unwrap_or_default();
                }
                None => {
                    out.push('&');
                    rest = tail.get(1..).unwrap_or_default();
                }
            }
        } else {
            out.push('&');
            rest = tail.get(1..).unwrap_or_default();
        }
    }
    out.push_str(rest);
    out
}

/// Rendered cell text: entities decoded, whitespace runs collapsed
/// (HTML rendering), trimmed. Everything else — spelling, case,
/// punctuation — verbatim.
fn cell_text(raw: &str) -> String {
    decode_cell_entities(raw)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn finish_cell(
    cells: &mut Vec<CellBuilder>,
    rows: &mut Vec<RowBuilder>,
    tables: &[usize],
    in_list_view: bool,
) -> ErpResult<()> {
    let Some(cell) = cells.pop() else {
        return Ok(());
    };
    if rows.is_empty() {
        rows.push(RowBuilder {
            cells: Vec::new(),
            table: tables.last().copied().unwrap_or(0),
            in_list_view,
            has_code_link: false,
        });
    }
    let Some(row) = rows.last_mut() else {
        return Err(ErpError::layout(PAGE, "table cell outside any row"));
    };
    if row.cells.len() + cell.colspan > MAX_CELLS_PER_ROW {
        return Err(ErpError::layout(
            PAGE,
            format!("table row exceeds {MAX_CELLS_PER_ROW} cells — refusing unbounded parse"),
        ));
    }
    row.cells.push(RealCell {
        text: cell_text(&cell.text),
        has_link: cell.has_link,
        rowspan: cell.rowspan,
    });
    // Colspan placeholders keep later cells at their header index;
    // the spanned value itself is never copied across columns.
    for _ in 1..cell.colspan {
        row.cells.push(RealCell {
            text: String::new(),
            has_link: false,
            rowspan: 1,
        });
    }
    Ok(())
}

fn finish_row(
    scan_rows: &mut Vec<RealRow>,
    cells: &mut Vec<CellBuilder>,
    rows: &mut Vec<RowBuilder>,
    tables: &[usize],
    in_list_view: bool,
) -> ErpResult<()> {
    // Close any cells this row still has open (unclosed <td> is
    // legal HTML and ASP.NET templates rely on it rarely).
    while cells
        .last()
        .is_some_and(|cell| cell.row_depth == rows.len())
    {
        finish_cell(cells, rows, tables, in_list_view)?;
    }
    let Some(row) = rows.pop() else {
        return Ok(());
    };
    if !row.cells.is_empty() {
        scan_rows.push(RealRow {
            cells: row.cells,
            table: row.table,
            in_list_view: row.in_list_view,
            has_code_link: row.has_code_link,
        });
    }
    Ok(())
}

/// One span attribute: absent/malformed colspan is 1 (width checks
/// catch drift); a malformed rowspan reads as spanned, never 1.
fn span_attr(attrs: &str, wanted: &str) -> usize {
    match attr_value(attrs, wanted) {
        None => 1,
        Some(raw) => {
            let text = decode_cell_entities(raw);
            let text = text.trim();
            if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
                text.parse::<usize>()
                    .unwrap_or(usize::MAX)
                    .clamp(1, MAX_CELLS_PER_ROW)
            } else if wanted == "rowspan" {
                usize::MAX
            } else {
                1
            }
        }
    }
}

/// `hidden` attribute, inline `display:none`/`visibility:hidden`,
/// or a hiding utility class.
fn is_hidden_attrs(attrs: &str) -> bool {
    if attr_value(attrs, "hidden").is_some() {
        return true;
    }
    if let Some(style) = attr_value(attrs, "style") {
        let compact: String = decode_cell_entities(style)
            .chars()
            .filter(|c| !c.is_whitespace())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if compact.contains("display:none") || compact.contains("visibility:hidden") {
            return true;
        }
    }
    attr_value(attrs, "class").is_some_and(|class| {
        decode_cell_entities(class).split_whitespace().any(|token| {
            matches!(
                token.to_ascii_lowercase().as_str(),
                "d-none" | "sr-only" | "visually-hidden" | "hidden"
            )
        })
    })
}

/// One visible combobox's contribution to the page's term labels
/// (see module docs). The combobox is the semester/session one
/// when its `id`/`name` says so; a combobox naming neither counts
/// as the semester one only when its options are the consecutive
/// roman sequence from `I` (the real dropdown offers `I`/`II`
/// beside the selected `III`). Only an explicit `selected`
/// option counts — the browser's first-option default is not a
/// print — and a blank/dash selection is absent.
fn read_term_combobox(attrs: &str, inner: &str, scan: &mut RealScan) {
    // Options: (display text, value attribute, explicitly selected).
    let mut options: Vec<(String, Option<String>, bool)> = Vec::new();
    let mut from = 0;
    while options.len() < 128 {
        let Some(open) = find_ascii_ci(inner, "<option", from) else {
            break;
        };
        // `<optionx>` is not an option.
        let after_name = open + "<option".len();
        if inner
            .as_bytes()
            .get(after_name)
            .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            from = after_name;
            continue;
        }
        let Some(close) = tag_close(inner, open) else {
            break;
        };
        let option_attrs = inner.get(after_name..close).unwrap_or_default();
        let text_start = close + 1;
        let text_end = inner
            .get(text_start..)
            .and_then(|tail| tail.find('<'))
            .map_or(inner.len(), |rel| text_start + rel);
        let text = cell_text(inner.get(text_start..text_end).unwrap_or_default());
        let value = attr_value(option_attrs, "value").map(cell_text);
        let selected = attr_value(option_attrs, "selected").is_some();
        options.push((text, value, selected));
        from = text_end;
    }
    if options.is_empty() {
        return;
    }
    let identity = format!(
        "{} {}",
        decode_cell_entities(attr_value(attrs, "id").unwrap_or_default()),
        decode_cell_entities(attr_value(attrs, "name").unwrap_or_default())
    )
    .to_ascii_lowercase();
    let names_semester = identity.contains("semester");
    let names_session = identity.contains("session");
    // Display text is what the student sees selected; the value
    // attribute is the fallback when the text is blank.
    let display = |option: &(String, Option<String>, bool)| -> String {
        if option.0.is_empty() {
            option.1.clone().unwrap_or_default()
        } else {
            option.0.clone()
        }
    };
    let roman_sequence = options.len() >= 2
        && options.iter().enumerate().all(|(index, option)| {
            const ROMAN: [&str; 12] = [
                "I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X", "XI", "XII",
            ];
            ROMAN
                .get(index)
                .is_some_and(|want| display(option).eq_ignore_ascii_case(want))
        });
    let target = match (names_semester, names_session) {
        (true, false) => &mut scan.semester,
        (false, true) => &mut scan.session,
        (false, false) if roman_sequence => &mut scan.semester,
        // Names both (ambiguous control) or neither without the
        // roman shape: not a term combobox this page verified.
        _ => return,
    };
    for option in options.iter().filter(|option| option.2) {
        let value = display(option);
        let value = value.trim().to_string();
        // Blank, dash and placeholder (`-- Select Semester --`)
        // selections print no term label.
        let placeholder = value
            .to_ascii_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == "select");
        if !value.is_empty() && !matches!(value.as_str(), "-" | "–" | "—") && !placeholder {
            target.merge(value);
        }
    }
}

fn scan_table_rows(html: &str) -> ErpResult<RealScan> {
    const RAW_TEXT: [&str; 11] = [
        "script", "style", "textarea", "title", "template", "noscript", "select", "xmp", "iframe",
        "noembed", "noframes",
    ];
    const VOID: [&str; 10] = [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
    ];
    let bytes = html.as_bytes();
    let mut scan = RealScan {
        rows: Vec::new(),
        has_list_view: false,
        has_password_input: false,
        semester: PrintedLabel::Absent,
        session: PrintedLabel::Absent,
    };
    // Open elements: (tag name, carries the lvAttendanceDetails
    // segment, hidden). Hidden content is not printed content.
    let mut stack: Vec<(String, bool, bool)> = Vec::new();
    let mut hidden_depth = 0usize;
    let mut tables: Vec<usize> = Vec::new();
    let mut next_table = 1usize;
    let mut rows: Vec<RowBuilder> = Vec::new();
    let mut cells: Vec<CellBuilder> = Vec::new();
    let mut index = 0usize;

    let in_list_view = |stack: &[(String, bool, bool)]| stack.iter().any(|(_, lv, _)| *lv);

    while index < bytes.len() {
        let Some(lt) = html.get(index..).and_then(|tail| tail.find('<')) else {
            break;
        };
        let lt = index + lt;
        // Text before the tag belongs to the open cell, if any.
        if hidden_depth == 0
            && let Some(cell) = cells.last_mut()
        {
            let text = html.get(index..lt).unwrap_or_default();
            if cell.text.len() + text.len() > MAX_CELL_BYTES {
                return Err(ErpError::layout(
                    PAGE,
                    format!("table cell exceeds {MAX_CELL_BYTES} byte parser cap"),
                ));
            }
            cell.text.push_str(text);
        }
        let tail = html.get(lt..).unwrap_or_default();
        if tail.starts_with("<!--") {
            // Comment content is text, never markup; an unterminated
            // comment swallows the rest, exactly as in HTML.
            match tail.get(4..).and_then(|rest| rest.find("-->")) {
                Some(end) => {
                    index = lt + 4 + end + 3;
                    continue;
                }
                None => break,
            }
        }
        if tail.starts_with("<!") || tail.starts_with("<?") {
            match tail.find('>') {
                Some(end) => {
                    index = lt + end + 1;
                    continue;
                }
                None => break,
            }
        }
        let mut name_start = lt + 1;
        let closing = bytes.get(name_start) == Some(&b'/');
        if closing {
            name_start += 1;
        }
        if !bytes
            .get(name_start)
            .is_some_and(|byte| byte.is_ascii_alphabetic())
        {
            // A stray `<` in text, not a tag.
            if hidden_depth == 0
                && let Some(cell) = cells.last_mut()
            {
                cell.text.push('<');
            }
            index = lt + 1;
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
        let Some(close) = tag_close(html, name_end) else {
            return Err(ErpError::layout(PAGE, "unterminated tag in page body"));
        };
        let attrs = html.get(name_end..close).unwrap_or_default();
        let self_closing = attrs.trim_end().ends_with('/');
        index = close + 1;

        if closing {
            let was_hidden = hidden_depth > 0;
            if let Some(position) = stack.iter().rposition(|(tag, _, _)| *tag == name) {
                hidden_depth -= stack
                    .get(position..)
                    .unwrap_or_default()
                    .iter()
                    .filter(|(_, _, hidden)| *hidden)
                    .count();
                stack.truncate(position);
            }
            if was_hidden {
                continue;
            }
            match name.as_str() {
                "td" | "th" => {
                    if cells
                        .last()
                        .is_some_and(|cell| cell.row_depth == rows.len())
                    {
                        finish_cell(&mut cells, &mut rows, &tables, in_list_view(&stack))?;
                    }
                }
                "tr" => finish_row(
                    &mut scan.rows,
                    &mut cells,
                    &mut rows,
                    &tables,
                    in_list_view(&stack),
                )?,
                "table" => {
                    // Close rows of this table still open, then leave it.
                    let table = tables.last().copied().unwrap_or(0);
                    while rows.last().is_some_and(|row| row.table == table) {
                        finish_row(
                            &mut scan.rows,
                            &mut cells,
                            &mut rows,
                            &tables,
                            in_list_view(&stack),
                        )?;
                    }
                    tables.pop();
                }
                _ => {}
            }
            continue;
        }

        // Hidden element/ancestor: nothing inside is printed, so
        // no table, row, link or ListView anchor is read from it.
        let self_hidden = is_hidden_attrs(attrs);
        if hidden_depth > 0 || self_hidden {
            // Raw-text content still has to be skipped whole, or
            // its text would be read once the hidden element ends.
            // Raw-text tags are never pushed, so handle them before
            // `name` is moved onto the stack below.
            if RAW_TEXT.contains(&name.as_str()) {
                if !self_closing {
                    let needle = format!("</{name}");
                    match find_ascii_ci(html, &needle, index) {
                        Some(end) => {
                            index = tag_close(html, end).map_or(bytes.len(), |close| close + 1);
                        }
                        None => break,
                    }
                }
                continue;
            }
            if !self_closing && !VOID.contains(&name.as_str()) {
                if stack.len() >= 512 {
                    return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
                }
                stack.push((name, false, self_hidden));
                if self_hidden {
                    hidden_depth += 1;
                }
            }
            continue;
        }
        let id = decode_cell_entities(attr_value(attrs, "id").unwrap_or_default());
        let carries_list_view = id_has_segment(&id, "lvAttendanceDetails");
        if carries_list_view {
            scan.has_list_view = true;
        }
        if id_has_segment(&id, "lnkccode")
            && let Some(row) = rows.last_mut()
        {
            row.has_code_link = true;
        }
        if name == "a"
            && let Some(cell) = cells.last_mut()
        {
            cell.has_link = true;
        }

        if RAW_TEXT.contains(&name.as_str()) && !self_closing {
            // Raw-text content is text until its close tag: a fake
            // table inside a script invents no courses. A visible
            // combobox is the one raw-text element read before it
            // is skipped: its selected option is the page's printed
            // semester/session (module docs). Hidden comboboxes
            // never reach here — the hidden branch above skips
            // them whole.
            let needle = format!("</{name}");
            match find_ascii_ci(html, &needle, index) {
                Some(end) => {
                    if name == "select" {
                        read_term_combobox(
                            attrs,
                            html.get(index..end).unwrap_or_default(),
                            &mut scan,
                        );
                    }
                    index = tag_close(html, end).map_or(bytes.len(), |close| close + 1);
                }
                None => break,
            }
            continue;
        }

        match name.as_str() {
            "input" => {
                if attr_value(attrs, "type").is_some_and(|kind| {
                    decode_cell_entities(kind)
                        .trim()
                        .eq_ignore_ascii_case("password")
                }) {
                    scan.has_password_input = true;
                }
            }
            "br" => {
                if let Some(cell) = cells.last_mut() {
                    cell.text.push(' ');
                }
            }
            "table" => {
                tables.push(next_table);
                next_table += 1;
            }
            "tr" => {
                if scan.rows.len() + rows.len() >= MAX_ROWS {
                    return Err(ErpError::layout(
                        PAGE,
                        format!("more than {MAX_ROWS} rows on one page — refusing unbounded parse"),
                    ));
                }
                rows.push(RowBuilder {
                    cells: Vec::new(),
                    table: tables.last().copied().unwrap_or(0),
                    in_list_view: carries_list_view || in_list_view(&stack),
                    has_code_link: false,
                });
            }
            "td" | "th" => {
                // A new cell implicitly closes the previous one.
                if cells
                    .last()
                    .is_some_and(|cell| cell.row_depth == rows.len())
                {
                    finish_cell(&mut cells, &mut rows, &tables, in_list_view(&stack))?;
                }
                if rows.is_empty() {
                    rows.push(RowBuilder {
                        cells: Vec::new(),
                        table: tables.last().copied().unwrap_or(0),
                        in_list_view: in_list_view(&stack),
                        has_code_link: false,
                    });
                }
                cells.push(CellBuilder {
                    text: String::new(),
                    row_depth: rows.len(),
                    has_link: false,
                    colspan: span_attr(attrs, "colspan"),
                    rowspan: span_attr(attrs, "rowspan"),
                });
            }
            _ => {}
        }
        if !self_closing && !VOID.contains(&name.as_str()) {
            if stack.len() >= 512 {
                return Err(ErpError::layout(PAGE, "element nesting exceeds parser cap"));
            }
            stack.push((name, carries_list_view, false));
        }
    }
    // EOF: close whatever is still open (truncated-but-readable tail
    // rows still have to pass every column/count check downstream).
    while !rows.is_empty() {
        finish_row(
            &mut scan.rows,
            &mut cells,
            &mut rows,
            &tables,
            in_list_view(&stack),
        )?;
    }
    Ok(scan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(course_percent: &str, summary_percent: &str) -> String {
        format!(
            "<!-- MOCK FIXTURE --><body data-mock-summary-total=\"40\" \
             data-mock-summary-present=\"40\" data-mock-summary-absent=\"0\" \
             data-mock-summary-od=\"0\" data-mock-summary-percent=\"{summary_percent}\">\
             <tr data-mock-row=\"attendance\" data-code=\"MOCK301\" data-name=\"Mock\" \
             data-type=\"Theory\" data-total=\"40\" data-present=\"40\" data-absent=\"0\" \
             data-od=\"0\" data-percent=\"{course_percent}\"></tr></body>"
        )
    }

    #[test]
    fn percent_above_100_is_drift() {
        assert!(parse_attendance(&page("100", "100"), 0).is_ok());
        assert!(parse_attendance(&page("100.01", "100"), 0).is_err());
        assert!(parse_attendance(&page("100", "999"), 0).is_err());
    }
}
