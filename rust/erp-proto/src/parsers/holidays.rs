//! Holiday List parser (dashboard widget). Replaces the pre-recon
//! "academic calendar" guess: the ERP shows a holiday list, nothing
//! broader was verified. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_rows;
use crate::types::{Holiday, HolidaysData};

pub const PAGE: &str = "holidays";

pub fn parse_holidays(html: &str, fetched_at_unix: u64) -> ErpResult<HolidaysData> {
    Ok(HolidaysData {
        holidays: parse_holiday_rows(PAGE, html, "holiday")?,
        fetched_at_unix,
    })
}

/// Holiday rows of one mock kind (shared with the dashboard widget).
pub(crate) fn parse_holiday_rows(
    page: &str,
    html: &str,
    kind: &str,
) -> ErpResult<Vec<Holiday>> {
    let mut holidays = Vec::new();
    for row in mock_rows(page, html, kind)? {
        holidays.push(Holiday {
            title: row.require(page, "title")?.to_string(),
            date: row.require(page, "date")?.to_string(),
            day: row.opt_string("day"),
        });
    }
    Ok(holidays)
}
