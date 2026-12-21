//! Mentor-Mentee tab parser. The tab exists (recon-verified); columns are
//! unverified, so generic sections, with the mentor's name lifted only
//! when a field is plainly labelled as such. Mock extraction: mod docs.

use crate::error::ErpResult;
use crate::parsers::student_detail::parse_detail_sections;
use crate::types::MentorData;

pub const PAGE: &str = "mentor";

pub fn parse_mentor(html: &str, fetched_at_unix: u64) -> ErpResult<MentorData> {
    let sections = parse_detail_sections(PAGE, html, "mentor-section")?;
    let mentor_name = sections
        .iter()
        .find_map(|section| {
            section
                .get("Mentor Name")
                .or_else(|| section.get("Mentor"))
                .map(str::to_string)
        });
    Ok(MentorData {
        mentor_name,
        sections,
        fetched_at_unix,
    })
}
