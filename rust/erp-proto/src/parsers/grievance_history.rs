//! Grievance Redressal history parser (Administration menu, read side;
//! filing a grievance is a write action, never parsed or submitted
//! here). Form+history exist (recon-verified); columns unverified
//! beyond status, so generic rows with status lifted out — a row
//! without a (unambiguous, non-blank) `Status` field gets
//! `status: None`, never an invented one, and every field stays in
//! `fields` verbatim. An empty history on a recognised page (form
//! only, nothing filed yet) is legitimate and parses to an empty
//! list; an unrecognised layout or a fieldless/blank row is a layout
//! error, never a silent empty. Mock extraction: see `parsers::mod`
//! docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_record_rows};
use crate::types::GrievanceData;

pub const PAGE: &str = "grievance_history";

pub fn parse_grievance_history(html: &str, fetched_at_unix: u64) -> ErpResult<GrievanceData> {
    let mut budget = PageBudget::new();
    Ok(GrievanceData {
        history: mock_record_rows(PAGE, html, "grievance-row", &mut budget)?,
        fetched_at_unix,
    })
}
