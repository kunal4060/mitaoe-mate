//! Disciplinary tab parser. The tab exists (recon-verified); columns are
//! unverified, so generic rows — every field carried verbatim, no column
//! or number invented, and a `Status` field lifted only when present and
//! unambiguous (absent/blank/conflicting stays `None`). Empty is
//! legitimate, but only on a recognised layout: an unrecognised body or
//! a blank/malformed row is layout drift, never a silent empty record.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_record_rows};
use crate::types::DisciplinaryData;

pub const PAGE: &str = "disciplinary";

pub fn parse_disciplinary(html: &str, fetched_at_unix: u64) -> ErpResult<DisciplinaryData> {
    let mut budget = PageBudget::new();
    Ok(DisciplinaryData {
        rows: mock_record_rows(PAGE, html, "disciplinary-row", &mut budget)?,
        fetched_at_unix,
    })
}
