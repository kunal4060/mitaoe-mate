//! Internal Marks component popup parser (course-code click on the
//! Internal Marks tab). Recon-verified columns: Assessment Type,
//! Obtained, Max. Mock extraction: see `parsers::mod` docs.
//!
//! Contract (pinned by `tests/parser_internal_marks_detail.rs`):
//! - `course_code` is the popup identity: required, trimmed, and free of
//!   control characters (`mock_page_require_identity`) — it keys the popup
//!   request and the cache path, so a missing/blank/conflicting/control-
//!   bearing code is layout drift, never a payload filed under no course.
//!   Course name is optional display text: absent or blank is `None`,
//!   conflicting duplicates read as unknown (`None`), never first-wins.
//! - Assessment Type is required per row (missing/blank is drift) and
//!   carried verbatim: the assessment vocabulary/scheme is unverified,
//!   so no label is classified, sorted or deduplicated.
//! - Obtained/Max are optional printed numbers: absent or blank is
//!   `None` (unposted / not printed), never 0, and distinct from a
//!   posted 0. A present value must be the plain non-negative decimal
//!   the ERP prints — negative, `+`-signed, exponent, `NaN`/`inf` or
//!   non-numeric text (e.g. `AB`, `-`) is drift, not a guess. No
//!   cross-check against Max: obtained above max (bonus/grace) is
//!   preserved as printed, since no scheme is assumed.
//! - Empty is not failure: a recognised popup (mock marker + identity)
//!   with zero component rows parses to an empty list — the page spec's
//!   `LegitimatelyEmpty` policy decides whether that may replace cache.
//!   No marker, or no identity, is an `UnrecognisedLayout` error instead.
//!   Row order and duplicate rows are preserved as printed.

use crate::error::ErpResult;
use crate::parsers::mock_html::{
    PageBudget, mock_page_attr, mock_page_require_identity, mock_rows,
};
use crate::types::{InternalMarkComponent, InternalMarksDetailData};

pub const PAGE: &str = "internal_marks_detail";

pub fn parse_internal_marks_detail(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<InternalMarksDetailData> {
    let mut budget = PageBudget::new();
    let mut components = Vec::new();
    for row in mock_rows(PAGE, html, "internal-mark-component", &mut budget)? {
        components.push(InternalMarkComponent {
            assessment_type: row.require(PAGE, "assessment-type")?.to_string(),
            // Absent = not posted yet, never 0.
            obtained: row.opt_f32(PAGE, "obtained")?,
            max: row.opt_f32(PAGE, "max")?,
        });
    }
    Ok(InternalMarksDetailData {
        course_code: mock_page_require_identity(PAGE, html, "course-code")?,
        course_name: mock_page_attr(html, "course-name"),
        components,
        fetched_at_unix,
    })
}
