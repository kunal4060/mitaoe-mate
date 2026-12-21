//! Attendance date-wise popup parser (course-code click on the Attendance
//! Details tab). Recon-verified columns: Date, Slot+type, Status
//! (PRESENT / ABSENT / OD). Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{AttendanceEntry, AttendanceHistoryData, AttendanceStatus};

pub const PAGE: &str = "attendance_history";

pub fn parse_attendance_history(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<AttendanceHistoryData> {
    let mut entries = Vec::new();
    for row in mock_rows(PAGE, html, "attendance-entry")? {
        let label = row.require(PAGE, "status")?.to_string();
        entries.push(AttendanceEntry {
            date: row.require(PAGE, "date")?.to_string(),
            slot: row.opt_string("slot"),
            session_type: row.opt_string("session-type"),
            status: AttendanceStatus::parse(&label),
            label: Some(label),
        });
    }
    Ok(AttendanceHistoryData {
        course_code: mock_page_attr(html, "course-code").unwrap_or_default(),
        course_name: mock_page_attr(html, "course-name"),
        entries,
        fetched_at_unix,
    })
}
