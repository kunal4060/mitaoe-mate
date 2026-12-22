//! Course Registered tab parser contracts (`parsers::course_registered`).
//!
//! Recon-verified columns (docs/ERP-DATA-LAYER.md): Code, Name,
//! Credits, Audit/Honor/Backlog flags, Type, Session, Semester, plus
//! a Registration Slip affordance. Fixtures are MOCK (invented values
//! encoding the verified columns; no real student data, no payment
//! surface — the slip is an availability flag only).
//!
//! Pinned here: absent optionals are `None`, never invented; a
//! recognised-but-empty page is `Ok` empty (the cache guard's
//! `ExpectedNonEmpty` policy decides storage), while an unrecognised
//! body is a typed layout error; credits/flags are strict; and the
//! identity fields (course code, session, semester) refuse control
//! characters instead of filing rows under an unusable identity.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::course_registered::{PAGE, parse_course_registered};
use erp_proto::term::MAX_TERM_LABEL_CHARS;
use erp_proto::types::CourseType;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";
const BARE: &str = "data-code=\"MOCK301\" data-name=\"Mock Data Structures\"";

fn page(body_attrs: &str, rows: &str) -> String {
    format!("{MARKER}<body {body_attrs}><table>{rows}</table></body>")
}

fn row(attrs: &str) -> String {
    format!("<tr data-mock-row=\"registered-course\" {attrs}></tr>")
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) -> String {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, PAGE, "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for {PAGE}, got {other:?}"),
    }
}

#[test]
fn fixture_rows_flags_terms_and_slip_parse_in_order() {
    let data = parse_course_registered(include_str!("../fixtures/course_registered.html"), NOW)
        .expect("mock course registered parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert!(data.registration_slip_available);
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(
        codes,
        ["MOCK301", "MOCK303", "MOCK305", "MOCK201", "MOCK306"],
        "row order is the ERP's order, never re-sorted"
    );
    // The backlog row keeps its own (earlier) term: page term must
    // not overwrite per-row session/semester.
    let backlog = &data.courses[3];
    assert!(backlog.is_backlog);
    assert_eq!(backlog.semester.as_deref(), Some("Sem 4"));
    // A printed 0 credits (audit course) is data, distinct from an
    // unprinted credits column.
    assert_eq!(data.courses[4].credits, Some(0.0));
    assert!(data.courses[4].is_audit);
    assert!(!pagespec::COURSE_REGISTERED.is_empty(&data));
}

#[test]
fn absent_optionals_are_none_never_invented() {
    let data = parse_course_registered(&page("", &row(BARE)), NOW).expect("bare row parses");
    assert_eq!(data.session, None);
    assert_eq!(data.semester, None);
    assert!(!data.registration_slip_available);
    let course = &data.courses[0];
    assert_eq!(
        course.credits, None,
        "unprinted credits are unknown, never 0"
    );
    assert_eq!(course.course_type, None);
    assert_eq!(course.session, None);
    assert_eq!(course.semester, None);
    assert!(!course.is_audit && !course.is_honor && !course.is_backlog);
}

#[test]
fn blank_optionals_are_absent_not_values() {
    let attrs = format!(
        "{BARE} data-credits=\"  \" data-type=\" \" data-session=\"\" \
         data-semester=\"  \" data-audit=\" \""
    );
    let data = parse_course_registered(
        &page(
            "data-mock-session=\" \" data-mock-registration-slip=\" \"",
            &row(&attrs),
        ),
        NOW,
    )
    .expect("blank optionals parse as absent");
    assert_eq!(data.session, None);
    assert!(!data.registration_slip_available);
    let course = &data.courses[0];
    assert_eq!(course.credits, None);
    assert_eq!(
        course.course_type, None,
        "blank type is no type, not Other(\"\")"
    );
    assert_eq!(course.session, None);
    assert_eq!(course.semester, None);
    assert!(!course.is_audit);
}

#[test]
fn empty_page_is_ok_empty_unrecognised_body_is_failure() {
    // Recognised layout, zero rows: legitimately parseable empty.
    // `ExpectedNonEmpty` in the cache guard — not the parser — is
    // what refuses to store this over good data.
    let data = parse_course_registered(
        &page(
            "data-mock-session=\"2026-27\" data-mock-semester=\"Sem 5\" \
             data-mock-registration-slip=\"true\"",
            "",
        ),
        NOW,
    )
    .expect("recognised empty page parses");
    assert!(data.courses.is_empty());
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert!(data.registration_slip_available);
    assert!(pagespec::COURSE_REGISTERED.is_empty(&data));

    // No recognised layout at all is failure, never empty data.
    assert_layout(parse_course_registered("", NOW));
    assert_layout(parse_course_registered(
        "<html><body>Please sign in</body></html>",
        NOW,
    ));
}

#[test]
fn code_and_name_are_required_and_trimmed() {
    for attrs in [
        "data-name=\"Mock\"",
        "data-code=\"  \" data-name=\"Mock\"",
        "data-code=\"MOCK301\"",
        "data-code=\"MOCK301\" data-name=\"  \"",
    ] {
        assert_layout(parse_course_registered(&page("", &row(attrs)), NOW));
    }
    let data = parse_course_registered(
        &page(
            "",
            &row("data-code=\"  MOCK301 \" data-name=\"  Mock Data Structures \""),
        ),
        NOW,
    )
    .expect("padded code/name parse");
    assert_eq!(data.courses[0].course_code, "MOCK301");
    assert_eq!(data.courses[0].course_name, "Mock Data Structures");
}

#[test]
fn course_code_control_character_is_drift_and_never_echoed() {
    let attrs = "data-code=\"MOCK\u{7}301\" data-name=\"Mock\"";
    let detail = assert_layout(parse_course_registered(&page("", &row(attrs)), NOW));
    assert!(
        !detail.chars().any(char::is_control),
        "error must not echo the control character: {detail:?}"
    );
}

#[test]
fn term_label_control_characters_are_drift() {
    // Session/semester key the term-scoped cache and `TermKey::new`
    // refuses controls: a label carrying one is drift on the row
    // and on the page alike, never stored identity.
    let bad = "Sem\u{7}5";
    for html in [
        page("", &row(&format!("{BARE} data-session=\"{bad}\""))),
        page("", &row(&format!("{BARE} data-semester=\"{bad}\""))),
        page(&format!("data-mock-session=\"{bad}\""), &row(BARE)),
        page(&format!("data-mock-semester=\"{bad}\""), &row(BARE)),
        // Even with zero rows, a malformed page term is failure,
        // not an empty page.
        page(&format!("data-mock-semester=\"{bad}\""), ""),
    ] {
        let detail = assert_layout(parse_course_registered(&html, NOW));
        assert!(
            !detail.chars().any(char::is_control),
            "error must not echo the control character: {detail:?}"
        );
    }
}

#[test]
fn term_label_length_is_capped_at_the_term_key_limit() {
    let at_cap = "S".repeat(MAX_TERM_LABEL_CHARS);
    let over_cap = "S".repeat(MAX_TERM_LABEL_CHARS + 1);
    let data = parse_course_registered(
        &page("", &row(&format!("{BARE} data-semester=\"{at_cap}\""))),
        NOW,
    )
    .expect("label at the TermKey cap parses");
    assert_eq!(data.courses[0].semester.as_deref(), Some(at_cap.as_str()));
    assert_layout(parse_course_registered(
        &page("", &row(&format!("{BARE} data-semester=\"{over_cap}\""))),
        NOW,
    ));
    assert_layout(parse_course_registered(
        &page(&format!("data-mock-session=\"{over_cap}\""), &row(BARE)),
        NOW,
    ));
}

#[test]
fn credits_are_strict_plain_decimal() {
    for (raw, expected) in [
        ("4", 4.0),
        ("1.5", 1.5),
        (".5", 0.5),
        ("0", 0.0),
        (" 3 ", 3.0),
    ] {
        let data = parse_course_registered(
            &page("", &row(&format!("{BARE} data-credits=\"{raw}\""))),
            NOW,
        )
        .expect("plain decimal credits parse");
        assert_eq!(data.courses[0].credits, Some(expected), "credits {raw:?}");
    }
    // -0 normalises to +0.0: a negative-zero credit must not store
    // or render as negative.
    let data =
        parse_course_registered(&page("", &row(&format!("{BARE} data-credits=\"-0\""))), NOW)
            .expect("-0 credits parse");
    assert_eq!(
        data.courses[0].credits.map(f32::to_bits),
        Some(0.0f32.to_bits())
    );
    // A drifted column must not coerce: sign, exponent, NaN/inf,
    // comma decimal, words, or a digit string that overflows f32.
    for raw in [
        "-1",
        "+4",
        "1e1",
        "NaN",
        "inf",
        "4,5",
        "four",
        "4.5.6",
        ".",
        "999999999999999999999999999999999999999999",
    ] {
        assert_layout(parse_course_registered(
            &page("", &row(&format!("{BARE} data-credits=\"{raw}\""))),
            NOW,
        ));
    }
}

#[test]
fn flags_use_the_bool_vocabulary_and_drift_loudly() {
    for (raw, expected) in [
        ("true", true),
        ("yes", true),
        ("1", true),
        ("TRUE", true),
        ("false", false),
        ("no", false),
        ("0", false),
    ] {
        let data = parse_course_registered(
            &page("", &row(&format!("{BARE} data-honor=\"{raw}\""))),
            NOW,
        )
        .expect("bool flag parses");
        assert_eq!(data.courses[0].is_honor, expected, "flag {raw:?}");
    }
    for flag in ["audit", "honor", "backlog"] {
        assert_layout(parse_course_registered(
            &page("", &row(&format!("{BARE} data-{flag}=\"maybe\""))),
            NOW,
        ));
    }
    // Flags are carried as printed: no invented mutual exclusion
    // between Audit/Honor/Backlog (recon does not verify one).
    let data = parse_course_registered(
        &page(
            "",
            &row(&format!("{BARE} data-audit=\"true\" data-backlog=\"true\"")),
        ),
        NOW,
    )
    .expect("combined flags parse as printed");
    assert!(data.courses[0].is_audit && data.courses[0].is_backlog);
}

#[test]
fn course_type_maps_known_labels_and_keeps_unknown_verbatim() {
    for (raw, expected) in [
        ("Theory", CourseType::Theory),
        ("theory", CourseType::Theory),
        ("Lab", CourseType::Lab),
        ("Laboratory", CourseType::Lab),
        ("Practical", CourseType::Lab),
        (" Tutorial ", CourseType::Other("Tutorial".to_string())),
    ] {
        let data =
            parse_course_registered(&page("", &row(&format!("{BARE} data-type=\"{raw}\""))), NOW)
                .expect("typed row parses");
        assert_eq!(data.courses[0].course_type, Some(expected), "type {raw:?}");
    }
}

#[test]
fn registration_slip_is_an_availability_flag_only() {
    for (body_attrs, expected) in [
        ("", false),
        ("data-mock-registration-slip=\"true\"", true),
        ("data-mock-registration-slip=\"yes\"", true),
        ("data-mock-registration-slip=\"1\"", true),
        ("data-mock-registration-slip=\"false\"", false),
        ("data-mock-registration-slip=\"0\"", false),
    ] {
        let data =
            parse_course_registered(&page(body_attrs, &row(BARE)), NOW).expect("slip flag parses");
        assert_eq!(
            data.registration_slip_available, expected,
            "slip {body_attrs:?}"
        );
    }
    // A malformed affordance is drift, with or without rows — never
    // silently read as unavailable.
    assert_layout(parse_course_registered(
        &page("data-mock-registration-slip=\"maybe\"", &row(BARE)),
        NOW,
    ));
    assert_layout(parse_course_registered(
        &page("data-mock-registration-slip=\"maybe\"", ""),
        NOW,
    ));
}

#[test]
fn conflicting_page_term_is_unknown_never_first_wins() {
    let conflict = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\">\
         <div data-mock-semester=\"Sem 6\"></div>{}</body>",
        row(BARE)
    );
    let data = parse_course_registered(&conflict, NOW).expect("rows still parse");
    assert_eq!(data.semester, None, "conflicting duplicates are ambiguous");
    assert_eq!(data.courses.len(), 1);

    let agreeing = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\">\
         <div data-mock-semester=\" Sem 5 \"></div>{}</body>",
        row(BARE)
    );
    let data = parse_course_registered(&agreeing, NOW).expect("agreeing duplicates parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
}

#[test]
fn duplicate_identity_attribute_on_a_row_is_drift() {
    // Both codes on one row: ambiguous identity, never first-wins.
    let attrs = "data-code=\"MOCK301\" data-code=\"MOCK302\" data-name=\"Mock\"";
    assert_layout(parse_course_registered(&page("", &row(attrs)), NOW));
}
