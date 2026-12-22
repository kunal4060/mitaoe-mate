//! Course Registered tab parser. Recon-verified columns: Code, Name,
//! Credits, Audit/Honor/Backlog flags, Type, Session, Semester, plus a
//! Registration Slip affordance. Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_page_bool, mock_rows};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{CourseRegisteredData, CourseType, RegisteredCourse};

pub const PAGE: &str = "course_registered";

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

pub fn parse_course_registered(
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
