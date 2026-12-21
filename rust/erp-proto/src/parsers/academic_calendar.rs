//! Academic calendar parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{AcademicCalendarData, CalendarEntry};

pub const PAGE: &str = "academic_calendar";

pub fn parse_academic_calendar(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<AcademicCalendarData> {
    let mut entries = Vec::new();
    for row in mock_rows(PAGE, html, "calendar")? {
        entries.push(CalendarEntry {
            title: row.require(PAGE, "title")?.to_string(),
            start_date: row.require(PAGE, "start")?.to_string(),
            end_date: row.opt_string("end"),
            kind: row.opt_string("kind"),
        });
    }
    Ok(AcademicCalendarData {
        academic_year: mock_page_attr(html, "academic-year"),
        entries,
        fetched_at_unix,
    })
}
