//! Timetable page parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{mock_page_attr, mock_rows, parse_hhmm};
use crate::types::{TimetableData, TimetableSlot, Weekday};

pub const PAGE: &str = "timetable";

pub fn parse_timetable(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    let mut slots = Vec::new();
    for row in mock_rows(PAGE, html, "timetable")? {
        let day_raw = row.require(PAGE, "day")?;
        let weekday = Weekday::parse(day_raw)
            .ok_or_else(|| ErpError::layout(PAGE, format!("unknown weekday: {day_raw:?}")))?;
        let start_raw = row.require(PAGE, "start")?;
        let end_raw = row.require(PAGE, "end")?;
        let start_min = parse_hhmm(start_raw)
            .ok_or_else(|| ErpError::layout(PAGE, format!("bad start time: {start_raw:?}")))?;
        let end_min = parse_hhmm(end_raw)
            .ok_or_else(|| ErpError::layout(PAGE, format!("bad end time: {end_raw:?}")))?;
        slots.push(TimetableSlot {
            weekday,
            start_min,
            end_min,
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            component: row.opt_string("component"),
            faculty: row.opt_string("faculty"),
            room: row.opt_string("room"),
            batch: row.opt_string("batch"),
        });
    }
    Ok(TimetableData {
        semester: mock_page_attr(html, "semester"),
        slots,
        fetched_at_unix,
    })
}
