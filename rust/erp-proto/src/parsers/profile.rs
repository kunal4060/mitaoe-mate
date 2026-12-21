//! Student Information parser (Academic menu). Identity fields are typed;
//! anything else the ERP shows rides in `extra` verbatim until verified.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, parse_fields, require_mock_marker};
use crate::types::StudentProfile;

pub const PAGE: &str = "profile";

pub fn parse_profile(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    require_mock_marker(PAGE, html)?;
    let name = mock_page_attr(html, "name")
        .ok_or_else(|| ErpError::layout(PAGE, "profile missing data-mock-name"))?;
    let mut budget = PageBudget::new();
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
        extra: parse_fields(PAGE, mock_page_attr(html, "fields").as_deref(), &mut budget)?,
        fetched_at_unix,
    })
}
