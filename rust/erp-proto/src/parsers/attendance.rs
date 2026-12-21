//! Attendance page parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{AttendanceCourse, AttendanceData, AttendanceEntry, AttendanceStatus};

pub const PAGE: &str = "attendance";

pub fn parse_attendance(html: &str, fetched_at_unix: u64) -> ErpResult<AttendanceData> {
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "attendance")? {
        courses.push(AttendanceCourse {
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.require(PAGE, "name")?.to_string(),
            component: row.opt_string("component"),
            faculty: row.opt_string("faculty"),
            classes_held: row.u32_field(PAGE, "held")?,
            classes_present: row.u32_field(PAGE, "present")?,
            erp_percent: row.opt_f32(PAGE, "percent")?,
            history: parse_history(row.get("history")),
        });
    }
    Ok(AttendanceData {
        semester: mock_page_attr(html, "semester"),
        courses,
        fetched_at_unix,
    })
}

/// Mock history encoding: `2026-12-01:P;2026-12-02:A`. Real-layout parsing
/// replaces this after recon; malformed entries are skipped, not fatal,
/// because history is an optional grain on top of the totals.
fn parse_history(raw: Option<&str>) -> Vec<AttendanceEntry> {
    let Some(raw) = raw else { return Vec::new() };
    raw.split(';')
        .filter_map(|entry| {
            let (date, status) = entry.split_once(':')?;
            Some(AttendanceEntry {
                date: date.trim().to_string(),
                status: AttendanceStatus::parse(status),
                label: Some(status.trim().to_string()),
            })
        })
        .collect()
}
