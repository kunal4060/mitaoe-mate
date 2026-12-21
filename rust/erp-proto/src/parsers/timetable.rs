//! Class Time Table parser (dashboard Mon–Sat grid). Recon-verified:
//! slot + course code only — no faculty, no room, no course name in the
//! ERP grid. Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{
    PageBudget, mock_page_attr, mock_rows, parse_slot_range, short,
};
use crate::types::{TimetableData, TimetableSlot, Weekday};

pub const PAGE: &str = "timetable";

pub fn parse_timetable(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    let mut budget = PageBudget::new();
    let mut slots = Vec::new();
    for row in mock_rows(PAGE, html, "timetable", &mut budget)? {
        let day_raw = row.require(PAGE, "day")?;
        // `short`: layout errors are displayed/logged, and the raw
        // cell is page-controlled up to the 64 KiB attribute cap.
        let weekday = Weekday::parse(day_raw).ok_or_else(|| {
            ErpError::layout(PAGE, format!("unknown weekday: {:?}", short(day_raw)))
        })?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        slots.push(TimetableSlot {
            weekday,
            slot_label,
            start_min,
            end_min,
            course_code: row.require(PAGE, "code")?.to_string(),
            // Not in the ERP grid; name comes from a Course Registered
            // join, faculty/room are absent from the ERP entirely.
            course_name: None,
            faculty: None,
            room: None,
        });
    }
    Ok(TimetableData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        slots,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_weekday_error_does_not_echo_the_whole_cell() {
        let day = "x".repeat(10_000);
        let html = format!(
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
             data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
        );
        let err = parse_timetable(&html, 0).expect_err("unknown weekday fails");
        assert!(
            err.to_string().len() < 200,
            "error must stay bounded: {} bytes",
            err.to_string().len()
        );
    }
}
