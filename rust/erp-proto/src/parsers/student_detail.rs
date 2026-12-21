//! Student Complete Detail identity tabs parser (Student Info, Personal,
//! Address, Qualification). Tabs exist (recon-verified); their fields are
//! carried as generic sections, no invented columns. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_rows;
use crate::types::{DetailSection, StudentDetailData};

pub const PAGE: &str = "student_detail";

pub fn parse_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    Ok(StudentDetailData {
        sections: parse_detail_sections(PAGE, html, "detail-section")?,
        fetched_at_unix,
    })
}

/// Generic titled sections of one mock kind (shared with the mentor tab).
pub(crate) fn parse_detail_sections(
    page: &str,
    html: &str,
    kind: &str,
) -> ErpResult<Vec<DetailSection>> {
    let mut sections = Vec::new();
    for row in mock_rows(page, html, kind)? {
        sections.push(DetailSection {
            title: row.require(page, "title")?.to_string(),
            fields: row.fields(),
        });
    }
    Ok(sections)
}
