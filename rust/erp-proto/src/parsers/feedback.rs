//! Student Feedback Form table parser (Academic menu, read side;
//! submitting feedback is a write action). Columns unverified, so
//! generic rows. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_record_rows};
use crate::types::FeedbackData;

pub const PAGE: &str = "feedback";

pub fn parse_feedback(html: &str, fetched_at_unix: u64) -> ErpResult<FeedbackData> {
    let mut budget = PageBudget::new();
    Ok(FeedbackData {
        rows: mock_record_rows(PAGE, html, "feedback-row", &mut budget)?,
        fetched_at_unix,
    })
}
