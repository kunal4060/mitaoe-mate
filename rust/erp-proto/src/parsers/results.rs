//! Result Details tab parser. The tab was empty in the recon session, so
//! the SGPA/grade schema is **unverified** and this shape is provisional;
//! an empty result is a legitimate current state. Mock extraction: see
//! `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_page_f32, mock_rows};
use crate::types::{ResultCourse, ResultData};

pub const PAGE: &str = "results";

pub fn parse_results(html: &str, fetched_at_unix: u64) -> ErpResult<ResultData> {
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
        fetched_at_unix,
    })
}
