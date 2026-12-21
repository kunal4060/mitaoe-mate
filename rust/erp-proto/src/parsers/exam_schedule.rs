//! Exam Time Table parser (dashboard widget). Recon-verified columns:
//! Date, Slot, CCode, Course, Semester, Regular/Backlog. No venue/seat
//! here. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{MockRow, mock_page_attr, mock_rows, parse_slot_range};
use crate::types::{ExamRegistrationKind, ExamScheduleData, ExamSlot};

pub const PAGE: &str = "exam_schedule";

pub fn parse_exam_schedule(html: &str, fetched_at_unix: u64) -> ErpResult<ExamScheduleData> {
    Ok(ExamScheduleData {
        semester: mock_page_attr(html, "semester"),
        exams: parse_exam_rows(PAGE, html, "exam")?,
        fetched_at_unix,
    })
}

/// Exam rows of one mock kind (shared with the dashboard widget).
pub(crate) fn parse_exam_rows(page: &str, html: &str, kind: &str) -> ErpResult<Vec<ExamSlot>> {
    let mut exams = Vec::new();
    for row in mock_rows(page, html, kind)? {
        exams.push(parse_exam_row(page, &row)?);
    }
    Ok(exams)
}

fn parse_exam_row(page: &str, row: &MockRow) -> ErpResult<ExamSlot> {
    let slot_label = row.require(page, "slot")?.to_string();
    let (start_min, end_min) = parse_slot_range(&slot_label);
    Ok(ExamSlot {
        date: row.require(page, "date")?.to_string(),
        slot_label,
        start_min,
        end_min,
        course_code: row.require(page, "code")?.to_string(),
        course_name: row.opt_string("course"),
        semester: row.opt_string("semester"),
        registration_kind: ExamRegistrationKind::parse(
            row.get("regular-backlog").unwrap_or_default(),
        ),
    })
}
