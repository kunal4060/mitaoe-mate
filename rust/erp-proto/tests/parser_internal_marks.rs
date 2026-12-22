//! Dedicated internal-marks (course table) parser tests.
//!
//! Recon contract (docs/ERP-DATA-LAYER.md): the Internal Marks tab is
//! a **course table**; the component-wise columns (Assessment Type,
//! Obtained, Max) are the row popup's grain (`internal_marks_detail`),
//! and no assessment scheme or maxima are assumed. So this parser
//! carries course code/name plus the semester/session term labels and
//! leaves `components` empty — an unfetched popup is *unknown* marks,
//! never a fabricated component and never an obtained total of 0
//! (`obtained_total() == None`, exactly as an unposted component's
//! `obtained` stays `None` in the popup, distinct from a posted 0).
//! The course code is identity (it keys the popup request), so a
//! missing/blank/control-carrying code is layout drift; semester and
//! session are term identity for the term-scoped cache, so a
//! present-but-malformed label is drift too, while an absent one
//! stays `None`. A body without the recognised layout marker fails
//! loudly instead of parsing as an empty course list. Payment is out
//! of scope entirely: payment affordances on a drifted/hostile page
//! are never parsed or stored.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::{internal_marks, internal_marks_detail};
use erp_proto::term::MAX_TERM_LABEL_CHARS;
use erp_proto::types::InternalMarksData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn parse(html: &str) -> Result<InternalMarksData, ErpError> {
    internal_marks::parse_internal_marks(html, NOW)
}

fn course_row(code: &str, name: Option<&str>) -> String {
    match name {
        Some(name) => format!(
            "<tr data-mock-row=\"internal-marks-course\" data-code=\"{code}\" \
             data-name=\"{name}\"></tr>"
        ),
        None => format!("<tr data-mock-row=\"internal-marks-course\" data-code=\"{code}\"></tr>"),
    }
}

fn assert_layout(html: &str) -> String {
    match parse(html) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "internal_marks", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for internal_marks, got {other:?}"),
    }
}

#[test]
fn fixture_course_table_exact_spec_identity_and_no_components() {
    let data = parse(include_str!("../fixtures/internal_marks.html")).expect("fixture parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.fetched_at_unix, NOW);
    let rows: Vec<(&str, Option<&str>)> = data
        .courses
        .iter()
        .map(|c| (c.course_code.as_str(), c.course_name.as_deref()))
        .collect();
    assert_eq!(
        rows,
        [
            ("MOCK301", Some("Mock Data Structures")),
            ("MOCK302", Some("Mock Operating Systems")),
            ("MOCK303", Some("Mock DS Lab")),
        ],
        "printed order, verbatim code/name"
    );
    for course in &data.courses {
        // Popup grain not fetched yet: no components, and the total
        // is unknown — never a fake 0.
        assert!(course.components.is_empty());
        assert_eq!(course.obtained_total(), None);
    }
    assert!(!pagespec::INTERNAL_MARKS.is_empty(&data));
    assert_eq!(internal_marks::PAGE, "internal_marks");
    assert_eq!(pagespec::INTERNAL_MARKS.name, internal_marks::PAGE);
    assert_eq!(pagespec::INTERNAL_MARKS.cache_file, "internal_marks.json");
    assert!(pagespec::INTERNAL_MARKS.args.is_empty());
}

#[test]
fn assessment_obtained_max_are_popup_grain_never_invented_on_course_rows() {
    // Even if a drifted course row (or stray popup rows on the same
    // body) carries Assessment/Obtained/Max values — including a
    // printed obtained of 0 — the course table must not absorb them
    // into components or a total. No scheme is assumed from them.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\">\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\" \
         data-name=\"Mock DS\" data-assessment-type=\"Mock A1\" \
         data-obtained=\"0\" data-max=\"10\"></tr>\
         <tr data-mock-row=\"internal-mark-component\" \
         data-assessment-type=\"Mock A1\" data-obtained=\"8\" data-max=\"10\"></tr>\
         </body>"
    );
    let data = parse(&html).expect("course table parses");
    assert_eq!(data.courses.len(), 1, "popup rows are not courses");
    assert!(data.courses[0].components.is_empty());
    assert_eq!(
        data.courses[0].obtained_total(),
        None,
        "absent components are unknown, never 0"
    );
}

#[test]
fn popup_join_absent_obtained_is_not_zero_posted_zero_is_zero() {
    // The table's course code is the popup identity: joining the
    // detail fixture onto its course gives Assessment/Obtained/Max
    // verbatim, the unposted component (obtained absent) does not
    // drag the total, and it stays distinct from a posted 0.
    let table = parse(include_str!("../fixtures/internal_marks.html")).expect("table parses");
    let detail = internal_marks_detail::parse_internal_marks_detail(
        include_str!("../fixtures/internal_marks_detail.html"),
        NOW,
    )
    .expect("popup parses");
    assert_eq!(detail.course_code, table.courses[0].course_code);
    let mut joined = table.courses[0].clone();
    joined.components = detail.components;
    let triples: Vec<(&str, Option<f32>, Option<f32>)> = joined
        .components
        .iter()
        .map(|m| (m.assessment_type.as_str(), m.obtained, m.max))
        .collect();
    assert_eq!(
        triples,
        [
            ("Mock Assessment 1", Some(8.0), Some(10.0)),
            ("Mock Assessment 2", None, Some(10.0)),
            ("Mock Mid Term", Some(15.5), Some(20.0)),
        ]
    );
    assert_eq!(joined.obtained_total(), Some(23.5));

    // Only-unposted vs only-posted-0: None vs Some(0.0), never merged.
    for (obtained_attr, expected) in [("", None), (" data-obtained=\"0\"", Some(0.0))] {
        let page = format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\">\
             <tr data-mock-row=\"internal-mark-component\" \
             data-assessment-type=\"Mock A1\"{obtained_attr} data-max=\"10\"></tr></body>"
        );
        let detail =
            internal_marks_detail::parse_internal_marks_detail(&page, NOW).expect("popup parses");
        let mut course = table.courses[0].clone();
        course.components = detail.components;
        assert_eq!(course.obtained_total(), expected);
    }
}

#[test]
fn recognised_empty_is_empty_unrecognised_body_is_drift() {
    let data = parse(MARKER).expect("recognised empty parses");
    assert!(data.courses.is_empty());
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.fetched_at_unix, NOW, "empty still carries the stamp");
    assert!(pagespec::INTERNAL_MARKS.is_empty(&data));

    // No marker (real ERP body / login bounce / truncation): failure,
    // never a silent empty course list over good cache.
    for html in [
        "",
        "<html><body>login</body></html>",
        "<tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\"></tr>",
    ] {
        assert_layout(html);
    }
}

#[test]
fn course_code_is_required_identity_and_one_bad_row_poisons_page() {
    for row in [
        "<tr data-mock-row=\"internal-marks-course\" data-name=\"Mock DS\"></tr>".to_string(),
        course_row("", Some("Mock DS")),
        course_row("   ", Some("Mock DS")),
        course_row("\t\n", Some("Mock DS")),
        // Duplicate identity attribute: ambiguous, never first-wins.
        "<tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\" \
         data-code=\"MOCK302\"></tr>"
            .to_string(),
    ] {
        assert_layout(&format!("{MARKER}{row}"));
    }

    // Control characters in the identity are drift and are never
    // echoed into the error (it is displayed/logged).
    let detail = assert_layout(&format!("{MARKER}{}", course_row("MOCK\u{7}301", None)));
    assert!(
        !detail.chars().any(char::is_control),
        "error must not echo the control character: {detail:?}"
    );

    // A good row beside a drifted one yields no partial payload.
    let html = format!(
        "{MARKER}{}{}",
        course_row("MOCK301", Some("Mock DS")),
        course_row("", Some("Mock OS"))
    );
    assert_layout(&html);
}

#[test]
fn code_and_name_trimmed_entities_decoded_name_optional() {
    let html = format!(
        "{MARKER}{}{}{}",
        course_row("  MOCK301  ", Some("  Mock Data &amp; Structures  ")),
        course_row("MOCK302", None),
        course_row("MOCK303", Some("   ")),
    );
    let data = parse(&html).expect("rows parse");
    assert_eq!(data.courses[0].course_code, "MOCK301");
    assert_eq!(
        data.courses[0].course_name.as_deref(),
        Some("Mock Data & Structures")
    );
    assert_eq!(data.courses[1].course_name, None, "absent name is None");
    assert_eq!(data.courses[2].course_name, None, "blank name is None");
}

#[test]
fn printed_order_and_duplicate_rows_preserved_no_sort_no_dedup() {
    let html = format!(
        "{MARKER}{}{}{}",
        course_row("MOCK303", Some("Mock DS Lab")),
        course_row("MOCK301", Some("Mock DS")),
        course_row("MOCK303", Some("Mock DS Lab")),
    );
    let data = parse(&html).expect("rows parse");
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(codes, ["MOCK303", "MOCK301", "MOCK303"]);
}

#[test]
fn semester_session_optional_trimmed_verbatim_conflict_is_unknown() {
    let row = course_row("MOCK301", None);
    // Absent / blank: None, never invented.
    for html in [
        format!("{MARKER}{row}"),
        format!("{MARKER}<body data-mock-semester=\"  \" data-mock-session=\"\">{row}</body>"),
    ] {
        let data = parse(&html).expect("bare term parses");
        assert_eq!(data.semester, None);
        assert_eq!(data.session, None);
    }
    // Padded agreeing duplicates are one label; case/interior kept.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"  Sem 5 \" data-mock-session=\"2026-27\">\
         <div data-mock-semester=\"Sem 5\"></div>{row}</body>"
    );
    let data = parse(&html).expect("agreeing term parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    // Conflicting duplicates are ambiguous: unknown, never first-wins.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\">\
         <div data-mock-semester=\"Sem 6\"></div>{row}</body>"
    );
    let data = parse(&html).expect("conflicting term still parses courses");
    assert_eq!(data.semester, None);
    assert_eq!(data.courses.len(), 1);
}

#[test]
fn term_label_control_and_overlong_are_drift_even_with_zero_rows() {
    // Semester/session key the term-scoped cache and `TermKey::new`
    // refuses controls / overlong labels: storing one would file the
    // page under an identity no later fetch may use.
    for attr in ["semester", "session"] {
        let html = format!("{MARKER}<body data-mock-{attr}=\"Sem\u{7}5\"></body>");
        let detail = assert_layout(&html);
        assert!(
            !detail.chars().any(char::is_control),
            "error must not echo the control character: {detail:?}"
        );
        let overlong = "x".repeat(MAX_TERM_LABEL_CHARS + 1);
        assert_layout(&format!(
            "{MARKER}<body data-mock-{attr}=\"{overlong}\"></body>"
        ));
        // Boundary: exactly the cap (counted in chars, not bytes) is fine.
        let at_cap = "é".repeat(MAX_TERM_LABEL_CHARS);
        let data = parse(&format!(
            "{MARKER}<body data-mock-{attr}=\"{at_cap}\"></body>"
        ))
        .expect("at-cap term label parses");
        let label = if attr == "semester" {
            data.semester
        } else {
            data.session
        };
        assert_eq!(label.as_deref(), Some(at_cap.as_str()));
    }
}

#[test]
fn wrong_kind_commented_and_escaped_rows_are_not_courses() {
    let html = format!(
        "{MARKER}\
         <!-- <tr data-mock-row=\"internal-marks-course\" data-code=\"FAKE1\"> -->\
         &lt;tr data-mock-row=\"internal-marks-course\" data-code=\"FAKE2\"&gt;\
         <tr data-mock-row=\"internal-marks-courses\" data-code=\"FAKE3\"></tr>\
         <tr data-mock-row=\"Internal-Marks-Course\" data-code=\"FAKE4\"></tr>\
         {}",
        course_row("MOCK301", Some("Mock DS"))
    );
    let data = parse(&html).expect("real row parses");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "MOCK301");
}

#[test]
fn unterminated_row_and_row_cap_are_drift_not_partial() {
    assert_layout(&format!(
        "{MARKER}<tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\""
    ));
    // One row past the shared page budget: refuse, never truncate.
    let mut html = String::from(MARKER);
    for _ in 0..=10_000 {
        html.push_str(&course_row("MOCK301", None));
    }
    assert_layout(&html);
}

#[test]
fn stamp_passthrough_json_round_trip_and_no_payment_ever_stored() {
    for stamp in [0, u64::MAX] {
        let data = internal_marks::parse_internal_marks(MARKER, stamp).expect("empty parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }

    // A hostile/drifted page carrying payment affordances beside the
    // verified columns: display fields parse, payment never lands in
    // the typed payload or its cached JSON (payment is out of scope).
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\" \
         data-mock-pay-url=\"https://pay.example.invalid/checkout\">\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\" \
         data-name=\"Mock DS\" data-pay-now=\"true\" data-gateway=\"mockpay\" \
         data-pay-url=\"https://pay.example.invalid/checkout\"></tr></body>"
    );
    let data = parse(&html).expect("course parses");
    assert_eq!(data.courses[0].course_code, "MOCK301");
    let json = serde_json::to_string(&data).expect("serializes");
    for banned in ["pay", "gateway", "checkout", "obtained", "assessment"] {
        assert!(
            !json.to_lowercase().contains(banned),
            "cached JSON must not carry {banned}: {json}"
        );
    }
    assert!(
        json.contains("\"components\":[]"),
        "empty popup grain: {json}"
    );
    let back: InternalMarksData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}
