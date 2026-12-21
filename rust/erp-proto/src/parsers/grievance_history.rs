//! Grievance Redressal history parser (Administration menu, read side;
//! filing a grievance is a write action). Form+history exist
//! (recon-verified); columns unverified, so generic rows with status
//! lifted out. Mock extraction: see `parsers::mod` docs.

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
