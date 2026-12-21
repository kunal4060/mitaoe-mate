//! Placement Scheduled parser (dashboard widget). Recon-verified
//! columns: Company, Date, Salary, Eligibility, Degree&Branch. Salary
//! stays verbatim text. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{PlacementData, PlacementDrive};

pub const PAGE: &str = "placement";

pub fn parse_placement(html: &str, fetched_at_unix: u64) -> ErpResult<PlacementData> {
    let mut budget = PageBudget::new();
    Ok(PlacementData {
        drives: parse_placement_rows(PAGE, html, "placement-drive", &mut budget)?,
        fetched_at_unix,
    })
}

/// Placement rows of one mock kind (shared with the dashboard widget).
pub(crate) fn parse_placement_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<PlacementDrive>> {
    let mut drives = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        drives.push(PlacementDrive {
            company: row.require(page, "company")?.to_string(),
            date: row.opt_string("date"),
            salary: row.opt_string("salary"),
            eligibility: row.opt_string("eligibility"),
            degree_branch: row.opt_string("degree-branch"),
        });
    }
    Ok(drives)
}
