//! Dedicated assignments-parser tests (one worker per parser).
//!
//! Recon contract (docs/ERP-DATA-LAYER.md): the dashboard Assignments
//! widget is a verified **count only**; the detail behind it
//! (subjects, due dates, submission state) is unverified, so the
//! parser carries the count and invents nothing else. `count` is
//! `Option<u32>`: a printed `0` is real data, while an absent, blank
//! or conflicting count is unknown (`None`, legitimately empty) —
//! never silently zeroed. A single printed count that is not a plain
//! decimal count is layout drift, and a body without the recognised
//! layout marker is a failure, not an empty page.
//!
//! Already pinned elsewhere and not repeated as the point here: the
//! fixture happy path (`fixtures.rs`), marker/login-bounce/truncation
//! sweeps over all pages (`drift_mutations.rs`), and the basic
//! zero-vs-absent split (`phase_hi_coverage.rs`). This file pins the
//! assignments-specific edges: strict-number shapes, duplicate and
//! attribute-name boundaries, counts that must never be invented
//! from text/comments/scripts, ambiguous shapes that may read as
//! unknown or drift but never as a wrong count, and agreement with
//! the dashboard widget carrying the same count.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::{assignments, dashboard};
use erp_proto::types::AssignmentsData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(attr_value: &str) -> String {
    format!("{MARKER}<body data-mock-assignments-count=\"{attr_value}\"></body>")
}

fn parse(html: &str) -> Result<AssignmentsData, ErpError> {
    assignments::parse_assignments(html, NOW)
}

fn assert_layout(html: &str) {
    match parse(html) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "assignments", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for assignments, got {other:?}"),
    }
}

#[test]
fn fixture_is_count_only_with_stamp_and_spec_identity() {
    let data = parse(include_str!("../fixtures/assignments.html")).expect("fixture parses");
    assert_eq!(data.count, Some(3));
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(!pagespec::ASSIGNMENTS.is_empty(&data));
    // The parser, its spec and the cache file all name the same page.
    assert_eq!(assignments::PAGE, "assignments");
    assert_eq!(pagespec::ASSIGNMENTS.name, assignments::PAGE);
    assert_eq!(pagespec::ASSIGNMENTS.cache_file, "assignments.json");
}

#[test]
fn zero_is_data_absent_or_blank_is_unknown_never_zero() {
    let zero = parse(&page("0")).expect("printed zero parses");
    assert_eq!(zero.count, Some(0));
    assert!(
        !pagespec::ASSIGNMENTS.is_empty(&zero),
        "a printed 0 is data, not an empty page"
    );

    for html in [
        MARKER.to_string(),
        format!("{MARKER}<body></body>"),
        page(""),
        page("  "),
        page("\t\n"),
    ] {
        let data = parse(&html).expect("absent/blank count is legitimately empty");
        assert_eq!(data.count, None, "absent/blank must stay unknown: {html}");
        assert!(pagespec::ASSIGNMENTS.is_empty(&data));
        assert_eq!(data.fetched_at_unix, NOW, "empty still carries the stamp");
    }
}

#[test]
fn fetched_at_is_passed_through_verbatim() {
    for stamp in [0, NOW, u64::MAX] {
        let data = assignments::parse_assignments(&page("3"), stamp).expect("parses");
        assert_eq!(data.fetched_at_unix, stamp);
        assert_eq!(data.count, Some(3));
    }
}

#[test]
fn plain_decimal_boundaries_parse() {
    // Largest representable count, leading zeros and ordinary HTML
    // whitespace padding are the same printed count.
    for (raw, expected) in [
        ("4294967295", u32::MAX),
        ("007", 7),
        (" 3 ", 3),
        ("\t3\n", 3),
        ("00000000000000000003", 3),
    ] {
        let data = parse(&page(raw)).unwrap_or_else(|e| panic!("{raw:?} must parse: {e}"));
        assert_eq!(data.count, Some(expected), "{raw:?}");
    }
}

#[test]
fn non_count_shapes_are_layout_drift_not_numbers() {
    // Strict numbers: signs, decimals, exponents, grouping, other
    // digit scripts, entities and control/bidi characters are a
    // drifted column, never a count stored at face value. Overflow
    // past u32 is drift too, however many digits carry it.
    for raw in [
        "-1",
        "+3",
        "3.0",
        "3.5",
        "1e2",
        "0x3",
        "1_000",
        "1,000",
        "3 0",
        "three",
        "NaN",
        "inf",
        "4294967296",
        "999999999999999999999999999999",
        "\u{ff13}",      // fullwidth digit three
        "\u{661}",       // Arabic-Indic digit one
        "&#51;",         // entity-encoded three is not decoded into a count
        "&quot;3&quot;", // quoted three is not a count
        "3\u{7}",        // embedded control character
        "\u{1}3",        // leading control character
        "\u{202e}3",     // bidi override before the digit
        "\u{200b}3",     // zero-width space before the digit
        "3\u{0}",        // trailing NUL
    ] {
        assert_layout(&page(raw));
    }
}

#[test]
fn malformed_count_error_is_bounded_and_does_not_echo_the_cell() {
    // Layout errors are displayed/logged: a huge drifted cell must
    // not pour itself (or raw control characters) into the message.
    let cell = "x".repeat(10_000);
    match parse(&page(&cell)) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "assignments");
            assert!(detail.len() < 200, "detail must stay bounded: {detail}");
            assert!(!detail.contains(&cell));
        }
        other => panic!("expected layout error, got {other:?}"),
    }
    match parse(&page("3\u{7}")) {
        Err(ErpError::UnrecognisedLayout { detail, .. }) => {
            assert!(!detail.contains('\u{7}'), "raw control echoed: {detail:?}");
        }
        other => panic!("expected layout error, got {other:?}"),
    }
}

#[test]
fn duplicate_counts_agree_or_read_unknown_never_first_wins() {
    // Agreeing duplicates (padding aside, blank aside) are one count.
    for html in [
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"3\"></div>"
        ),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\" \
             data-mock-assignments-count=\" 3 \"></body>"
        ),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"\"></body>\
             <div data-mock-assignments-count=\"3\"></div>"
        ),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"  \"></div>"
        ),
    ] {
        let data = parse(&html).expect("agreeing duplicates parse");
        assert_eq!(data.count, Some(3), "{html}");
    }

    // Conflicting duplicates are ambiguous: unknown, so the cache
    // guard — not whichever value came first — decides what renders.
    for html in [
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"5\"></div>"
        ),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"5\" \
             data-mock-assignments-count=\"3\"></body>"
        ),
    ] {
        let data = parse(&html).expect("conflicting duplicates read unknown");
        assert_eq!(data.count, None, "{html}");
        assert!(pagespec::ASSIGNMENTS.is_empty(&data));
    }
}

#[test]
fn unrecognised_body_is_failure_even_when_it_mentions_a_count() {
    // Empty-vs-failure: without the recognised layout marker the
    // body is drift (e.g. a session-expiry login bounce), however
    // count-shaped its text looks. The marker itself is exact.
    for html in [
        "",
        "<html><body data-mock-assignments-count=\"3\"></body></html>",
        "<html><body><form>Username Password Captcha Login</form></body></html>",
        "<!-- mock fixture --><body data-mock-assignments-count=\"3\"></body>",
        "\0\0\0",
    ] {
        assert_layout(html);
    }
}

#[test]
fn count_is_never_invented_from_text_comments_or_scripts() {
    // The needle as text — comment, raw-text element, plain page
    // text, another attribute's quoted value, closing-tag junk —
    // is not an attribute and must not supply a count.
    for html in [
        format!("{MARKER}<!-- <body data-mock-assignments-count=\"9\"> -->"),
        format!("{MARKER}<script>var x = '<body data-mock-assignments-count=\"9\">';</script>"),
        format!("{MARKER}<style>/* data-mock-assignments-count=\"9\" */</style>"),
        format!("{MARKER}<textarea><body data-mock-assignments-count=\"9\"></textarea>"),
        format!("{MARKER}<title>data-mock-assignments-count=\"9\"</title>"),
        format!("{MARKER}<p>data-mock-assignments-count=\"9\"</p>"),
        format!("{MARKER}<body data-note=' data-mock-assignments-count=\"9\" '></body>"),
        format!("{MARKER}<body data-note=\" data-mock-assignments-count=&quot;9&quot; \"></body>"),
        format!("{MARKER}</body data-mock-assignments-count=\"9\">"),
    ] {
        let data = parse(&html).expect("text-only count is absent, not an error");
        assert_eq!(data.count, None, "count invented from text: {html}");
    }

    // A fake count in text must not veto or replace the real one.
    for html in [
        format!(
            "{MARKER}<script>'<body data-mock-assignments-count=\"9\">'</script>\
             <body data-mock-assignments-count=\"3\"></body>"
        ),
        format!(
            "{MARKER}<!-- data-mock-assignments-count=\"9\" -->\
             <body data-mock-assignments-count=\"3\"></body>"
        ),
    ] {
        let data = parse(&html).expect("real count after text parses");
        assert_eq!(data.count, Some(3), "{html}");
    }
}

#[test]
fn attribute_name_boundaries_are_exact() {
    // HTML attribute names are case-insensitive, and the attribute
    // may sit on any element, after a solidus, or directly after a
    // quoted value — all still the same attribute.
    for html in [
        format!("{MARKER}<body DATA-MOCK-ASSIGNMENTS-COUNT=\"3\"></body>"),
        format!("{MARKER}<div data-mock-assignments-count=\"3\"></div>"),
        format!("{MARKER}<body/data-mock-assignments-count=\"3\"></body>"),
        format!("{MARKER}<body data-x=\"v\"data-mock-assignments-count=\"3\"></body>"),
    ] {
        let data = parse(&html).expect("attribute form parses");
        assert_eq!(data.count, Some(3), "{html}");
    }

    // A longer name that merely contains the needle is a different
    // attribute: absent, never a count.
    for html in [
        format!("{MARKER}<body xdata-mock-assignments-count=\"3\"></body>"),
        format!("{MARKER}<body data-mock-assignments-count-extra=\"3\"></body>"),
        format!("{MARKER}<body data-mock-assignments-counts=\"3\"></body>"),
    ] {
        let data = parse(&html).expect("different attribute is absent");
        assert_eq!(data.count, None, "{html}");
    }
}

#[test]
fn ambiguous_shapes_never_invent_a_count() {
    // Shapes outside the mock format's exact `name="value"` form —
    // single-quoted/unquoted values, spaces around `=`, an
    // unterminated quote, an over-cap value, a malformed value
    // beside a valid one, non-HTML whitespace padding. Whether the
    // shared page-attribute helper reads each as unknown (`None`)
    // or a future tightening makes it drift, the one outcome that
    // must never happen is a stored count the page did not plainly
    // print — and never a panic.
    let oversized = format!(
        "{MARKER}<body data-mock-assignments-count=\"{}\"></body>",
        "9".repeat(70_000)
    );
    let cases: Vec<String> = vec![
        format!("{MARKER}<body data-mock-assignments-count='3'></body>"),
        format!("{MARKER}<body data-mock-assignments-count=3></body>"),
        format!("{MARKER}<body data-mock-assignments-count = \"3\"></body>"),
        format!("{MARKER}<body data-mock-assignments-count=\"3></body>"),
        format!("{MARKER}<body data-mock-assignments-count=\"3"),
        oversized,
        format!(
            "{MARKER}<body data-mock-assignments-count=\"three\"></body>\
             <div data-mock-assignments-count=\"3\"></div>"
        ),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"three\"></div>"
        ),
        page("\u{b}3"),    // vertical tab is not HTML whitespace
        page("\u{a0}3"),   // non-breaking space padding
        page("\u{2003}3"), // em-space padding
    ];
    for html in &cases {
        match parse(html) {
            Ok(data) => assert!(
                matches!(data.count, None | Some(3)),
                "ambiguous shape invented a count: {html} -> {:?}",
                data.count
            ),
            Err(ErpError::UnrecognisedLayout { page, .. }) => {
                assert_eq!(page, "assignments");
            }
            Err(other) => panic!("only layout drift may fail here, got {other:?}"),
        }
    }
}

#[test]
fn oversized_body_is_drift_not_an_empty_page() {
    // The parser body cap (4 MiB in the shared helper): a hostile or
    // broken response past it fails loudly instead of scanning
    // unboundedly or reading as legitimately empty.
    let mut html = page("3");
    html.push_str(&"x".repeat(4 * 1024 * 1024));
    assert_layout(&html);
}

#[test]
fn truncations_and_hostile_bodies_never_panic_or_partial_truth() {
    // Every char-boundary prefix of the fixture: before the layout
    // marker completes it is drift; after it, the count is either
    // not yet readable (`None`) or the fixture's real 3 — never a
    // partial or invented number.
    let fixture = include_str!("../fixtures/assignments.html");
    for (index, _) in fixture.char_indices() {
        let prefix = fixture.get(..index).expect("char boundary");
        match parse(prefix) {
            Ok(data) => {
                assert!(
                    prefix.contains("MOCK FIXTURE"),
                    "prefix {index} parsed unmarked"
                );
                assert!(
                    matches!(data.count, None | Some(3)),
                    "prefix {index} invented {:?}",
                    data.count
                );
            }
            Err(ErpError::UnrecognisedLayout { page, .. }) => {
                assert_eq!(page, "assignments");
            }
            Err(other) => panic!("prefix {index}: only layout drift may fail, got {other:?}"),
        }
    }

    for body in [
        format!("{MARKER}<body data-mock-assignments-count="),
        format!("{MARKER}<body data-mock-assignments-count=\"\u{1f600}\">"),
        format!("{MARKER}<body data-mock-assignments-count=\"\u{202e}3\u{202c}\">"),
        format!("{MARKER}\0<body data-mock-assignments-count=\"3\">\0"),
    ] {
        match parse(&body) {
            Ok(data) => assert!(
                matches!(data.count, None | Some(3)),
                "hostile body invented {:?}: {body}",
                data.count
            ),
            Err(ErpError::UnrecognisedLayout { page, .. }) => {
                assert_eq!(page, "assignments");
            }
            Err(other) => panic!("only layout drift may fail here, got {other:?}"),
        }
    }
}

#[test]
fn cache_json_keeps_zero_and_unknown_distinct() {
    // The serde payload is the cache format: `Some(0)` and `None`
    // must round-trip as different states, not collapse.
    for count in [Some(0), Some(3), None] {
        let data = AssignmentsData {
            count,
            fetched_at_unix: NOW,
        };
        let json = serde_json::to_string(&data).expect("serializes");
        let back: AssignmentsData = serde_json::from_str(&json).expect("deserializes");
        assert_eq!(back, data);
    }
    let zero_json =
        serde_json::to_string(&parse(&page("0")).expect("zero parses")).expect("serializes");
    assert!(zero_json.contains("\"count\":0"), "{zero_json}");
    let absent_json =
        serde_json::to_string(&parse(MARKER).expect("absent parses")).expect("serializes");
    assert!(absent_json.contains("\"count\":null"), "{absent_json}");
}

#[test]
fn dashboard_widget_and_assignments_page_agree_on_the_count() {
    // Same widget, two payloads: the dedicated page must never
    // disagree with the dashboard's assignments count on the same
    // body — including zero, absent, blank and conflicting shapes.
    for html in [
        page("3"),
        page("0"),
        MARKER.to_string(),
        page(""),
        format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"5\"></div>"
        ),
    ] {
        let assignments_data = parse(&html).expect("assignments parses");
        let dashboard_data = dashboard::parse_dashboard(&html, NOW).expect("dashboard parses");
        assert_eq!(
            assignments_data.count, dashboard_data.assignments_count,
            "{html}"
        );
    }
}
