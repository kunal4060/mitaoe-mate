//! Marks Details tab parser. The tab was empty in the recon session and
//! its schema is unverified, so rows are generic label/value and an empty
//! list is legitimate. Mock extraction: see `parsers::mod` docs.
//!
//! Contract pinned by `tests/parser_marks_details.rs` (must survive the
//! real-layout rewrite): every field is carried verbatim — marks-looking
//! values are never parsed, coerced or normalised, and no column, total
//! or grade scheme is invented; a `Status` field is lifted only when
//! present and unambiguous (absent/blank/conflicting stays `None`, and
//! the field itself always stays in `fields`); empty is legitimate only
//! on a recognised layout — an unrecognised body or a blank/malformed
//! row is layout drift, never a silent empty record. Semester/session
//! are optional term identity: absent/blank/conflicting reads as `None`
//! (never invented, never first-wins), present-but-malformed is drift.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, mock_record_rows};
use crate::term::MAX_TERM_LABEL_CHARS;
use crate::types::MarksDetailsData;

pub const PAGE: &str = "marks_details";

/// Session/semester are term identity, not display text: this page is
/// term-scoped, and `TermKey::new` refuses control characters and
/// labels over [`MAX_TERM_LABEL_CHARS`]. Storing a label that can
/// never form a `TermKey` would file the page under an identity no
/// later fetch may use and pour raw controls into logs via `Debug`.
/// Absent stays `None` (never invented); present-but-malformed is
/// drift. The value itself is never echoed in the error.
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

pub fn parse_marks_details(html: &str, fetched_at_unix: u64) -> ErpResult<MarksDetailsData> {
    let mut budget = PageBudget::new();
    // Rows first: the recognised-layout check runs before any term
    // label is trusted, so an unrecognised body fails as drift even
    // when it carries plausible semester/session attributes.
    let rows = mock_record_rows(PAGE, html, "marks-details-row", &mut budget)?;
    Ok(MarksDetailsData {
        semester: checked_term_label("data-mock-semester", mock_page_attr(html, "semester"))?,
        session: checked_term_label("data-mock-session", mock_page_attr(html, "session"))?,
        rows,
        fetched_at_unix,
    })
}
