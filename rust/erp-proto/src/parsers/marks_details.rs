//! Marks Details tab parser. The tab was empty in the recon session and
//! its schema is unverified, so rows are generic label/value and an empty
//! list is legitimate. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_record_rows};
use crate::types::MarksDetailsData;

pub const PAGE: &str = "marks_details";

pub fn parse_marks_details(html: &str, fetched_at_unix: u64) -> ErpResult<MarksDetailsData> {
    let mut budget = PageBudget::new();
    Ok(MarksDetailsData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        rows: mock_record_rows(PAGE, html, "marks-details-row", &mut budget)?,
        fetched_at_unix,
    })
}
