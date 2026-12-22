//! Student Complete Detail identity tabs parser (Student Info, Personal,
//! Address, Qualification). Tabs exist (recon-verified); their fields are
//! carried as generic sections, no invented columns. Mock extraction:
//! see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{DetailSection, StudentDetailData};

pub const PAGE: &str = "student_detail";

/// The four recon-verified identity tabs this page covers
/// (docs/ERP-DATA-LAYER.md). Every other Student Complete Detail tab
/// has its own page — Fees Details included, and the payment pages
/// are out of scope entirely — so a section titled anything else is
/// layout drift here, never a fifth card to render.
const IDENTITY_TABS: [&str; 4] = ["Student Info", "Personal", "Address", "Qualification"];

pub fn parse_student_detail(html: &str, fetched_at_unix: u64) -> ErpResult<StudentDetailData> {
    let mut budget = PageBudget::new();
    let sections = parse_detail_sections(PAGE, html, "detail-section", &mut budget)?;
    validate_identity_tabs(&sections)?;
    Ok(StudentDetailData {
        sections,
        fetched_at_unix,
    })
}

/// Exactly the four identity tabs, each once, in any order (tab order
/// is presentation, not identity; titles stay verbatim). A missing
/// tab is a partial identity, a duplicate is ambiguous identity
/// (two Personal sections could carry conflicting DOBs — never
/// first-wins), and an unknown title means the page shape changed.
/// Error text names only our expected tabs and counts: the
/// page-controlled title is never echoed.
fn validate_identity_tabs(sections: &[DetailSection]) -> ErpResult<()> {
    if sections.len() != IDENTITY_TABS.len() {
        return Err(crate::error::ErpError::layout(
            PAGE,
            format!(
                "expected {} identity tabs, found {} sections",
                IDENTITY_TABS.len(),
                sections.len()
            ),
        ));
    }
    for tab in IDENTITY_TABS {
        let count = sections
            .iter()
            .filter(|section| section.title.trim().eq_ignore_ascii_case(tab))
            .count();
        if count != 1 {
            return Err(crate::error::ErpError::layout(
                PAGE,
                format!("identity tab {tab:?} appears {count} times, expected exactly once"),
            ));
        }
    }
    Ok(())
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
        section_row_titled(kind, "T")
    }

    fn section_row_titled(kind: &str, title: &str) -> String {
        format!(
            "<tr data-mock-row=\"{kind}\" data-title=\"{title}\" data-fields=\"{}\">",
            "a=b;".repeat(256)
        )
    }

    #[test]
    fn detail_section_fields_share_the_page_total_cap() {
        // Normal body (the four identity tabs) parses and retains
        // every field.
        let html = format!(
            "<!-- MOCK FIXTURE -->{}",
            IDENTITY_TABS
                .iter()
                .map(|tab| section_row_titled("detail-section", tab))
                .collect::<String>()
        );
        let data = parse_student_detail(&html, 0).expect("small detail page parses");
        assert_eq!(data.sections.len(), 4);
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
        // One real value among blanks is a section (full four-tab page).
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"detail-section\" data-title=\"Student Info\" \
                 data-fields=\"Name=Mock;PRN=\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Personal\" \
                 data-fields=\"Blood Group=Mock\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Address\" \
                 data-fields=\"City=Mock City\"></div>\
            <div data-mock-row=\"detail-section\" data-title=\"Qualification\" \
                 data-fields=\"Exam=Mock HSC\"></div>";
        let data = parse_student_detail(html, 0).expect("section parses");
        assert_eq!(data.sections.len(), 4);
    }
}
