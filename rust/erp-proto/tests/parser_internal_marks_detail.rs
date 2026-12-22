//! Dedicated internal-marks-detail (component popup) parser tests.
//!
//! Recon contract (docs/ERP-DATA-LAYER.md): the Internal Marks tab's
//! course-code popup prints Assessment Type, Obtained, Max — and
//! nothing else is verified: no assessment vocabulary, no scheme or
//! maxima, popup endpoint uncaptured. So labels are carried verbatim,
//! an absent Obtained is unposted (`None`, never 0, distinct from a
//! posted 0), an absent Max is `None`, and no obtained-vs-max rule is
//! invented (bonus/grace above max would print as-is). The course
//! code is popup identity (it keys the request and cache path), so a
//! missing/blank/conflicting/control-carrying code is layout drift;
//! the course name is optional display text. A recognised popup with
//! zero components is legitimately empty; a body without the
//! recognised layout marker fails loudly instead of parsing as an
//! empty component list over good cache. Payment is out of scope
//! entirely: payment affordances on a drifted/hostile page are never
//! parsed or stored. Fixtures are MOCK (invented values).

use erp_proto::cache_guard::EmptyPolicy;
use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::internal_marks_detail::{self, parse_internal_marks_detail};
use erp_proto::types::InternalMarksDetailData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn parse(html: &str) -> Result<InternalMarksDetailData, ErpError> {
    parse_internal_marks_detail(html, NOW)
}

/// A recognised popup for MOCK301 wrapping `rows`.
fn page(rows: &str) -> String {
    format!("{MARKER}<body data-mock-course-code=\"MOCK301\">{rows}</body>")
}

fn row(assessment_type: &str, obtained: Option<&str>, max: Option<&str>) -> String {
    let mut html = format!(
        "<tr data-mock-row=\"internal-mark-component\" \
         data-assessment-type=\"{assessment_type}\""
    );
    if let Some(obtained) = obtained {
        html.push_str(&format!(" data-obtained=\"{obtained}\""));
    }
    if let Some(max) = max {
        html.push_str(&format!(" data-max=\"{max}\""));
    }
    html.push_str("></tr>");
    html
}

fn triples(data: &InternalMarksDetailData) -> Vec<(&str, Option<f32>, Option<f32>)> {
    data.components
        .iter()
        .map(|m| (m.assessment_type.as_str(), m.obtained, m.max))
        .collect()
}

fn assert_layout(html: &str) -> String {
    match parse(html) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(
                page, "internal_marks_detail",
                "layout error must name the page"
            );
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for internal_marks_detail, got {other:?}"),
    }
}

#[test]
fn fixture_popup_exact_spec_identity_and_stamp() {
    let data =
        parse(include_str!("../fixtures/internal_marks_detail.html")).expect("fixture parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(
        triples(&data),
        [
            ("Mock Assessment 1", Some(8.0), Some(10.0)),
            // Unposted: obtained absent is None, never 0; max printed.
            ("Mock Assessment 2", None, Some(10.0)),
            ("Mock Mid Term", Some(15.5), Some(20.0)),
        ],
        "printed order, verbatim Assessment Type / Obtained / Max"
    );
    assert!(!pagespec::INTERNAL_MARKS_DETAIL.is_empty(&data));
    assert_eq!(internal_marks_detail::PAGE, "internal_marks_detail");
    assert_eq!(
        pagespec::INTERNAL_MARKS_DETAIL.name,
        internal_marks_detail::PAGE
    );
    assert_eq!(
        pagespec::INTERNAL_MARKS_DETAIL.cache_file,
        "internal_marks_detail.json"
    );
    assert_eq!(pagespec::INTERNAL_MARKS_DETAIL.args, ["course_code"]);
    assert_eq!(
        pagespec::INTERNAL_MARKS_DETAIL.nav.popup_of,
        Some("internal_marks"),
        "row popup on the Internal Marks tab"
    );
    assert_eq!(
        pagespec::INTERNAL_MARKS_DETAIL.freshness_ttl_secs,
        6 * 60 * 60
    );
    assert_eq!(
        pagespec::INTERNAL_MARKS_DETAIL.empty_policy,
        EmptyPolicy::LegitimatelyEmpty
    );
}

#[test]
fn absent_or_blank_obtained_max_is_none_posted_zero_is_zero() {
    let html = page(
        &[
            row("Mock A1", None, None),
            row("Mock A2", Some(""), Some("   ")),
            row("Mock A3", Some("0"), Some("0")),
            row("Mock A4", Some("0.0"), Some("10")),
        ]
        .concat(),
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(
        triples(&data),
        [
            ("Mock A1", None, None),
            ("Mock A2", None, None),
            ("Mock A3", Some(0.0), Some(0.0)),
            ("Mock A4", Some(0.0), Some(10.0)),
        ],
        "unposted/omitted is None; only a printed 0 is zero"
    );
}

#[test]
fn plain_decimal_shapes_parse_and_minus_zero_normalises() {
    let html = page(
        &[
            row("Mock A1", Some("8"), Some("10")),
            row("Mock A2", Some(" 15.5 "), Some("20")),
            row("Mock A3", Some(".5"), Some("8.")),
            row("Mock A4", Some("-0"), Some("-0.0")),
        ]
        .concat(),
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(
        triples(&data),
        [
            ("Mock A1", Some(8.0), Some(10.0)),
            ("Mock A2", Some(15.5), Some(20.0)),
            ("Mock A3", Some(0.5), Some(8.0)),
            ("Mock A4", Some(0.0), Some(0.0)),
        ]
    );
    // A stored -0.0 would render as a negative zero mark.
    assert!(
        data.components[3]
            .obtained
            .expect("posted")
            .is_sign_positive()
    );
    assert!(data.components[3].max.expect("printed").is_sign_positive());
}

#[test]
fn non_plain_or_non_finite_numbers_are_drift_in_either_column() {
    // None of these is a mark the popup prints: negatives, signs,
    // exponents, NaN/inf, fractions, absent-markers and overflow are
    // a drifted column, never coerced, clamped or read as unposted.
    let huge = "9".repeat(400); // overflows f32 to inf
    let bad = [
        "-1",
        "-0.5",
        "+8",
        "1e2",
        "NaN",
        "nan",
        "inf",
        "-inf",
        "8,5",
        "8/10",
        "AB",
        "-",
        "--",
        "1.2.3",
        "8a",
        huge.as_str(),
    ];
    for value in bad {
        assert_layout(&page(&row("Mock A1", Some(value), Some("10"))));
        assert_layout(&page(&row("Mock A1", Some("8"), Some(value))));
    }
    // One drifted number poisons the page: no partial component list.
    let html = page(
        &[
            row("Mock A1", Some("8"), Some("10")),
            row("Mock A2", Some("AB"), Some("10")),
        ]
        .concat(),
    );
    assert_layout(&html);
}

#[test]
fn obtained_above_max_preserved_no_scheme_assumed() {
    // Bonus/grace can print obtained above the printed max, and the
    // scheme is unverified: both values ride verbatim, never clamped,
    // rescaled or rejected (unlike a count above its own total).
    let html = page(
        &[
            row("Mock A1", Some("11"), Some("10")),
            row("Mock A2", Some("5"), Some("0")),
        ]
        .concat(),
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(
        triples(&data),
        [
            ("Mock A1", Some(11.0), Some(10.0)),
            ("Mock A2", Some(5.0), Some(0.0)),
        ]
    );
}

#[test]
fn assessment_type_required_verbatim_trimmed_entities_decoded() {
    for bad_row in [
        // Missing, blank, whitespace-only, duplicate attribute.
        "<tr data-mock-row=\"internal-mark-component\" data-obtained=\"8\" data-max=\"10\"></tr>"
            .to_string(),
        row("", Some("8"), Some("10")),
        row("   ", Some("8"), Some("10")),
        "<tr data-mock-row=\"internal-mark-component\" \
         data-assessment-type=\"Mock A1\" data-assessment-type=\"Mock A2\"></tr>"
            .to_string(),
    ] {
        assert_layout(&page(&bad_row));
    }
    // A good row beside a drifted one yields no partial payload.
    assert_layout(&page(
        &[
            row("Mock A1", Some("8"), Some("10")),
            row("", Some("8"), Some("10")),
        ]
        .concat(),
    ));

    // Verbatim label: case and interior spacing kept, padding trimmed,
    // entities decoded, no vocabulary classification.
    let html = page(
        &[
            row("  Mock Quiz &amp; Viva  ", Some("8"), Some("10")),
            row("mock a2", None, Some("10")),
        ]
        .concat(),
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(data.components[0].assessment_type, "Mock Quiz & Viva");
    assert_eq!(data.components[1].assessment_type, "mock a2");
}

#[test]
fn course_code_is_required_identity() {
    let component = row("Mock A1", Some("8"), Some("10"));
    for html in [
        // No identity at all, blank, whitespace-only, conflicting
        // duplicates (ambiguous — never first-wins).
        format!("{MARKER}<body>{component}</body>"),
        format!("{MARKER}<body data-mock-course-code=\"\">{component}</body>"),
        format!("{MARKER}<body data-mock-course-code=\"   \">{component}</body>"),
        format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\">\
             <div data-mock-course-code=\"MOCK302\"></div>{component}</body>"
        ),
        // Identity is required even with zero component rows.
        format!("{MARKER}<body></body>"),
        MARKER.to_string(),
    ] {
        assert_layout(&html);
    }

    // Control characters in the identity are drift and are never
    // echoed into the error (it is displayed/logged).
    let detail = assert_layout(&format!(
        "{MARKER}<body data-mock-course-code=\"MOCK\u{7}301\">{component}</body>"
    ));
    assert!(
        !detail.chars().any(char::is_control),
        "error must not echo the control character: {detail:?}"
    );

    // Padded code trims to the identity the cache path keys on, and
    // agreeing duplicates that differ only in padding are one code.
    let html = format!(
        "{MARKER}<body data-mock-course-code=\"  MOCK301 \">\
         <div data-mock-course-code=\"MOCK301\"></div>{component}</body>"
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(data.course_code, "MOCK301");
}

#[test]
fn course_name_optional_trimmed_conflict_is_unknown() {
    let component = row("Mock A1", Some("8"), Some("10"));
    // Absent / blank: None, never invented from the code.
    for html in [
        page(&component),
        format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\" \
             data-mock-course-name=\"   \">{component}</body>"
        ),
    ] {
        let data = parse(&html).expect("popup parses");
        assert_eq!(data.course_name, None);
        assert_eq!(data.components.len(), 1);
    }
    // Padded, entity-bearing name: trimmed and decoded.
    let html = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\" \
         data-mock-course-name=\"  Mock Data &amp; Structures  \">{component}</body>"
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(data.course_name.as_deref(), Some("Mock Data & Structures"));
    // Conflicting duplicates are ambiguous display text: unknown
    // (None), never first-wins — but the components still parse,
    // unlike the identity conflict above.
    let html = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\" \
         data-mock-course-name=\"Mock DS\">\
         <div data-mock-course-name=\"Mock OS\"></div>{component}</body>"
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(data.course_name, None);
    assert_eq!(data.components.len(), 1);
}

#[test]
fn recognised_empty_is_empty_unrecognised_body_is_drift() {
    let data = parse(&page("")).expect("recognised empty popup parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name, None);
    assert!(data.components.is_empty());
    assert_eq!(data.fetched_at_unix, NOW, "empty still carries the stamp");
    assert!(pagespec::INTERNAL_MARKS_DETAIL.is_empty(&data));

    // No marker (real ERP body / login bounce / truncation): failure,
    // never a silent empty component list over good cache — even when
    // identity and rows are present in mock shape.
    let component = row("Mock A1", Some("8"), Some("10"));
    for html in [
        String::new(),
        "<html><body>login</body></html>".to_string(),
        format!("<body data-mock-course-code=\"MOCK301\">{component}</body>"),
    ] {
        assert_layout(&html);
    }
}

#[test]
fn printed_order_and_duplicate_rows_preserved_no_sort_no_dedup() {
    let html = page(
        &[
            row("Mock Mid Term", Some("15.5"), Some("20")),
            row("Mock A1", Some("8"), Some("10")),
            row("Mock Mid Term", Some("15.5"), Some("20")),
            row("Mock A1", None, Some("10")),
        ]
        .concat(),
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(
        triples(&data),
        [
            ("Mock Mid Term", Some(15.5), Some(20.0)),
            ("Mock A1", Some(8.0), Some(10.0)),
            ("Mock Mid Term", Some(15.5), Some(20.0)),
            ("Mock A1", None, Some(10.0)),
        ]
    );
}

#[test]
fn wrong_kind_commented_escaped_and_script_rows_are_not_components() {
    let html = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">\
         <!-- <tr data-mock-row=\"internal-mark-component\" \
              data-assessment-type=\"FAKE1\"> -->\
         &lt;tr data-mock-row=\"internal-mark-component\" \
              data-assessment-type=\"FAKE2\"&gt;\
         <script><tr data-mock-row=\"internal-mark-component\" \
              data-assessment-type=\"FAKE3\"></script>\
         <tr data-mock-row=\"internal-mark-components\" \
             data-assessment-type=\"FAKE4\"></tr>\
         <tr data-mock-row=\"Internal-Mark-Component\" \
             data-assessment-type=\"FAKE5\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK302\" \
             data-assessment-type=\"FAKE6\" data-obtained=\"8\"></tr>\
         {}</body>",
        row("Mock A1", Some("8"), Some("10"))
    );
    let data = parse(&html).expect("real row parses");
    assert_eq!(triples(&data), [("Mock A1", Some(8.0), Some(10.0))]);
}

#[test]
fn unterminated_row_row_cap_and_body_cap_are_drift_not_partial() {
    // Truncated body: the row tag (or its quoted value) never closes.
    for html in [
        format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\">\
             <tr data-mock-row=\"internal-mark-component\" data-assessment-type=\"Mock A1\""
        ),
        format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\">\
             <tr data-mock-row=\"internal-mark-component\" data-assessment-type=\"Mock A1"
        ),
    ] {
        assert_layout(&html);
    }
    // At the shared page row cap the popup still parses; one past it
    // refuses outright, never truncates to a partial component list.
    let at_cap = page(&row("Mock A1", Some("8"), Some("10")).repeat(10_000));
    let data = parse(&at_cap).expect("at-cap popup parses");
    assert_eq!(data.components.len(), 10_000);
    let over_cap = page(&row("Mock A1", Some("8"), Some("10")).repeat(10_001));
    assert_layout(&over_cap);
    // Over the body cap: refused before scanning, however valid the
    // popup at its head.
    let huge = format!(
        "{}{}",
        page(&row("Mock A1", Some("8"), Some("10"))),
        "x".repeat(4 * 1024 * 1024)
    );
    assert_layout(&huge);
}

#[test]
fn stamp_passthrough_json_round_trip_and_no_payment_ever_stored() {
    for stamp in [0, u64::MAX] {
        let data = parse_internal_marks_detail(&page(""), stamp).expect("empty parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }

    // A hostile/drifted page carrying payment affordances beside the
    // verified columns: display fields parse, payment never lands in
    // the typed payload or its cached JSON (payment is out of scope).
    let html = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\" \
         data-mock-course-name=\"Mock DS\" \
         data-mock-pay-url=\"https://pay.example.invalid/checkout\">\
         <tr data-mock-row=\"internal-mark-component\" \
         data-assessment-type=\"Mock A1\" data-obtained=\"8\" data-max=\"10\" \
         data-pay-now=\"true\" data-gateway=\"mockpay\" \
         data-pay-url=\"https://pay.example.invalid/checkout\"></tr></body>"
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(triples(&data), [("Mock A1", Some(8.0), Some(10.0))]);
    let json = serde_json::to_string(&data).expect("serializes");
    for banned in ["pay", "gateway", "checkout"] {
        assert!(
            !json.to_lowercase().contains(banned),
            "cached JSON must not carry {banned}: {json}"
        );
    }
    assert!(json.contains("\"assessment_type\":\"Mock A1\""), "{json}");
    assert!(json.contains("\"obtained\":8.0"), "{json}");
    let back: InternalMarksDetailData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}
