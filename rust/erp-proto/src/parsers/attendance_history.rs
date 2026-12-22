//! Attendance date-wise popup parser (course-code click on the Attendance
//! Details tab). Recon-verified columns: Date, Slot+type, Status
//! (PRESENT / ABSENT / OD). Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{
    PageBudget, mock_page_attr, mock_page_require_identity, mock_rows,
};
use crate::types::{AttendanceEntry, AttendanceHistoryData, AttendanceStatus};

pub const PAGE: &str = "attendance_history";

pub fn parse_attendance_history(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<AttendanceHistoryData> {
    let mut budget = PageBudget::new();
    let mut entries = Vec::new();
    for row in mock_rows(PAGE, html, "attendance-entry", &mut budget)? {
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
        course_code: mock_page_require_identity(PAGE, html, "course-code")?,
        course_name: mock_page_attr(html, "course-name"),
        entries,
        fetched_at_unix,
    })
}
