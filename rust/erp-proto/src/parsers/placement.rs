//! Placement Scheduled parser (dashboard widget). Recon-verified
//! columns: Company, Date, Salary, Eligibility, Degree&Branch. Mock
//! extraction: see `parsers::mod` docs.
//!
//! Contract (pinned in `tests/parser_placement.rs`): company is the
//! drive's identity, so a missing/blank company is layout drift, not
//! a blank card; date, salary, eligibility and degree&branch are
//! optional and stay `None` when the ERP prints nothing (never an
//! invented value). Salary is verbatim text — never coerced to a
//! number/paise — so shapes like `6,5 LPA`, `6.5-8.5 LPA` or an
//! Indian-grouped rupee figure survive exactly as printed (outer
//! padding trimmed by the mock extractor, inner text untouched).
//! Duplicate drives are kept verbatim, in page order: the same
//! company can legitimately run more than one drive, and deduping
//! here would silently drop one.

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
