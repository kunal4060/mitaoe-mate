//! Dashboard parser: every widget recon saw, in one payload — Institute
//! Details, Attendance overall %, Assignments count, Announcement,
//! Notifications, Today's Time Table (Slot, CCode), Class Time Table
//! (Mon–Sat grid), Attendance per subject (Subject, Lectures
//! present/total, %), Exam Time Table, Placement Scheduled, Holiday List,
//! Notice/News (+ View Attachment). Dedicated pages carry deeper grain.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::exam_schedule::parse_exam_rows;
use crate::parsers::holidays::parse_holiday_rows;
use crate::parsers::mock_html::{
    PageBudget, mock_page_f32, mock_page_u32, mock_rows, parse_fields, parse_slot_range,
};
use crate::parsers::notices::parse_notice_rows;
use crate::parsers::placement::parse_placement_rows;
use crate::parsers::timetable::parse_class_weekday;
use crate::types::{DashboardAttendanceRow, DashboardData, TimetableSlot, TodayTimetableEntry};

pub const PAGE: &str = "dashboard";

/// Same bound as the attendance page: a widget percent above 100 is
/// drift, not a figure to store and render (the generic number
/// helper only rejects negative/NaN/inf).
fn checked_percent(value: Option<f32>, field: &str) -> ErpResult<Option<f32>> {
    match value {
        Some(percent) if percent > 100.0 => Err(ErpError::layout(
            PAGE,
            format!("{field} percent above 100: {percent}"),
        )),
        other => Ok(other),
    }
}

pub fn parse_dashboard(html: &str, fetched_at_unix: u64) -> ErpResult<DashboardData> {
    // One budget for every widget kind scanned from this body plus
    // the institute-details field expansion: ten kinds must not each
    // retain a fresh MAX_ROWS / MAX_TOTAL_ATTRS / MAX_TOTAL_FIELDS.
    let mut budget = PageBudget::new();
    let mut today_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "today-timetable", &mut budget)? {
        today_timetable.push(TodayTimetableEntry {
            slot_label: row.require(PAGE, "slot")?.to_string(),
            course_code: row.require_identity(PAGE, "code")?.to_string(),
        });
    }

    let mut class_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "class-timetable", &mut budget)? {
        // Same Mon–Sat grid as the timetable page: a Sunday row is
        // drift there and here alike.
        let weekday = parse_class_weekday(PAGE, row.require(PAGE, "day")?)?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        class_timetable.push(TimetableSlot {
            weekday,
            slot_label,
            start_min,
            end_min,
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: None,
            faculty: None,
            room: None,
        });
    }

    let mut attendance_by_subject = Vec::new();
    for row in mock_rows(PAGE, html, "dashboard-attendance", &mut budget)? {
        let lectures_present = row.u32_field(PAGE, "present")?;
        let lectures_total = row.u32_field(PAGE, "total")?;
        // Present is a subset of total by definition (the types
        // layer already treats present > total as corrupt): storing
        // it would render >100% / negative absent downstream. Same
        // drift class as a percent above 100, checked above. The
        // printed percent itself is NOT cross-checked against
        // present/total — whether ERP % counts OD is unverified
        // (docs/ERP-DATA-LAYER.md), so it may legitimately differ.
        if lectures_present > lectures_total {
            return Err(ErpError::layout(
                PAGE,
                format!(
                    "subject lectures present {lectures_present} exceeds total {lectures_total}"
                ),
            ));
        }
        attendance_by_subject.push(DashboardAttendanceRow {
            subject: row.require(PAGE, "subject")?.to_string(),
            lectures_present,
            lectures_total,
            percent: checked_percent(row.opt_f32(PAGE, "percent")?, "subject")?,
        });
    }

    let mut institute = Vec::new();
    for row in mock_rows(PAGE, html, "institute-details", &mut budget)? {
        let fields = parse_fields(PAGE, row.get("fields"), &mut budget)?;
        // Labels with every value blank are the same drift as no
        // fields at all (as `mock_record_rows` and
        // `DashboardData::is_empty` already treat them): checking
        // `is_empty()` alone stored a blank institute block whenever
        // any other widget carried data.
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            return Err(ErpError::layout(
                PAGE,
                "mock institute-details row has no non-blank data-fields",
            ));
        }
        institute.extend(fields);
    }

    Ok(DashboardData {
        institute,
        attendance_overall_percent: checked_percent(
            mock_page_f32(PAGE, html, "attendance-overall-percent")?,
            "overall",
        )?,
        assignments_count: mock_page_u32(PAGE, html, "assignments-count")?,
        announcements: parse_notice_rows(PAGE, html, "announcement", &mut budget)?,
        notifications: parse_notice_rows(PAGE, html, "notification", &mut budget)?,
        today_timetable,
        class_timetable,
        attendance_by_subject,
        exam_timetable: parse_exam_rows(PAGE, html, "exam", &mut budget)?,
        placement: parse_placement_rows(PAGE, html, "placement-drive", &mut budget)?,
        holidays: parse_holiday_rows(PAGE, html, "holiday", &mut budget)?,
        notices: parse_notice_rows(PAGE, html, "notice", &mut budget)?,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One institute-details row carrying the per-row maximum of 256
    /// generic fields (~1.1 KiB of body per row).
    fn institute_row() -> String {
        format!(
            "<tr data-mock-row=\"institute-details\" data-fields=\"{}\">",
            "a=b;".repeat(256)
        )
    }

    #[test]
    fn institute_fields_share_the_page_total_cap() {
        // Normal body parses and retains every field.
        let html = format!("<!-- MOCK FIXTURE -->{}", institute_row().repeat(2));
        let data = parse_dashboard(&html, 0).expect("small dashboard parses");
        assert_eq!(data.institute.len(), 512);

        // Crafted body: 500 rows x 256 fields = 128_000 fields from
        // ~0.53 MiB — each row is within the per-row cap and the row
        // count within MAX_ROWS, but the page total exceeds
        // MAX_TOTAL_FIELDS (100_000). Before the shared budget this
        // materialised all 128k LabelValues; a full 4 MiB body
        // reached ~984k. Must now fail safe with a layout error.
        let html = format!("<!-- MOCK FIXTURE -->{}", institute_row().repeat(500));
        assert!(html.len() < 4 * 1024 * 1024);
        assert!(parse_dashboard(&html, 0).is_err());
    }

    #[test]
    fn row_kinds_share_the_page_row_cap() {
        // 6_000 rows of each of two kinds: each kind alone is under
        // MAX_ROWS (10_000), combined they exceed it. Before the
        // shared budget the dashboard retained all 12_000 (and up to
        // ~70k+ across its ten kinds).
        let today = "<tr data-mock-row=\"today-timetable\" data-slot=\"09:00-10:00\" data-code=\"MOCK101\">";
        let notice = "<tr data-mock-row=\"notice\" data-title=\"N\">";
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            today.repeat(6_000),
            notice.repeat(6_000)
        );
        assert!(parse_dashboard(&html, 0).is_err());

        // Same kinds at normal scale still parse.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}{}",
            today.repeat(3),
            notice.repeat(2)
        );
        let data = parse_dashboard(&html, 0).expect("small dashboard parses");
        assert_eq!(data.today_timetable.len(), 3);
        assert_eq!(data.notices.len(), 2);
    }

    #[test]
    fn percent_above_100_is_drift() {
        let html = "<!-- MOCK FIXTURE --><body data-mock-attendance-overall-percent=\"100\">";
        assert!(parse_dashboard(html, 0).is_ok());
        let html = "<!-- MOCK FIXTURE --><body data-mock-attendance-overall-percent=\"100.01\">";
        assert!(parse_dashboard(html, 0).is_err());
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"dashboard-attendance\" \
                    data-subject=\"Mock\" data-present=\"40\" data-total=\"40\" \
                    data-percent=\"999\"></tr>";
        assert!(parse_dashboard(html, 0).is_err());
    }

    #[test]
    fn blank_institute_fields_are_drift_not_a_widget() {
        // Labels with every value blank: same drift as no fields,
        // even when another widget would make the page non-empty.
        let html = "<!-- MOCK FIXTURE --><body data-mock-assignments-count=\"3\">\
                    <tr data-mock-row=\"institute-details\" \
                    data-fields=\"Institute=;City=  \"></tr></body>";
        assert!(parse_dashboard(html, 0).is_err());
        // One real value among blanks still parses.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"institute-details\" \
                    data-fields=\"Institute=Mock Institute;City=\"></tr>";
        let data = parse_dashboard(html, 0).expect("institute row parses");
        assert_eq!(data.institute.len(), 2);
    }

    #[test]
    fn sunday_class_timetable_row_is_drift() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"class-timetable\" \
                    data-day=\"Sunday\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">";
        assert!(parse_dashboard(html, 0).is_err());
    }

    #[test]
    fn unknown_weekday_error_does_not_echo_the_whole_cell() {
        let day = "x".repeat(10_000);
        let html = format!(
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"class-timetable\" \
             data-day=\"{day}\" data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
        );
        let err = parse_dashboard(&html, 0).expect_err("unknown weekday fails");
        assert!(
            err.to_string().len() < 200,
            "error must stay bounded: {} bytes",
            err.to_string().len()
        );
    }
}
