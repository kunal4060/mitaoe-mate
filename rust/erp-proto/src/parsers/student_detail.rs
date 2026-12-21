//! Student Complete Detail identity tabs parser (Student Info, Personal,
//! Address, Qualification). Tabs exist (recon-verified); their fields are
//! carried as generic sections, no invented columns. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{DetailSection, StudentDetailData};

pub const PAGE: &str = "student_detail";

pub fn parse_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    let mut budget = PageBudget::new();
    Ok(StudentDetailData {
        sections: parse_detail_sections(PAGE, html, "detail-section", &mut budget)?,
        fetched_at_unix,
    })
}

/// Generic titled sections of one mock kind (shared with the mentor tab).
pub(crate) fn parse_detail_sections(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<DetailSection>> {
    let mut sections = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        let fields = row.fields(page, budget)?;
        if fields.iter().all(|field| field.value.trim().is_empty()) {
            // A titled section with no fields — or only blank values
            // (`Name=;PRN=`) — is drift, not a blank card to render
            // (same rule as generic record rows).
            return Err(crate::error::ErpError::layout(
                page,
                format!("mock {kind} section has no data-fields"),
            ));
        }
        sections.push(DetailSection {
            title: row.require(page, "title")?.to_string(),
            fields,
        });
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::mentor::parse_mentor;

    /// One section row carrying the per-row maximum of 256 generic
    /// fields (~1.1 KiB of body per row).
    fn section_row(kind: &str) -> String {
        format!(
            "<tr data-mock-row=\"{kind}\" data-title=\"T\" data-fields=\"{}\">",
            "a=b;".repeat(256)
        )
    }

    #[test]
    fn detail_section_fields_share_the_page_total_cap() {
        // Normal body parses and retains every field.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            section_row("detail-section").repeat(2)
        );
        let data = parse_student_detail(&html, 0).expect("small detail page parses");
        assert_eq!(data.sections.len(), 2);
        assert_eq!(data.sections[0].fields.len(), 256);

        // Crafted body: 500 sections x 256 fields = 128_000 fields
        // from ~0.54 MiB, over MAX_TOTAL_FIELDS (100_000) while every
        // per-row/per-kind cap is respected. Before the shared budget
        // this materialised all 128k LabelValues (~984k from a full
        // 4 MiB body). Must now fail safe with a layout error — for
        // the mentor tab too, which shares this helper.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            section_row("detail-section").repeat(500)
        );
        assert!(html.len() < 4 * 1024 * 1024);
        assert!(parse_student_detail(&html, 0).is_err());

        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            section_row("mentor-section").repeat(500)
        );
        assert!(parse_mentor(&html, 0).is_err());
    }

    #[test]
    fn section_with_only_blank_values_is_drift() {
        // Labels present, every value blank: a blank card, not data —
        // it must not parse as a non-empty section over good cache.
        let html = "<!-- MOCK FIXTURE --><div data-mock-row=\"detail-section\" \
                    data-title=\"Student Info\" data-fields=\"Name=;PRN=  \"></div>";
        assert!(parse_student_detail(html, 0).is_err());
        // One real value among blanks is a section.
        let html = "<!-- MOCK FIXTURE --><div data-mock-row=\"detail-section\" \
                    data-title=\"Student Info\" data-fields=\"Name=Mock;PRN=\"></div>";
        let data = parse_student_detail(html, 0).expect("section parses");
        assert_eq!(data.sections.len(), 1);
    }
}
