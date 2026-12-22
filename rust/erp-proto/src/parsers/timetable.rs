//! Class Time Table parser (dashboard Mon–Sat grid). Recon-verified:
//! slot + course code only — no faculty, no room, no course name in the
//! ERP grid. Mock extraction: see `parsers::mod` docs.

use std::collections::HashMap;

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

/// Identity of one grid cell's slot within a weekday: the derived
/// time range when the label parses as one (so `09:00-10:00`,
/// `9:00 - 10:00` and the en-dash spelling are the same cell), else
/// the verbatim named label (`Slot 1`). A named label is never
/// equated with a time range or a differently-cased name — that
/// equivalence is not recon-verified, so inventing it could merge
/// two real cells.
#[derive(PartialEq, Eq, Hash)]
pub(crate) enum SlotKey {
    Range(u16, u16),
    Label(String),
}

fn slot_key(slot: &TimetableSlot) -> SlotKey {
    match (slot.start_min, slot.end_min) {
        (Some(start), Some(end)) => SlotKey::Range(start, end),
        _ => SlotKey::Label(slot.slot_label.clone()),
    }
}

/// Appends one class-timetable slot, collapsing duplicate cells.
/// The grid holds one course per (weekday, slot) cell, so — the
/// same rule `mock_html` applies to duplicate attributes and page
/// values — an agreeing duplicate (same cell, same course code: a
/// double-printed widget row) keeps the first row, verbatim label
/// included, while a conflicting duplicate (same cell, different
/// course code) is layout drift: both cannot be the class in that
/// cell, and silently keeping either would show a wrong timetable
/// instead of failing loudly and keeping the good cache. Shared
/// with the dashboard's copy of the same grid.
pub(crate) fn push_class_slot(
    page: &str,
    slots: &mut Vec<TimetableSlot>,
    seen: &mut HashMap<(Weekday, SlotKey), String>,
    slot: TimetableSlot,
) -> ErpResult<()> {
    let key = (slot.weekday, slot_key(&slot));
    match seen.get(&key) {
        Some(existing) if *existing == slot.course_code => Ok(()),
        Some(existing) => Err(ErpError::layout(
            page,
            format!(
                "conflicting duplicate timetable slot: {:?} {:?} is both {:?} and {:?}",
                slot.weekday,
                short(&slot.slot_label),
                short(existing),
                short(&slot.course_code),
            ),
        )),
        None => {
            seen.insert(key, slot.course_code.clone());
            slots.push(slot);
            Ok(())
        }
    }
}

pub fn parse_timetable(html: &str, fetched_at_unix: u64) -> ErpResult<TimetableData> {
    let mut budget = PageBudget::new();
    let mut slots = Vec::new();
    let mut seen = HashMap::new();
    for row in mock_rows(PAGE, html, "timetable", &mut budget)? {
        let weekday = parse_class_weekday(PAGE, row.require(PAGE, "day")?)?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        push_class_slot(
            PAGE,
            &mut slots,
            &mut seen,
            TimetableSlot {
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
            },
        )?;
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
    fn agreeing_duplicate_cell_collapses_conflicting_one_is_drift() {
        let row = |slot: &str, code: &str| {
            format!(
                "<tr data-mock-row=\"timetable\" data-day=\"Mon\" \
                 data-slot=\"{slot}\" data-code=\"{code}\">"
            )
        };
        // Same cell + same code, even spelled differently: one slot,
        // first verbatim label kept.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            row("09:00-10:00", "MOCK301"),
            row("9:00 - 10:00", "MOCK301")
        );
        let data = parse_timetable(&html, 0).expect("agreeing duplicate parses");
        assert_eq!(data.slots.len(), 1);
        assert_eq!(data.slots[0].slot_label, "09:00-10:00");
        // Same cell, different code: drift, never first/last-wins.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            row("09:00-10:00", "MOCK301"),
            row("09:00-10:00", "MOCK302")
        );
        assert!(parse_timetable(&html, 0).is_err());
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
