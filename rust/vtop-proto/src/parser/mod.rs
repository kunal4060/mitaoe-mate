//! HTML parsers for VTOP pages. Each takes the raw page and returns the
//! typed data from [`crate::types`]; none of them touch the network.
//!
//! Parsers never panic on unexpected markup: rows that do not have the
//! expected shape are skipped and missing cells read as empty strings.

pub mod attendance;
pub mod biometric;
pub mod calendar;
pub mod course_page;
pub mod exam_schedule;
pub mod grade_history;
pub mod grades;
pub mod hostel;
pub(crate) mod html;
pub mod marks;
pub mod mentor;
pub mod page;
pub mod profile;
pub mod timetable;

pub(crate) use html::{compact_cell, compact_text, word_cell, word_text};

/// Not rendered: the `hidden` attribute, Bootstrap/Tailwind's hiding
/// classes, or an inline `display:none` / `visibility:hidden|collapse`.
/// A banner or OTP block the page keeps in the DOM but does not show is
/// not a message to the student.
pub(crate) fn is_hidden_element(attrs: html::Attrs<'_>) -> bool {
    if attrs.has("hidden") || attrs.has_class("d-none") || attrs.has_class("hidden") {
        return true;
    }
    attrs.get("style").is_some_and(|style| {
        let compact: String = style
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_lowercase();
        compact.contains("display:none")
            || compact.contains("visibility:hidden")
            || compact.contains("visibility:collapse")
    })
}

/// The page with every `<template>` block removed. Template content is
/// inert — never rendered, submitted or shown — so a stale form, alert,
/// table or profile section parked in one must not invent data. Script,
/// style and comment contents are already skipped by [`html::Tags`], so a
/// `<template>` spelled inside one of those is left alone. An unclosed
/// template swallows the rest of the page, as it does in a browser.
pub(crate) fn without_templates(page: &str) -> std::borrow::Cow<'_, str> {
    let mut depth = 0usize;
    let mut kept_end = 0usize;
    let mut kept: Option<String> = None;
    for tok in html::Tags::new(page) {
        match tok {
            html::Tag::Start { name, start, .. }
                if name.eq_ignore_ascii_case("template") =>
            {
                if depth == 0 {
                    let out = kept.get_or_insert_with(|| String::with_capacity(page.len()));
                    out.push_str(page.get(kept_end..start).unwrap_or(""));
                }
                depth += 1;
            }
            html::Tag::End { name, after, .. }
                if name.eq_ignore_ascii_case("template") && depth > 0 =>
            {
                depth -= 1;
                if depth == 0 {
                    kept_end = after;
                }
            }
            _ => {}
        }
    }
    match kept {
        None => std::borrow::Cow::Borrowed(page),
        Some(mut out) => {
            if depth == 0 {
                out.push_str(page.get(kept_end..).unwrap_or(""));
            }
            std::borrow::Cow::Owned(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_td(html_src: &str) -> String {
        let cell = html::find_first(html_src, |tag, _| tag.eq_ignore_ascii_case("td")).expect("td");
        format!("{}|{}", compact_text(cell.inner), word_text(cell.inner))
    }

    #[test]
    fn text_helpers_match_the_original_cleanup() {
        assert_eq!(
            first_td("<table><tr><td>\t Data\tStructures \n</td></tr></table>"),
            "DataStructures|Data Structures"
        );
        assert_eq!(
            first_td("<table><tr><td><b>A</b>  <i>B</i></td></tr></table>"),
            "A  B|A B"
        );
    }

    #[test]
    fn template_content_is_inert() {
        assert_eq!(
            without_templates("a<template><p>stale</p><template>x</template></template>b"),
            "ab"
        );
        assert_eq!(without_templates("a<template>stale"), "a");
        // Spelled inside a script or comment, it is not a template at all.
        let script = "<script>var s = '<template>';</script>ok";
        assert_eq!(without_templates(script), script);
        assert_eq!(without_templates("plain"), "plain");
    }
}
