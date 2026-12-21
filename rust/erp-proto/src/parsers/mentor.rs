//! Mentor-Mentee tab parser. The tab exists (recon-verified); columns are
//! unverified, so generic sections, with the mentor's name lifted only
//! when a field is plainly labelled as such. Mock extraction: mod docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::PageBudget;
use crate::parsers::student_detail::parse_detail_sections;
use crate::types::MentorData;

pub const PAGE: &str = "mentor";

pub fn parse_mentor(html: &str, fetched_at_unix: u64) -> ErpResult<MentorData> {
    let mut budget = PageBudget::new();
    let sections = parse_detail_sections(PAGE, html, "mentor-section", &mut budget)?;
    // "Mentor Name" anywhere beats a bare "Mentor" anywhere (the bare
    // label can name a department/role in an earlier section), and a
    // blank value is absent — it must not shadow a real name in a
    // later section with `Some("")`. Conflicting duplicates of the
    // winning label (two different names, in one section or across
    // sections) are ambiguous identity, never first-wins: withhold
    // the lifted name entirely rather than fall through to the bare
    // label, which may name a department. Agreeing duplicates are
    // fine. The sections themselves stay verbatim either way.
    let mut mentor_name = None;
    for label in ["Mentor Name", "Mentor"] {
        let mut found: Option<String> = None;
        let mut conflict = false;
        for field in sections.iter().flat_map(|section| &section.fields) {
            if !field.label.trim().eq_ignore_ascii_case(label) {
                continue;
            }
            let value = field.value.trim();
            if value.is_empty() {
                continue;
            }
            match &found {
                None => found = Some(value.to_string()),
                Some(existing) if existing == value => {}
                Some(_) => conflict = true,
            }
        }
        if conflict {
            mentor_name = None;
            break;
        }
        if found.is_some() {
            mentor_name = found;
            break;
        }
    }
    Ok(MentorData {
        mentor_name,
        sections,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_or_bare_mentor_field_never_shadows_the_name() {
        // Blank "Mentor Name" in the first section, real name later.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor Name=;Department=Mock\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

        // Bare "Mentor" (a role/department) earlier must not beat an
        // explicit "Mentor Name" later.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor=Mock Department\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

        // No name field at all stays `None`, never `Some("")`.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor=;Department=Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name, None);
    }

    #[test]
    fn conflicting_mentor_names_are_withheld_never_first_wins() {
        // Two different "Mentor Name" values (across sections, and
        // within one section): ambiguous identity, so no lifted name
        // — and no fall-through to a bare "Mentor" department label.
        for html in [
            "<!-- MOCK FIXTURE -->\
             <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                  data-fields=\"Mentor Name=Prof. One;Mentor=Mock Department\"></div>\
             <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                  data-fields=\"Mentor Name=Prof. Two\"></div>",
            "<!-- MOCK FIXTURE -->\
             <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                  data-fields=\"Mentor Name=Prof. One;Mentor Name=Prof. Two\"></div>",
        ] {
            let data = parse_mentor(html, 0).expect("mentor parses");
            assert_eq!(data.mentor_name, None, "{html}");
            assert!(!data.sections.is_empty(), "sections stay verbatim");
        }
        // The same name repeated agrees and still lifts.
        let html = "<!-- MOCK FIXTURE -->\
            <div data-mock-row=\"mentor-section\" data-title=\"A\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>\
            <div data-mock-row=\"mentor-section\" data-title=\"B\" \
                 data-fields=\"Mentor Name=Prof. Mock\"></div>";
        let data = parse_mentor(html, 0).expect("mentor parses");
        assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
    }
}
