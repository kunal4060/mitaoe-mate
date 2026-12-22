//! Holiday List parser (dashboard widget). Replaces the pre-recon
//! "academic calendar" guess: the ERP shows a holiday list, nothing
//! broader was verified. Mock extraction: see `parsers::mod` docs.
//!
//! Contract (pinned by `tests/parser_holidays.rs`): `title` and
//! `date` are required — absent or blank is layout drift, never an
//! empty string stored as truth. `day` is optional: absent or blank
//! is `None`, and the weekday is never derived from the date or
//! corrected against it. Date and day labels are kept verbatim as
//! printed (no reformatting, no case normalisation); row order and
//! duplicates are preserved. A recognised layout with zero rows is
//! a legitimately empty list; an unrecognised body is an error, so
//! empty and failure never collapse into each other. Recon verified
//! the widget exists (`docs/ERP-DATA-LAYER.md`); it did not
//! enumerate the widget's columns, so the title/date/day shape is
//! the current typed contract, to re-check against a real capture.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{Holiday, HolidaysData};

pub const PAGE: &str = "holidays";

pub fn parse_holidays(html: &str, fetched_at_unix: u64) -> ErpResult<HolidaysData> {
    let mut budget = PageBudget::new();
    Ok(HolidaysData {
        holidays: parse_holiday_rows(PAGE, html, "holiday", &mut budget)?,
        fetched_at_unix,
    })
}

/// Holiday rows of one mock kind (shared with the dashboard widget).
pub(crate) fn parse_holiday_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<Holiday>> {
    let mut holidays = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        holidays.push(Holiday {
            title: row.require(page, "title")?.to_string(),
            date: row.require(page, "date")?.to_string(),
            day: row.opt_string("day"),
        });
    }
    Ok(holidays)
}
