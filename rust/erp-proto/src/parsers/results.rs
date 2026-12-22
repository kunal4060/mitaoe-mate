//! Result Details tab parser. The tab was empty in the recon session, so
//! the SGPA/grade schema is **unverified** and this shape is provisional;
//! an empty result is a legitimate current state. Mock extraction: see
//! `parsers::mod` docs.
//!
//! Contract pinned by `tests/parser_results.rs` (must survive the
//! real-layout rewrite): provisional fields are carried verbatim —
//! grade text and course code/name are never normalised and no
//! SGPA/CGPA/credit scale is assumed or capped; an absent/blank
//! optional is `None`, never `0`, while a printed `0` stays
//! `Some(0.0)`; SGPA/CGPA are ERP-printed only, never derived from
//! the course rows or from each other; a present-but-non-plain number
//! is a loud layout error, never coerced to `None`/`0`; the course
//! code is a required, control-free identity, and one drifted row
//! fails the whole page rather than publishing a partial result.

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
