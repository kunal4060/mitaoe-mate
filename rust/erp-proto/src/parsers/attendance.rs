//! Attendance Details tab parser. Recon-verified columns: Code, Name,
//! Type (Theory/Lab), Total, Present, Absent, OD, %; summary boxes
//! Total/Present/Absent/OD/%; semester/session toggle. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    PageBudget, mock_page_attr, mock_page_f32, mock_page_u32_required, mock_rows,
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
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "attendance", &mut budget)? {
        courses.push(AttendanceCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.require(PAGE, "name")?.to_string(),
            course_type: CourseType::parse(row.require(PAGE, "type")?),
            classes_total: row.u32_field(PAGE, "total")?,
            classes_present: row.u32_field(PAGE, "present")?,
            classes_absent: row.u32_field(PAGE, "absent")?,
            classes_od: row.u32_field(PAGE, "od")?,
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
