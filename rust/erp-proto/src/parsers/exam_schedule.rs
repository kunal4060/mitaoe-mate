//! Exam schedule parser. Mock-fixture stage: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{mock_page_attr, mock_rows, parse_hhmm};
use crate::types::{ExamScheduleData, ExamSlot};

pub const PAGE: &str = "exam_schedule";

pub fn parse_exam_schedule(html: &str, fetched_at_unix: u64) -> ErpResult<ExamScheduleData> {
    let mut exams = Vec::new();
    for row in mock_rows(PAGE, html, "exam")? {
        exams.push(ExamSlot {
            course_code: row.require(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            exam_kind: row.opt_string("kind"),
            date: row.require(PAGE, "date")?.to_string(),
            start_min: opt_time(&row, "start")?,
            end_min: opt_time(&row, "end")?,
            venue: row.opt_string("venue"),
            seat_no: row.opt_string("seat"),
        });
    }
    Ok(ExamScheduleData {
        semester: mock_page_attr(html, "semester"),
        exams,
        fetched_at_unix,
    })
}

fn opt_time(row: &super::mock_html::MockRow, key: &str) -> ErpResult<Option<u16>> {
    match row.get(key) {
        None => Ok(None),
        Some(raw) => parse_hhmm(raw)
            .map(Some)
            .ok_or_else(|| ErpError::layout(PAGE, format!("bad {key} time: {raw:?}"))),
    }
}
