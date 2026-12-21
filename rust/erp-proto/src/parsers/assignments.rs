//! Assignments count parser (dashboard widget). Recon verified a count
//! only; the detail behind it is unverified, so this page carries the
//! count and nothing invented. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_u32, require_mock_marker};
use crate::types::AssignmentsData;

pub const PAGE: &str = "assignments";

pub fn parse_assignments(html: &str, fetched_at_unix: u64) -> ErpResult<AssignmentsData> {
    require_mock_marker(PAGE, html)?;
    Ok(AssignmentsData {
        count: mock_page_u32(PAGE, html, "assignments-count")?,
        fetched_at_unix,
    })
}
