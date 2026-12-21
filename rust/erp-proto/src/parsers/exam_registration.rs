//! EXAM REGISTRATION grid parser (Examination menu). Recon-verified: rows
//! carry a status such as `REGISTERED`; other columns ride in `extra`
//! until a populated grid verifies them. Registering is a write action.
//! Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{ExamRegistrationData, ExamRegistrationRow};

pub const PAGE: &str = "exam_registration";

pub fn parse_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "exam-registration-row")? {
        rows.push(ExamRegistrationRow {
            course_code: row.opt_string("code"),
            course_name: row.opt_string("course"),
            semester: row.opt_string("semester"),
            status: row.opt_string("status"),
            extra: row.fields(),
        });
    }
    Ok(ExamRegistrationData {
        semester: mock_page_attr(html, "semester"),
        session: mock_page_attr(html, "session"),
        rows,
        fetched_at_unix,
    })
}
