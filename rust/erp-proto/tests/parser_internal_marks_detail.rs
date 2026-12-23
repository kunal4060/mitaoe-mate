//! Dedicated internal-marks-detail (component popup) parser tests.
//!
//! Assumption disclosure: the Internal Marks tab's course-code
//! popup was NOT captured (endpoint and columns uncaptured), and
//! the real internal-marks pages print obtained only — no max.
//! Assessment Type / Obtained / Max here is therefore an assumed
//! popup shape pinned for the retained parser, not a verified
//! layout; no assessment vocabulary, scheme or maxima is verified. So labels are carried verbatim,
//! an absent Obtained is unposted (`None`, never 0, distinct from a
//! posted 0), an absent Max is `None`, and no obtained-vs-max rule is
//! invented (bonus/grace above max would print as-is). The course
//! code is popup identity (it keys the request and cache path), so a
//! missing/blank/conflicting/control-carrying code is layout drift;
//! the course name is optional display text. A recognised popup with
//! zero components is legitimately empty; a body without a recognised
//! layout fails loudly instead of parsing as an empty component list
//! over good cache. Payment is out of scope entirely: payment
//! affordances on a drifted/hostile page are never parsed or stored.
//! Fixtures are MOCK (invented values).
//!
//! Real-layout extraction is header-anchored: an Assessment +
//! Obtained header row anchors the table, columns map by header
//! text, and a Max column is read only when printed — the real
//! internal marks pages show obtained only, so no max column means
//! `max: None` on every component. The mock format remains a
//! fixture-only fallback behind its explicit marker.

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
    assert_eq!(data.course_code, "2301301T");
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
        "x".repeat(16 * 1024 * 1024)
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

// ---------------------------------------------------------------------------
// Real HTML table shape (header-anchored; invented values, no mock marker).
// ---------------------------------------------------------------------------

/// A real-shape popup: identity labels above an Assessment/Obtained
/// table with NO max column — the shape the real internal marks
/// pages print (obtained only), so every `max` must be `None`.
fn real_page(rows: &str) -> String {
    format!(
        "<html><body><div class=\"popup\">\
         <table><tr><td>Course Code</td><td>2310211T</td></tr>\
         <tr><td>Course Name</td><td>Data Structures</td></tr></table>\
         <table><thead><tr><th>Assessment Type</th><th>Obtained</th></tr></thead>\
         <tbody>{rows}</tbody></table></div></body></html>"
    )
}

#[test]
fn real_table_without_max_column_max_is_none_never_invented() {
    let html = real_page(
        "<tr><td>IA 1</td><td>8</td></tr>\
         <tr><td>IA 2</td><td></td></tr>\
         <tr><td>Mid Term</td><td>15.5</td></tr>\
         <tr><td>Quiz</td><td>0</td></tr>\
         <tr><td>Viva</td><td>-</td></tr>\
         <tr><td>Assignment</td><td>AB</td></tr>",
    );
    let data = parse(&html).expect("real popup parses");
    assert_eq!(data.course_code, "2310211T");
    assert_eq!(data.course_name.as_deref(), Some("Data Structures"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(
        triples(&data),
        [
            ("IA 1", Some(8.0), None),
            // Blank / dash / AB obtained is unposted, never 0.
            ("IA 2", None, None),
            ("Mid Term", Some(15.5), None),
            ("Quiz", Some(0.0), None),
            ("Viva", None, None),
            ("Assignment", None, None),
        ],
        "obtained as printed; absent max column is None on every row"
    );
}

#[test]
fn real_table_with_max_column_maps_by_header_not_position() {
    // Shuffled columns, an extra serial column, header variants and
    // nested markup/entities: mapping is by header text alone.
    let html = "<html><body>\
        <p>Subject Code : 2310218L</p><p>Subject Name : DS Lab</p>\
        <table><tr><th>Sr. No.</th><th>Maximum Marks</th>\
        <th>Marks Obtained</th><th>Assessment</th></tr>\
        <tr><td>1</td><td>10</td><td>11</td><td><span>IA &amp; Quiz</span></td></tr>\
        <tr><td>2</td><td></td><td>7.5</td><td>Mid&nbsp;Term</td></tr>\
        <tr><td>3</td><td>20</td><td></td><td>End Term</td></tr></table>\
        </body></html>";
    let data = parse(html).expect("real popup parses");
    assert_eq!(data.course_code, "2310218L", "label casing preserved");
    assert_eq!(data.course_name.as_deref(), Some("DS Lab"));
    assert_eq!(
        triples(&data),
        [
            // Obtained above max preserved: no scheme assumed.
            ("IA & Quiz", Some(11.0), Some(10.0)),
            ("Mid Term", Some(7.5), None),
            ("End Term", None, Some(20.0)),
        ]
    );
}

#[test]
fn real_identity_from_code_column_and_combined_label() {
    // No label above: a code column in the table supplies identity,
    // and every row must agree on it.
    let html = "<table><tr><th>Course Code</th><th>Course Name</th>\
        <th>Assessment Type</th><th>Obtained</th></tr>\
        <tr><td>2310211T</td><td>Data Structures</td><td>IA 1</td><td>8</td></tr>\
        <tr><td>2310211T</td><td>Data Structures</td><td>IA 2</td><td>9</td></tr></table>";
    let data = parse(html).expect("code-column popup parses");
    assert_eq!(data.course_code, "2310211T");
    assert_eq!(data.course_name.as_deref(), Some("Data Structures"));
    assert_eq!(data.components.len(), 2);

    // Combined "code - name" printed as the code label value splits.
    let html = "<div>Course Code: 2310211T - Data Structures</div>\
        <table><tr><th>Assessment Type</th><th>Obtained</th></tr>\
        <tr><td>IA 1</td><td>8</td></tr></table>";
    let data = parse(html).expect("combined-label popup parses");
    assert_eq!(data.course_code, "2310211T");
    assert_eq!(data.course_name.as_deref(), Some("Data Structures"));
}

#[test]
fn real_missing_or_conflicting_identity_is_drift() {
    let table = "<table><tr><th>Assessment Type</th><th>Obtained</th></tr>\
                 <tr><td>IA 1</td><td>8</td></tr></table>";
    for html in [
        // Anchored table but no printed identity anywhere.
        table.to_string(),
        // Conflicting code labels: ambiguous, never first-wins.
        format!("<p>Course Code: 2310211T</p><p>Course Code: 2310218T</p>{table}"),
        // Label identity conflicts with the table's code column.
        "<p>Course Code: 2310211T</p>\
         <table><tr><th>Course Code</th><th>Assessment Type</th><th>Obtained</th></tr>\
         <tr><td>2310218T</td><td>IA 1</td><td>8</td></tr></table>"
            .to_string(),
        // Rows disagree on the code column.
        "<table><tr><th>Course Code</th><th>Assessment Type</th><th>Obtained</th></tr>\
         <tr><td>2310211T</td><td>IA 1</td><td>8</td></tr>\
         <tr><td>2310218T</td><td>IA 2</td><td>9</td></tr></table>"
            .to_string(),
    ] {
        assert_layout(&html);
    }
    // Conflicting names are unknown display text, not drift.
    let html = format!(
        "<p>Course Code: 2310211T</p><p>Course Name: DS</p>\
         <p>Course Name: OS</p>{table}"
    );
    let data = parse(&html).expect("popup parses");
    assert_eq!(data.course_name, None);
    assert_eq!(data.components.len(), 1);
}

#[test]
fn real_header_anchor_required_both_columns_unambiguous() {
    for html in [
        // Login bounce / no table at all.
        "<html><body>Please login again</body></html>".to_string(),
        // Assessment without obtained, obtained without assessment.
        real_page("").replace("<th>Obtained</th>", "<th>Remarks</th>"),
        real_page("").replace("<th>Assessment Type</th>", "<th>Subject</th>"),
        // A max column alone never anchors as obtained.
        real_page("").replace("<th>Obtained</th>", "<th>Max Marks</th>"),
        // Duplicate anchors are ambiguous, never first-wins.
        "<p>Course Code: 2310211T</p><table><tr><th>Assessment Type</th>\
         <th>Obtained</th><th>Marks Obtained</th></tr>\
         <tr><td>IA 1</td><td>8</td><td>9</td></tr></table>"
            .to_string(),
        "<p>Course Code: 2310211T</p><table><tr><th>Assessment Type</th>\
         <th>Component</th><th>Obtained</th></tr>\
         <tr><td>IA 1</td><td>IA 1</td><td>8</td></tr></table>"
            .to_string(),
        "<p>Course Code: 2310211T</p><table><tr><th>Assessment Type</th>\
         <th>Obtained</th><th>Max</th><th>Maximum Marks</th></tr>\
         <tr><td>IA 1</td><td>8</td><td>10</td><td>10</td></tr></table>"
            .to_string(),
    ] {
        assert_layout(&html);
    }
}

#[test]
fn real_recognised_empty_and_no_records_row() {
    let data = parse(&real_page("")).expect("empty real popup parses");
    assert_eq!(data.course_code, "2310211T");
    assert!(data.components.is_empty());
    assert!(pagespec::INTERNAL_MARKS_DETAIL.is_empty(&data));

    let data = parse(&real_page(
        "<tr><td colspan=\"2\">No records found</td></tr>",
    ))
    .expect("no-records popup parses");
    assert!(data.components.is_empty());
}

#[test]
fn real_bad_numbers_and_blank_assessment_are_drift() {
    for value in ["8/10", "1e2", "+8", "-1", "NaN", "inf", "8%", "eight"] {
        assert_layout(&real_page(&format!(
            "<tr><td>IA 1</td><td>{value}</td></tr>"
        )));
    }
    // A drifted max cell poisons the page too: no partial list.
    let html = "<p>Course Code: 2310211T</p><table>\
        <tr><th>Assessment Type</th><th>Obtained</th><th>Max</th></tr>\
        <tr><td>IA 1</td><td>8</td><td>ten</td></tr></table>";
    assert_layout(html);
    // Blank assessment beside a good row: drift, not a skipped row.
    assert_layout(&real_page(
        "<tr><td>IA 1</td><td>8</td></tr><tr><td></td><td>9</td></tr>",
    ));
}

#[test]
fn real_fake_tables_total_repeated_header_and_leakage() {
    // Comment/script fake tables are text; the anchored table's own
    // total row and repeated header are not components; rows of a
    // following table never leak in; duplicates are preserved.
    let html = format!(
        "<!-- <table><tr><th>Assessment Type</th><th>Obtained</th></tr>\
              <tr><td>FAKE1</td><td>99</td></tr></table> -->\
         <script>var t = '<tr><td>FAKE2</td><td>99</td></tr>';</script>{}\
         <table><tr><td>IA 9</td><td>99</td></tr></table>",
        real_page(
            "<tr><td>IA 1</td><td>8</td></tr>\
             <tr><th>Assessment Type</th><th>Obtained</th></tr>\
             <tr><td>IA 1</td><td>8</td></tr>\
             <tr><td></td><td></td></tr>\
             <tr><td>Total</td><td>16</td></tr>"
        )
    );
    let data = parse(&html).expect("real popup parses");
    assert_eq!(
        triples(&data),
        [("IA 1", Some(8.0), None), ("IA 1", Some(8.0), None)]
    );
}

#[test]
fn real_payment_column_never_stored_and_mock_still_fallback() {
    let html = "<p>Course Code: 2310211T</p><table>\
        <tr><th>Assessment Type</th><th>Obtained</th><th>Pay Now</th></tr>\
        <tr><td>IA 1</td><td>8</td>\
        <td><a href=\"https://pay.example.invalid/checkout\">Pay</a></td></tr></table>";
    let data = parse(html).expect("real popup parses");
    assert_eq!(triples(&data), [("IA 1", Some(8.0), None)]);
    let json = serde_json::to_string(&data).expect("serializes");
    for banned in ["pay", "checkout"] {
        assert!(
            !json.to_lowercase().contains(banned),
            "cached JSON must not carry {banned}: {json}"
        );
    }
    assert!(json.contains("\"max\":null"), "{json}");

    // The mock marker still selects the fixture format even beside a
    // real-shaped table.
    let html = format!(
        "{}{}",
        page(&row("Mock A1", Some("8"), Some("10"))),
        real_page("<tr><td>IA 1</td><td>9</td></tr>")
    );
    let data = parse(&html).expect("mock fallback parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(triples(&data), [("Mock A1", Some(8.0), Some(10.0))]);
}
