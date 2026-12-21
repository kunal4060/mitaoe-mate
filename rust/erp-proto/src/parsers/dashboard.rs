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
    mock_page_f32, mock_page_u32, mock_rows, parse_fields, parse_slot_range,
};
use crate::parsers::notices::parse_notice_rows;
use crate::parsers::placement::parse_placement_rows;
use crate::types::{
    DashboardAttendanceRow, DashboardData, TimetableSlot, TodayTimetableEntry, Weekday,
};

pub const PAGE: &str = "dashboard";

pub fn parse_dashboard(html: &str, fetched_at_unix: u64) -> ErpResult<DashboardData> {
    let mut today_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "today-timetable")? {
        today_timetable.push(TodayTimetableEntry {
            slot_label: row.require(PAGE, "slot")?.to_string(),
            course_code: row.require(PAGE, "code")?.to_string(),
        });
    }

    let mut class_timetable = Vec::new();
    for row in mock_rows(PAGE, html, "class-timetable")? {
        let day_raw = row.require(PAGE, "day")?;
        let weekday = Weekday::parse(day_raw)
            .ok_or_else(|| ErpError::layout(PAGE, format!("unknown weekday: {day_raw:?}")))?;
        let slot_label = row.require(PAGE, "slot")?.to_string();
        let (start_min, end_min) = parse_slot_range(&slot_label);
        class_timetable.push(TimetableSlot {
            weekday,
            slot_label,
            start_min,
            end_min,
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: None,
            faculty: None,
            room: None,
        });
    }

    let mut attendance_by_subject = Vec::new();
    for row in mock_rows(PAGE, html, "dashboard-attendance")? {
        attendance_by_subject.push(DashboardAttendanceRow {
            subject: row.require(PAGE, "subject")?.to_string(),
            lectures_present: row.u32_field(PAGE, "present")?,
            lectures_total: row.u32_field(PAGE, "total")?,
            percent: row.opt_f32(PAGE, "percent")?,
        });
    }

    let institute = mock_rows(PAGE, html, "institute-details")?
        .iter()
        .flat_map(|row| parse_fields(row.get("fields")))
        .collect();

    Ok(DashboardData {
        institute,
        attendance_overall_percent: mock_page_f32(PAGE, html, "attendance-overall-percent")?,
        assignments_count: mock_page_u32(PAGE, html, "assignments-count")?,
        announcements: parse_notice_rows(PAGE, html, "announcement")?,
        notifications: parse_notice_rows(PAGE, html, "notification")?,
        today_timetable,
        class_timetable,
        attendance_by_subject,
        exam_timetable: parse_exam_rows(PAGE, html, "exam")?,
        placement: parse_placement_rows(PAGE, html, "placement-drive")?,
        holidays: parse_holiday_rows(PAGE, html, "holiday")?,
        notices: parse_notice_rows(PAGE, html, "notice")?,
        fetched_at_unix,
    })
}
