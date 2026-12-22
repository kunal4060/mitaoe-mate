//! Internal Marks component popup parser. Recon-verified columns:
//! Assessment Type, Obtained, Max. Mock extraction: see `parsers::mod`.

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
