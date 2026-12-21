//! EXAM REGISTRATION grid parser (Examination menu). Recon-verified: rows
//! carry a status such as `REGISTERED`; other columns ride in `extra`
//! until a populated grid verifies them. Registering is a write action.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_rows};
use crate::types::{ExamRegistrationData, ExamRegistrationRow};

pub const PAGE: &str = "exam_registration";

pub fn parse_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "exam-registration-row", &mut budget)? {
        rows.push(ExamRegistrationRow {
            course_code: row.opt_string("code"),
            course_name: row.opt_string("course"),
            semester: row.opt_string("semester"),
            // Status is the one recon-verified column: a row without it
            // is column drift, and defaulting it to `None` would read
            // downstream as "not registered" (`is_registered` false).
            status: Some(row.require(PAGE, "status")?.to_string()),
            extra: row.fields(PAGE, &mut budget)?,
        });
    }
    Ok(ExamRegistrationData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        rows,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_without_status_is_drift_not_unregistered() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-code=\"MOCK301\"></tr>";
        assert!(parse_exam_registration(html, 0).is_err());
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-status=\"REGISTERED\"></tr>";
        let data = parse_exam_registration(html, 0).expect("status row parses");
        assert!(data.rows[0].is_registered());
    }
}
