//! Attendance date-wise popup parser (course-code click on the Attendance
//! Details tab). Recon-verified columns: Date, Slot+type, Status
//! (PRESENT / ABSENT / OD). Mock extraction: see `parsers::mod` docs.
//!
//! Contract (pinned by `tests/parser_attendance_history.rs`):
//! - `course_code` is the popup identity: required, trimmed, and free of
//!   control characters (`mock_page_require_identity`) — it keys the popup
//!   request and the cache path, so a missing/blank/conflicting/control-
//!   bearing code is layout drift, never a payload filed under no course.
//! - Date and Status are required per row; either missing or blank is
//!   drift, not a half-blank entry. Slot, session type and course name
//!   are optional: absent or blank reads as `None`, never invented.
//! - Status classification is `AttendanceStatus::parse` (PRESENT / ABSENT
//!   / OD, case-insensitive); an unrecognised printed label stays verbatim
//!   in `label` with status `Other`, never guessed into a known status.
//! - Empty is not failure: a recognised popup (mock marker + identity)
//!   with zero rows parses to an empty entry list — the page spec's
//!   `LegitimatelyEmpty` policy decides whether that may replace cache.
//!   No marker, or no identity, is an `UnrecognisedLayout` error instead.
//! - No numeric columns exist on this page, so there is nothing to parse
//!   strictly; dates are carried as printed (ISO in the mock fixture).
//!   Row order and duplicate rows are preserved as printed.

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
