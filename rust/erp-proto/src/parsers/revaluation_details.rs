//! Revaluation Details tab parser (Student Complete Detail tab; the
//! Examination → Revaluation Form menu item is the write side and is
//! never parsed, applied or submitted here — this is the read side
//! only, and no payment field or action is invented). The tab exists
//! (recon-verified); its columns are unverified, so generic rows —
//! every field carried verbatim, no column or number invented, and a
//! `Status` field lifted only when present and unambiguous
//! (absent/blank/conflicting stays `None`). Empty is legitimate (no
//! revaluation applied for), but only on a recognised layout: an
//! unrecognised body or a blank/malformed row is layout drift, never
//! a silent empty record. Mock extraction: see `parsers::mod` docs.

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
