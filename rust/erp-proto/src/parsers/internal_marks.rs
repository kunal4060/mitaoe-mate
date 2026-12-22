//! Internal Marks tab parser: the course table. Component-wise marks are
//! the row popup's grain (`internal_marks_detail` page). No assessment
//! scheme/maxima are assumed. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_rows};
use crate::types::{InternalMarksCourse, InternalMarksData};

pub const PAGE: &str = "internal_marks";

pub fn parse_internal_marks(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "internal-marks-course", &mut budget)? {
        courses.push(InternalMarksCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            components: Vec::new(),
        });
    }
    Ok(InternalMarksData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        courses,
        fetched_at_unix,
    })
}
