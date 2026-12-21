//! Results page parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{ResultCourse, ResultData};

pub const PAGE: &str = "results";

pub fn parse_results(html: &str, fetched_at_unix: u64) -> ErpResult<ResultData> {
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "results")? {
        courses.push(ResultCourse {
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            credits: row.opt_f32(PAGE, "credits")?,
            grade: row.opt_string("grade"),
            grade_points: row.opt_f32(PAGE, "points")?,
            total_marks: row.opt_f32(PAGE, "total")?,
        });
    }
    // SGPA/CGPA ride on the mock page element; parse strictly when present.
    let sgpa = parse_page_f32(html, "sgpa")?;
    let cgpa = parse_page_f32(html, "cgpa")?;
    Ok(ResultData {
        semester: mock_page_attr(html, "semester"),
        courses,
        sgpa,
        cgpa,
        fetched_at_unix,
    })
}

fn parse_page_f32(html: &str, key: &str) -> ErpResult<Option<f32>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(raw) => raw
            .trim()
            .parse::<f32>()
            .map(Some)
            .map_err(|_| crate::ErpError::layout(PAGE, format!("{key} is not a number: {raw:?}"))),
    }
}
