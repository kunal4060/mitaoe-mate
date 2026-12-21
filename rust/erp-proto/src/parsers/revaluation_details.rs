//! Revaluation Details tab parser (the Revaluation Form menu item is the
//! write side). Columns unverified, so generic rows with status lifted
//! out. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_record_rows};
use crate::types::RevaluationData;

pub const PAGE: &str = "revaluation_details";

pub fn parse_revaluation_details(html: &str, fetched_at_unix: u64) -> ErpResult<RevaluationData> {
    let mut budget = PageBudget::new();
    Ok(RevaluationData {
        rows: mock_record_rows(PAGE, html, "revaluation-row", &mut budget)?,
        fetched_at_unix,
    })
}
