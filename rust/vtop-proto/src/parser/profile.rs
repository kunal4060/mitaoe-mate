//! The student profile (`studentsRecord/StudentProfileAllView`).
//!
//! The page is a header card (photo, name, register number, VIT email,
//! program, school) and an accordion of label/value tables: personal,
//! educational, family, proctor and hostel information. The tables are read
//! generically, so their rows stay in VTOP's order and wording.

use super::html::{
    Attrs, Tag, Tags, decode_entities, find_element_end, find_first, for_each_element,
    for_each_row_cells,
};
use super::{is_hidden_element, without_templates, word_text};
use crate::types::{ProfileField, ProfileGroup, ProfileSection, StudentProfile};

pub fn parse_profile(html: &str, now_unix: u64) -> StudentProfile {
    // A profile section, photo or name parked in a `<template>` is
    // inert markup, not the student's record.
    let html = without_templates(html);
    let html = &*html;
    let header = header_fields(html);
    let header_value = |key: &str| {
        header
            .iter()
            // An empty first value (a label pair VTOP left blank) must
            // not mask a filled repeat of the same label.
            .find(|(label, value)| label.eq_ignore_ascii_case(key) && !value.trim().is_empty())
            .map_or_default(|(_, value)| value.clone())
    };
    let mut sections = Vec::new();
    for_each_element(
        html,
        |_, attrs| attrs.has_class("accordion-item"),
        |item| {
            let item_groups = groups(item.inner);
            if item_groups.is_empty() {
                return;
            }
            let title = find_first(item.inner, |_, attrs| attrs.has_class("accordion-header"))
                .map_or_default(|header| word_text(header.inner));
            sections.push(ProfileSection {
                title,
                groups: item_groups,
            });
        },
    );

    let mut name = header_name(html);
    if name.is_empty() {
        name = field(&sections, "STUDENT NAME");
    }
    let mut registration_number = header_value("REGISTER NUMBER");
    if registration_number.is_empty() {
        registration_number = field(&sections, "Register Number");
    }

    StudentProfile {
        name,
        registration_number,
        vit_email: header_value("VIT EMAIL"),
        program: header_value("PROGRAM & BRANCH"),
        school: header_value("SCHOOL NAME"),
        photo: photo(html),
        sections,
        update_time: now_unix,
    }
}

fn is_alert_or_notice(attrs: Attrs<'_>) -> bool {
    attrs.eq_attr("role", "alert")
        || attrs.get_raw("class").is_some_and(|raw| {
            let decoded = decode_entities(raw);
            decoded.split_whitespace().any(|cls| {
                cls.eq_ignore_ascii_case("alert")
                    || cls.eq_ignore_ascii_case("notice")
                    || cls.eq_ignore_ascii_case("banner")
                    || cls
                        .get(..6)
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("alert-"))
            })
        })
}

fn looks_like_student_name(text: &str) -> bool {
    if text.is_empty() || text.len() > 100 {
        return false;
    }
    if text.contains(':') || text.contains('!') || text.contains('?') {
        return false;
    }
    // A year, a regno or an email in a short `<p>` is not a name, and
    // taking it would mask the STUDENT NAME field below.
    if text.contains('@')
        || text.bytes().any(|byte| byte.is_ascii_digit())
        || !text.chars().any(char::is_alphabetic)
    {
        return false;
    }
    if text.split_whitespace().count() > 10 {
        return false;
    }
    let first_word = text.split_whitespace().next().unwrap_or("");
    !(first_word.eq_ignore_ascii_case("note")
        || first_word.eq_ignore_ascii_case("notice")
        || first_word.eq_ignore_ascii_case("important"))
}

/// First short name `<p>` in the header area, skipping alerts, notices, and
/// accordion bodies so banners never mask the student's name.
fn header_name(html: &str) -> String {
    let mut tags = Tags::new(html);
    // Open elements and whether each is hidden: a name the page keeps
    // in a `display:none` block (or under one) is not the header name.
    let mut open: Vec<(&str, bool)> = Vec::new();
    while let Some(tok) = tags.next() {
        match tok {
            Tag::Start {
                name, attrs, after, ..
            } => {
                if is_alert_or_notice(attrs) || attrs.has_class("accordion-item") {
                    let (_, elem_end) = find_element_end(html, name, after);
                    tags.set_pos(elem_end);
                    continue;
                }
                if name.eq_ignore_ascii_case("p") {
                    let hidden =
                        is_hidden_element(attrs) || open.iter().any(|(_, hidden)| *hidden);
                    let (inner_end, elem_end) = find_element_end(html, name, after);
                    let inner = html.get(after..inner_end).unwrap_or("");
                    tags.set_pos(elem_end);
                    if !hidden {
                        let text = word_text(inner);
                        if looks_like_student_name(&text) {
                            return text;
                        }
                    }
                    continue;
                }
                if ![
                    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta",
                    "param", "source", "track", "wbr",
                ]
                .iter()
                .any(|void| name.eq_ignore_ascii_case(void))
                {
                    open.push((name, is_hidden_element(attrs)));
                }
            }
            Tag::End { name, .. } => {
                if let Some(at) = open
                    .iter()
                    .rposition(|(open_name, _)| open_name.eq_ignore_ascii_case(name))
                {
                    open.truncate(at);
                }
            }
        }
    }
    String::new()
}

/// The header card's `LABEL:` / value label pairs, keys without the colon.
fn header_fields(html: &str) -> Vec<(String, String)> {
    let mut labels = Vec::new();
    for_each_element(
        html,
        |tag, _| tag.eq_ignore_ascii_case("label"),
        |label| labels.push(word_text(label.inner)),
    );
    labels
        .windows(2)
        .filter_map(|pair| {
            let [key, value] = pair else {
                return None;
            };
            let key = key.strip_suffix(':')?.trim();
            (!value.ends_with(':')).then(|| (key.to_owned(), value.clone()))
        })
        .collect()
}

/// A section's rows: a lone (spanning) cell starts a new group, two or
/// more cells are a label and its value; anything after the value, like
/// the proctor's picture, is left out.
pub(crate) fn groups(html: &str) -> Vec<ProfileGroup> {
    let mut groups = vec![ProfileGroup {
        title: String::new(),
        fields: Vec::new(),
    }];
    for_each_row_cells(html, |_, cells| match cells {
        [title] => {
            let title = word_text(title);
            if !title.is_empty() {
                groups.push(ProfileGroup {
                    title,
                    fields: Vec::new(),
                });
            }
        }
        [label, value, ..] => {
            let label = word_text(label);
            if label.is_empty() {
                return;
            }
            if let Some(group) = groups.last_mut() {
                group.fields.push(ProfileField {
                    label,
                    value: word_text(value),
                });
            }
        }
        [] => {}
    });
    groups.retain(|group| !group.fields.is_empty());
    groups
}

/// The first value labelled `label` (any case) in any section. Table
/// labels carry the header card's trailing colon on some pages
/// (`STUDENT NAME:`), so it is not part of the label being matched.
fn field(sections: &[ProfileSection], label: &str) -> String {
    sections
        .iter()
        .flat_map(|section| &section.groups)
        .flat_map(|group| &group.fields)
        // An empty first value must not mask a filled repeat of the
        // same label, as in the header card lookup above.
        .find(|field| {
            !field.value.trim().is_empty()
                && field
                    .label
                    .trim()
                    .trim_end_matches(':')
                    .trim()
                    .eq_ignore_ascii_case(label)
        })
        .map_or_default(|field| field.value.clone())
}

/// The inline photo's base64, without the `data:...;base64,` prefix.
/// VTOP serves it as `data:null;base64,...` (no media type), so that
/// spelling counts alongside `data:image/...;base64,...`; the scheme,
/// media type and `base64` marker are case-insensitive.
fn photo(html: &str) -> String {
    // VTOP's own spelling is `data:null`, so it wins over a generic
    // inline `data:image/...` earlier in the page (a logo or icon is
    // not the student's photo); the generic form is the fallback.
    // Data that is not base64 at all is skipped, so a broken inline
    // image does not mask a later real photo.
    fn is_base64(data: &str) -> bool {
        let bytes = data.as_bytes();
        if bytes.is_empty() || bytes.len() % 4 == 1 {
            return false;
        }
        let padding = bytes.iter().rev().take_while(|byte| **byte == b'=').count();
        padding <= 2
            && bytes
                .get(..bytes.len() - padding)
                .unwrap_or_default()
                .iter()
                .all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'-' | b'_')
                })
    }

    let mut fallback = String::new();
    for tok in Tags::new(html) {
        if let Tag::Start { name, attrs, .. } = tok
            && name.eq_ignore_ascii_case("img")
            && let Some(src) = attrs.get("src")
            && let Some((header, data)) = src.split_once(',')
        {
            let mut parts = header.split(';');
            let media_type = parts.next().unwrap_or_default().trim();
            let is_vtop_photo = media_type.eq_ignore_ascii_case("data:null");
            let is_image = media_type
                .get(..11)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:image/"));
            if (is_vtop_photo || is_image)
                && parts.any(|part| part.trim().eq_ignore_ascii_case("base64"))
            {
                let data: String = data.chars().filter(|c| !c.is_whitespace()).collect();
                if is_base64(&data) {
                    if is_vtop_photo {
                        return data;
                    }
                    if fallback.is_empty() {
                        fallback = data;
                    }
                }
            }
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_header_groups_and_photo() {
        let html = r#"<div><img src="data:null;base64,/9j/AB C=" /><p> JANE DOE </p>
            <label>REGISTER NUMBER:</label> <label>24ABC0001</label>
            <label>PROGRAM &amp; BRANCH:</label> <label>BTECH - CSE</label></div>
            <div class="accordion-item"><h2 class="accordion-header"><button><strong>PERSONAL
              INFORMATION</strong></button></h2><table>
              <tr><td>BLOOD GROUP</td><td colspan="2">O+</td></tr>
              <tr><td colspan="3">CURRENT ADDRESS</td></tr>
              <tr><td>CITY</td><td>GUNTUR</td><td></td></tr></table></div>
            <div class="accordion-item"><h2 class="accordion-header">EMPTY</h2></div>"#;
        let profile = parse_profile(html, 0);
        assert_eq!(profile.name, "JANE DOE");
        assert_eq!(profile.registration_number, "24ABC0001");
        assert_eq!(profile.program, "BTECH - CSE");
        assert_eq!(profile.photo, "/9j/ABC=");
        assert_eq!(profile.sections.len(), 1);
        let section = &profile.sections[0];
        assert_eq!(section.title, "PERSONAL INFORMATION");
        assert_eq!(section.groups.len(), 2);
        assert_eq!(section.groups[0].fields[0].value, "O+");
        assert_eq!(section.groups[1].title, "CURRENT ADDRESS");
        assert_eq!(section.groups[1].fields[0].label, "CITY");
        // The data-URL spelling is case-insensitive, and an empty inline
        // image does not mask a later photo.
        let upper = parse_profile(
            r#"<img src="data:image/png;base64," /><img src="DATA:NULL;BASE64,/9j/XYZ=" />"#,
            0,
        );
        assert_eq!(upper.photo, "/9j/XYZ=");
    }

    #[test]
    fn ignores_alert_and_note_paragraphs_when_finding_student_name() {
        let with_banners = r#"
            <div class="alert alert-info"><p>Please verify your details.</p></div>
            <p class="notice">Scheduled maintenance tonight</p>
            <p>Note: Contact your proctor if any detail is wrong.</p>
            <p>This is a very long informational paragraph explaining the university profile update policy and how students should contact their mentors for corrections.</p>
            <div><p>ALICE SMITH</p></div>
        "#;
        let profile = parse_profile(with_banners, 0);
        assert_eq!(profile.name, "ALICE SMITH");

        let fallback_to_table = r#"
            <div class="alert alert-warning"><p>Update your phone number</p></div>
            <p>NOTE: Profile editing closes Friday.</p>
            <div class="accordion-item">
                <h2 class="accordion-header">PERSONAL INFORMATION</h2>
                <p>Table intro text</p>
                <table><tr><td>STUDENT NAME</td><td>BOB JONES</td></tr></table>
            </div>
        "#;
        let profile = parse_profile(fallback_to_table, 0);
        assert_eq!(profile.name, "BOB JONES");
    }

    #[test]
    fn header_value_lookup_is_case_insensitive() {
        let html = r#"
            <div>
                <p>JANE DOE</p>
                <label>Register Number:</label><label>24ABC0001</label>
                <label>Vit Email:</label><label>jane@vitapstudent.ac.in</label>
                <label>Program &amp; Branch:</label><label>BTECH - CSE</label>
                <label>School Name:</label><label>SCOPE</label>
            </div>
        "#;
        let profile = parse_profile(html, 0);
        assert_eq!(profile.registration_number, "24ABC0001");
        assert_eq!(profile.vit_email, "jane@vitapstudent.ac.in");
        assert_eq!(profile.program, "BTECH - CSE");
        assert_eq!(profile.school, "SCOPE");
    }

    #[test]
    fn empty_header_value_and_non_name_paragraphs_do_not_mask_real_fields() {
        let html = r#"
            <p>2026-27</p><p>jane.24abc0001@vitapstudent.ac.in</p>
            <label>REGISTER NUMBER:</label><label></label>
            <label>REGISTER NUMBER:</label><label>24ABC0001</label>
            <div class="accordion-item">
                <h2 class="accordion-header">PERSONAL INFORMATION</h2>
                <table><tr><td>STUDENT NAME:</td><td>JANE DOE</td></tr></table>
            </div>
        "#;
        let profile = parse_profile(html, 0);
        assert_eq!(profile.name, "JANE DOE");
        assert_eq!(profile.registration_number, "24ABC0001");
    }

    #[test]
    fn vtop_photo_beats_an_earlier_inline_logo_and_broken_data_is_skipped() {
        let html = r#"<img src="data:image/png;base64,iVBORw0KGgo=" />
            <img src="data:null;base64,not!base64" />
            <img src="data:null;base64,/9j/XYZ=" />"#;
        assert_eq!(parse_profile(html, 0).photo, "/9j/XYZ=");
        // The generic inline image is still the fallback on its own.
        let html = r#"<img src="data:image/png;base64,iVBORw0KGgo=" />"#;
        assert_eq!(parse_profile(html, 0).photo, "iVBORw0KGgo=");
    }

    #[test]
    fn template_and_hidden_names_do_not_mask_the_student() {
        let html = r#"
            <template><p>STALE NAME</p>
              <div class="accordion-item"><h2 class="accordion-header">OLD</h2>
              <table><tr><td>STUDENT NAME</td><td>STALE NAME</td></tr></table></div>
            </template>
            <div style="display:none"><p>HIDDEN NAME</p></div>
            <p class="d-none">ALSO HIDDEN</p>
            <div class="accordion-item">
                <h2 class="accordion-header">PERSONAL INFORMATION</h2>
                <table>
                  <tr><td>STUDENT NAME</td><td></td></tr>
                  <tr><td>STUDENT NAME</td><td>JANE DOE</td></tr>
                </table>
            </div>
        "#;
        let profile = parse_profile(html, 0);
        assert_eq!(profile.name, "JANE DOE");
        assert_eq!(profile.sections.len(), 1);
        assert_eq!(profile.sections[0].title, "PERSONAL INFORMATION");
    }
}
