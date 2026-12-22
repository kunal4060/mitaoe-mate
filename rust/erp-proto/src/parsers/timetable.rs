//! Class Time Table parser (dashboard Mon–Sat grid). Recon-verified:
//! slot + course code only — no faculty, no room, no course name in the
//! ERP grid. Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_rows, parse_slot_range, short};
use crate::types::{TimetableData, TimetableSlot, Weekday};

pub const PAGE: &str = "timetable";

/// A Class Time Table weekday. The grid is recon-verified Mon–Sat:
/// a Sunday row is column drift (a shifted day column, another
/// widget's rows), not a class to store — the Mon–Sat screens have
/// no Sunday column to render it in, so storing it would silently
/// drop the row at display time instead of failing loudly here.
/// Shared with the dashboard's copy of the same grid.
pub(crate) fn parse_class_weekday(page: &str, day_raw: &str) -> ErpResult<Weekday> {
    // `short`: layout errors are displayed/logged, and the raw
    // cell is page-controlled up to the 64 KiB attribute cap.
    match Weekday::parse(day_raw) {
        Some(Weekday::Sun) => Err(ErpError::layout(
            page,
            format!(
                "Sunday row in the Mon-Sat class timetable: {:?}",
                short(day_raw)
            ),
        )),
        Some(weekday) => Ok(weekday),
        None => Err(ErpError::layout(
            page,
            format!("unknown weekday: {:?}", short(day_raw)),
        )),
    }
}

pub fn parse_timetable(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    let mut budget = PageBudget::new();
    let mut slots = Vec::new();
    for row in mock_rows(PAGE, html, "timetable", &mut budget)? {
        let weekday = parse_class_weekday(PAGE, row.require(PAGE, "day")?)?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        slots.push(TimetableSlot {
            weekday,
            slot_label,
            start_min,
            end_min,
            course_code: row.require_identity(PAGE, "code")?.to_string(),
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
    fn sunday_row_is_drift_in_the_mon_sat_grid() {
        for day in ["Sun", "Sunday", "SUNDAY"] {
            let html = format!(
                "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
                 data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
            );
            assert!(parse_timetable(&html, 0).is_err(), "{day} must fail");
        }
        // Saturday is the grid's last day and still parses.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"timetable\" \
                    data-day=\"Sat\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">";
        let data = parse_timetable(html, 0).expect("Saturday parses");
        assert_eq!(data.slots[0].weekday, Weekday::Sat);
    }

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
