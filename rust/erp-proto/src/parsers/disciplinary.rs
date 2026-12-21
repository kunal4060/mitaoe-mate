//! Disciplinary tab parser. The tab exists (recon-verified); columns are
//! unverified, so generic rows. Empty is legitimate. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_record_rows;
use crate::types::DisciplinaryData;

pub const PAGE: &str = "disciplinary";

pub fn parse_disciplinary(html: &str, fetched_at_unix: u64) -> ErpResult<DisciplinaryData> {
    Ok(DisciplinaryData {
        rows: mock_record_rows(PAGE, html, "disciplinary-row")?,
        fetched_at_unix,
    })
}
