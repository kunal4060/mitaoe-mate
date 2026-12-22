//! Mentor-Mentee tab parser (`parsers::mentor`): recon-verified tab,
//! unverified columns, so generic sections verbatim and `mentor_name`
//! lifted only from a plainly labelled field (docs/ERP-DATA-LAYER.md,
//! `mentor` page). Blank values are absent, conflicting duplicates are
//! ambiguous identity (withheld, never first-wins), and section drift
//! fails loudly naming the `mentor` page — not the shared
//! student-detail helper.

use erp_proto::error::ErpError;
use erp_proto::parsers::mentor::{self, parse_mentor};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn section(title: &str, fields: &str) -> String {
    format!(
        "<div data-mock-row=\"mentor-section\" data-title=\"{title}\" \
         data-fields=\"{fields}\"></div>"
    )
}

fn assert_mentor_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, .. }) => {
            assert_eq!(page, "mentor", "drift must name the mentor page");
        }
        other => panic!("expected mentor layout drift, got {other:?}"),
    }
}

#[test]
fn page_name_and_fetched_at_pass_through() {
    assert_eq!(mentor::PAGE, "mentor");
    let html = format!(
        "{MARKER}{}",
        section(
            "Mentor-Mentee",
            "Mentor Name=Prof. Mock;Department=Mock Dept"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
    // Sections stay verbatim: title and every field, in order.
    assert_eq!(data.sections.len(), 1);
    assert_eq!(data.sections[0].title, "Mentor-Mentee");
    let fields: Vec<(&str, &str)> = data.sections[0]
        .fields
        .iter()
        .map(|f| (f.label.as_str(), f.value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [("Mentor Name", "Prof. Mock"), ("Department", "Mock Dept")]
    );
}

#[test]
fn marker_only_page_is_empty_not_drift() {
    let data = parse_mentor(MARKER, NOW).expect("empty mentor page parses");
    assert_eq!(data.mentor_name, None);
    assert!(data.sections.is_empty());
}

#[test]
fn explicit_mentor_name_beats_bare_mentor_anywhere() {
    // Bare "Mentor" first (may name a role/department), explicit later.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Mock Department"),
        section("B", "Mentor Name=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Explicit first, bare later: still the explicit name.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock"),
        section("B", "Mentor=Mock Department")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // A conflict among bare "Mentor" values is irrelevant once an
    // explicit "Mentor Name" exists.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock;Mentor=Dept One"),
        section("B", "Mentor=Dept Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
}

#[test]
fn blank_values_are_absent_never_some_empty() {
    // Blank explicit name must not shadow a real name later.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=;Department=Mock"),
        section("B", "Mentor Name=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Blank explicit name everywhere falls through to a real bare one.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=  ;Department=Mock"),
        section("B", "Mentor=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Only blanks (with a real unrelated field keeping the section
    // alive): no lifted name, never `Some("")`.
    let html = format!(
        "{MARKER}{}",
        section("A", "Mentor Name=;Mentor= ;Department=Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections.len(), 1, "section itself stays verbatim");
}

#[test]
fn conflicting_names_are_withheld_never_first_wins() {
    // Conflicting explicit names across sections: withheld, and no
    // fall-through to the bare label (which may name a department).
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. One;Mentor=Mock Department"),
        section("B", "Mentor Name=Prof. Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections.len(), 2, "sections stay verbatim");

    // Conflicting explicit names within one section, blank between
    // them does not reset the conflict.
    let html = format!(
        "{MARKER}{}",
        section(
            "A",
            "Mentor Name=Prof. One;Mentor Name=;Mentor Name=Prof. Two"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);

    // Conflicting bare "Mentor" values with no explicit name: also
    // ambiguous, withheld rather than first-wins.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Prof. One"),
        section("B", "Mentor=Prof. Two")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
}

#[test]
fn agreeing_duplicates_and_label_case_still_lift() {
    // Same name repeated (padding trimmed) agrees.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor Name=Prof. Mock"),
        section("B", "Mentor Name=  Prof. Mock  ")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Label match is trim + ASCII case-insensitive, like the rest of
    // the crate's generic-field lookups.
    let html = format!("{MARKER}{}", section("A", " mentor name =Prof. Mock"));
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));

    // Bare label alone, agreeing duplicates: lifts.
    let html = format!(
        "{MARKER}{}{}",
        section("A", "Mentor=Prof. Mock"),
        section("B", "Mentor=Prof. Mock")
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name.as_deref(), Some("Prof. Mock"));
}

#[test]
fn unlabelled_or_similar_fields_do_not_lift_a_name() {
    // No plainly-labelled mentor field: sections carry the data, the
    // lifted name stays `None` (columns are unverified — no guessing).
    let html = format!(
        "{MARKER}{}",
        section(
            "A",
            "Mentee=Mock Student;Department=Mock;Mentor Email=mock@example.invalid"
        )
    );
    let data = parse_mentor(&html, NOW).expect("mentor parses");
    assert_eq!(data.mentor_name, None);
    assert_eq!(data.sections[0].fields.len(), 3);
}

#[test]
fn section_drift_fails_loudly_naming_the_mentor_page() {
    // No mock marker (e.g. a login bounce / real layout): drift.
    assert_mentor_layout(parse_mentor("<html><body>Sign in</body></html>", NOW));
    // Section without a title.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}<div data-mock-row=\"mentor-section\" \
             data-fields=\"Mentor Name=Prof. Mock\"></div>"
        ),
        NOW,
    ));
    // Section with no fields at all.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}<div data-mock-row=\"mentor-section\" \
             data-title=\"Mentor-Mentee\"></div>"
        ),
        NOW,
    ));
    // Section whose values are all blank: a blank card, not data.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}",
            section("Mentor-Mentee", "Mentor Name=;Department=  ")
        ),
        NOW,
    ));
    // Malformed field (no '=') and empty label.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}",
            section("Mentor-Mentee", "Mentor Name Prof. Mock")
        ),
        NOW,
    ));
    assert_mentor_layout(parse_mentor(
        &format!("{MARKER}{}", section("Mentor-Mentee", "=Prof. Mock")),
        NOW,
    ));
    // One good section does not rescue a drifting second section.
    assert_mentor_layout(parse_mentor(
        &format!(
            "{MARKER}{}{}",
            section("A", "Mentor Name=Prof. Mock"),
            section("B", "Department=")
        ),
        NOW,
    ));
}
