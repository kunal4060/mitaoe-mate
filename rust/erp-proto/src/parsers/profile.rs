//! Student profile parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::StudentProfile;

pub const PAGE: &str = "profile";

pub fn parse_profile(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    let _ = mock_rows(PAGE, html, "profile")?; // validates recognised layout
    let name = mock_page_attr(html, "name")
        .ok_or_else(|| ErpError::layout(PAGE, "profile missing data-mock-name"))?;
    Ok(StudentProfile {
        name,
        prn: mock_page_attr(html, "prn"),
        programme: mock_page_attr(html, "programme"),
        branch: mock_page_attr(html, "branch"),
        semester: mock_page_attr(html, "semester"),
        division: mock_page_attr(html, "division"),
        batch: mock_page_attr(html, "batch"),
        email: mock_page_attr(html, "email"),
        phone: mock_page_attr(html, "phone"),
        mentor: mock_page_attr(html, "mentor"),
        fetched_at_unix,
    })
}
