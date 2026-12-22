//! Internal Marks tab parser: the course table. Component-wise marks are
//! the row popup's grain (`internal_marks_detail` page: Assessment Type,
//! Obtained, Max), so `components` stays empty here — an unfetched popup
//! is unknown marks, never a fabricated component or a 0 total. No
//! assessment scheme/maxima are assumed. Mock extraction: see
//! `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_rows};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::{InternalMarksCourse, InternalMarksData};

pub const PAGE: &str = "internal_marks";

/// Session/semester are term identity, not display text: this page is
/// term-scoped, and `TermKey::new` refuses control characters and
/// labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the page under an identity no
/// later fetch may use and pour raw controls into logs via `Debug` —
/// the same reasoning as `MockRow::require_identity` for the course
/// code. Absent stays `None` (never invented); present-but-malformed
/// is drift. The value itself is never echoed in the error.
fn checked_term_label(field: &str, value: Option<String>) -> ErpResult<Option<String>> {
    if let Some(label) = &value {
        if label.chars().any(char::is_control) {
            return Err(ErpError::layout(
                PAGE,
                format!("{field} identity contains control characters"),
            ));
        }
        if label.chars().count() > MAX_TERM_LABEL_CHARS {
            return Err(ErpError::layout(
                PAGE,
                format!("{field} identity exceeds {MAX_TERM_LABEL_CHARS} characters"),
            ));
        }
    }
    Ok(value)
}

pub fn parse_internal_marks(html: &str, fetched_at_unix: u64) -> ErpResult<InternalMarksData> {
    let mut budget = PageBudget::new();
    let mut courses = Vec::new();
    for row in mock_rows(PAGE, html, "internal-marks-course", &mut budget)? {
        courses.push(InternalMarksCourse {
            course_code: row.require_identity(PAGE, "code")?.to_string(),
            course_name: row.opt_string("name"),
            components: Vec::new(),
        });
    }
    Ok(InternalMarksData {
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        courses,
        fetched_at_unix,
    })
}
