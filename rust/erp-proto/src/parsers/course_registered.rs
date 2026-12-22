//! Course Registered tab parser. Recon-verified columns: Code, Name,
//! Credits, Audit/Honor/Backlog flags, Type, Session, Semester, plus a
//! Registration Slip affordance. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_page_bool, mock_rows};
use crate::types::{CourseRegisteredData, CourseType, RegisteredCourse};

pub const PAGE: &str = "course_registered";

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
            session: row.opt_string("session"),
            semester: row.opt_string("semester"),
        });
    }
    Ok(CourseRegisteredData {
        session: mock_page_attr(html, "session"),
        semester: mock_page_attr(html, "semester"),
        courses,
        registration_slip_available: mock_page_bool(PAGE, html, "registration-slip")?,
        fetched_at_unix,
    })
}
