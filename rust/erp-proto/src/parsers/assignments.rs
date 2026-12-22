//! Assignments count parser (dashboard widget). Recon verified a count
//! only; the detail behind it is unverified, so this page carries the
//! count and nothing invented. Mock extraction: see `parsers::mod` docs.
//!
//! Count contract: a printed `0` is real data, while an absent, blank
//! or conflicting count is unknown (`None`, legitimately empty) —
//! never silently zeroed and never first-wins, so the cache guard
//! decides what renders. A single printed count that is not a plain
//! decimal count (sign, decimal point, exponent, grouping, control
//! characters, overflow) is layout drift, and a body without the
//! recognised layout marker is a failure, not an empty page. The
//! dashboard widget reads the same attribute through the same
//! helper, so the two payloads cannot disagree on the count.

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
