//! Exam Time Table parser (dashboard widget). Recon-verified columns:
//! Date, Slot, CCode, Course, Semester, Regular/Backlog. No venue/seat
//! here. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{MockRow, PageBudget, mock_page_attr, mock_rows, parse_slot_range};
use crate::types::{ExamRegistrationKind, ExamScheduleData, ExamSlot};

pub const PAGE: &str = "exam_schedule";

pub fn parse_exam_schedule(html: &str, fetched_at_unix: u64) -> ErpResult<ExamScheduleData> {
    let mut budget = PageBudget::new();
    Ok(ExamScheduleData {
        semester: mock_page_attr(html, "semester"),
        exams: parse_exam_rows(PAGE, html, "exam", &mut budget)?,
        fetched_at_unix,
    })
}

/// Exam rows of one mock kind (shared with the dashboard widget).
pub(crate) fn parse_exam_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<ExamSlot>> {
    let mut exams = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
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
        course_code: row.require_identity(page, "code")?.to_string(),
        course_name: row.opt_string("course"),
        semester: row.opt_string("semester"),
        // Regular/Backlog is a recon-verified column: absent is drift,
        // not an unknown kind. `Other` is for a printed label the app
        // does not recognise, never for a missing one (`Other("")`
        // would render as a blank kind and hide the drift).
        registration_kind: ExamRegistrationKind::parse(row.require(page, "regular-backlog")?),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::ExamRegistrationKind;

    #[test]
    fn missing_regular_backlog_is_drift_not_other_empty() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
                    data-slot=\"10:00-13:00\" data-code=\"MOCK301\"></tr>";
        assert!(parse_exam_schedule(html, 0).is_err());
        // A printed but unrecognised label is still kept verbatim.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
                    data-slot=\"10:00-13:00\" data-code=\"MOCK301\" \
                    data-regular-backlog=\"Improvement\"></tr>";
        let data = parse_exam_schedule(html, 0).expect("unknown kind parses");
        assert_eq!(
            data.exams[0].registration_kind,
            ExamRegistrationKind::Other("Improvement".to_string())
        );
    }
}
