//! Contract tests for the `attendance` parser alone: recon-verified
//! Attendance Details columns Code, Name, Type (Theory/Lab), Total,
//! Present, Absent, OD, %; summary boxes Total/Present/Absent/OD/%;
//! semester/session toggle labels.
//!
//! Pins: every verified column is required per row except the printed
//! % (`Option` = ERP didn't show it, never zero), summary counts are
//! required (never silent zeros), a percent above 100 is layout
//! drift, semester/session are term identity (control-free, bounded
//! like `TermKey`), and count/%/summary disagreements are carried
//! verbatim as consistency warnings — never parse errors and never
//! resolved by assuming whether OD counts toward the % (unverified)
//! or any attendance threshold (the ERP shows none). Date-wise
//! history is the popup page's grain, so `history` stays empty here.
//! No payment surface exists on this page. Fixtures are MOCK.

use erp_proto::cache_guard::EmptyPolicy;
use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::attendance::{self, parse_attendance};
use erp_proto::term::MAX_TERM_LABEL_CHARS;
use erp_proto::types::{CourseType, PercentConsistency};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";
const SUMMARY: &str = "data-mock-summary-total=\"40\" data-mock-summary-present=\"34\" \
                       data-mock-summary-absent=\"5\" data-mock-summary-od=\"1\" \
                       data-mock-summary-percent=\"85.0\"";

fn page(rows: &str) -> String {
    format!("{MARKER}<body {SUMMARY}>{rows}</body>")
}

fn row(code: &str, course_type: &str) -> String {
    format!(
        "<tr data-mock-row=\"attendance\" data-code=\"{code}\" data-name=\"Mock {code}\" \
         data-type=\"{course_type}\" data-total=\"40\" data-present=\"34\" \
         data-absent=\"5\" data-od=\"1\" data-percent=\"85.0\"></tr>"
    )
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, attendance::PAGE);
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }
}

#[test]
fn fixture_parses_verified_columns_summary_and_stamp() {
    let data = parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
        .expect("mock attendance parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(
        (
            data.summary.total,
            data.summary.present,
            data.summary.absent,
            data.summary.od,
            data.summary.percent
        ),
        (90, 73, 16, 1, Some(81.11))
    );
    assert_eq!(data.courses.len(), 3);
    let first = &data.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.course_name, "Mock Data Structures");
    assert_eq!(first.course_type, CourseType::Theory);
    assert_eq!(
        (
            first.classes_total,
            first.classes_present,
            first.classes_absent,
            first.classes_od,
            first.erp_percent
        ),
        (40, 34, 5, 1, Some(85.0))
    );
    // History is the course-code popup's grain, not this table's.
    assert!(data.courses.iter().all(|course| course.history.is_empty()));
    assert_eq!(data.courses[2].course_type, CourseType::Lab);
    assert_eq!(data.courses[2].erp_percent, None);
    assert!(!(pagespec::ATTENDANCE.is_empty)(&data));
    assert_eq!(
        pagespec::ATTENDANCE.empty_policy,
        EmptyPolicy::ExpectedNonEmpty
    );
}

#[test]
fn type_vocabulary_case_trim_and_unknown_labels_verbatim() {
    let rows = [
        row("MOCK301", "Theory"),
        row("MOCK302", " lab "),
        row("MOCK303", "THEORY"),
        row("MOCK304", "Tutorial"),
    ]
    .concat();
    let data = parse_attendance(&page(&rows), NOW).expect("types parse");
    let types: Vec<&CourseType> = data
        .courses
        .iter()
        .map(|course| &course.course_type)
        .collect();
    assert_eq!(
        types,
        [
            &CourseType::Theory,
            &CourseType::Lab,
            &CourseType::Theory,
            // Recon verified Theory/Lab only; anything else is kept
            // verbatim, never guessed into one of them.
            &CourseType::Other("Tutorial".to_string()),
        ]
    );
}

#[test]
fn absent_or_blank_optionals_are_none_never_zero_or_invented() {
    // No semester/session toggle labels, no summary %, no course %.
    let body = format!(
        "{MARKER}<body data-mock-summary-total=\"0\" data-mock-summary-present=\"0\" \
         data-mock-summary-absent=\"0\" data-mock-summary-od=\"0\">\
         <tr data-mock-row=\"attendance\" data-code=\"MOCK301\" data-name=\"Mock\" \
         data-type=\"Theory\" data-total=\"0\" data-present=\"0\" data-absent=\"0\" \
         data-od=\"0\"></tr></body>"
    );
    let data = parse_attendance(&body, 0).expect("optionals absent parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.summary.percent, None);
    assert_eq!(data.courses[0].erp_percent, None);
    assert_eq!(data.fetched_at_unix, 0);

    // Blank/whitespace optionals are absent, not empty strings or 0%.
    let body = format!(
        "{MARKER}<body data-mock-semester=\"  \" data-mock-session=\"\" {SUMMARY}>\
         <tr data-mock-row=\"attendance\" data-code=\"MOCK301\" data-name=\"Mock\" \
         data-type=\"Theory\" data-total=\"40\" data-present=\"34\" data-absent=\"5\" \
         data-od=\"1\" data-percent=\"  \"></tr></body>"
    );
    // The summary % in SUMMARY is replaced by a blank one below; the
    // duplicate-attribute-free body is built explicitly instead.
    let body = body.replace(
        "data-mock-summary-percent=\"85.0\"",
        "data-mock-summary-percent=\" \"",
    );
    let data = parse_attendance(&body, NOW).expect("blank optionals parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.summary.percent, None);
    assert_eq!(data.courses[0].erp_percent, None);
}

#[test]
fn missing_or_blank_required_row_fields_are_drift() {
    let full = row("MOCK301", "Theory");
    for (attr, value) in [
        ("data-code", "MOCK301"),
        ("data-name", "Mock MOCK301"),
        ("data-type", "Theory"),
        ("data-total", "40"),
        ("data-present", "34"),
        ("data-absent", "5"),
        ("data-od", "1"),
    ] {
        // Column vanished entirely.
        let missing = full.replace(&format!("{attr}=\"{value}\""), "");
        assert_layout(parse_attendance(&page(&missing), NOW));
        // Column printed blank is missing, not a half-blank course.
        let blank = full.replace(&format!("{attr}=\"{value}\""), &format!("{attr}=\"  \""));
        assert_layout(parse_attendance(&page(&blank), NOW));
    }
    // A good row does not rescue a drifted one after it.
    let drifted = full.replace("data-od=\"1\"", "");
    assert_layout(parse_attendance(&page(&format!("{full}{drifted}")), NOW));
}

#[test]
fn missing_blank_or_malformed_summary_counts_are_drift() {
    // Marker-only body: summary boxes defaulting to zero is exactly
    // the silent failure the drift guard exists to prevent.
    assert_layout(parse_attendance(MARKER, NOW));
    for (attr, value) in [
        ("data-mock-summary-total", "40"),
        ("data-mock-summary-present", "34"),
        ("data-mock-summary-absent", "5"),
        ("data-mock-summary-od", "1"),
    ] {
        let missing = page(&row("MOCK301", "Theory")).replace(&format!("{attr}=\"{value}\""), "");
        assert_layout(parse_attendance(&missing, NOW));
        let blank = page(&row("MOCK301", "Theory"))
            .replace(&format!("{attr}=\"{value}\""), &format!("{attr}=\"\""));
        assert_layout(parse_attendance(&blank, NOW));
        let malformed = page(&row("MOCK301", "Theory"))
            .replace(&format!("{attr}=\"{value}\""), &format!("{attr}=\"many\""));
        assert_layout(parse_attendance(&malformed, NOW));
    }
}

#[test]
fn percent_bounds_and_shapes() {
    let with_percents = |course: &str, summary: &str| {
        page(&row("MOCK301", "Theory").replace(
            "data-percent=\"85.0\"",
            &format!("data-percent=\"{course}\""),
        ))
        .replace(
            "data-mock-summary-percent=\"85.0\"",
            &format!("data-mock-summary-percent=\"{summary}\""),
        )
    };
    for ok in ["0", "0.0", ".5", "85", "99.99", "100", "100.0"] {
        let data = parse_attendance(&with_percents(ok, ok), NOW)
            .unwrap_or_else(|err| panic!("percent {ok} must parse: {err:?}"));
        assert!(data.courses[0].erp_percent.is_some());
        assert!(data.summary.percent.is_some());
    }
    // Above 100 cannot be a printed attendance figure, in either
    // place; non-plain shapes are a drifted column, not a value.
    for bad in [
        "100.01", "101", "999", "-1", "+85", "1e2", "NaN", "inf", "85%",
    ] {
        assert_layout(parse_attendance(&with_percents(bad, "85.0"), NOW));
        assert_layout(parse_attendance(&with_percents("85.0", bad), NOW));
    }
}

#[test]
fn count_shapes_are_plain_digits_only() {
    let with_total = |total: &str| {
        page(
            &row("MOCK301", "Theory")
                .replace("data-total=\"40\"", &format!("data-total=\"{total}\"")),
        )
    };
    let data = parse_attendance(&with_total("040"), NOW).expect("leading zero parses");
    assert_eq!(data.courses[0].classes_total, 40);
    for bad in ["+40", "-1", "4.0", "40.5", "forty", "4,0", "4294967296"] {
        assert_layout(parse_attendance(&with_total(bad), NOW));
    }
}

#[test]
fn course_code_identity_is_trimmed_and_control_free() {
    let padded = row(" MOCK301 ", "Theory").replace(
        "data-name=\"Mock  MOCK301 \"",
        "data-name=\" Mock Course \"",
    );
    let data = parse_attendance(&page(&padded), NOW).expect("padded identity parses");
    assert_eq!(data.courses[0].course_code, "MOCK301");
    assert_eq!(data.courses[0].course_name, "Mock Course");

    // The code keys the popup request and cache path: a control
    // character is drift, and the error must not echo it.
    let bad = "MOCK\u{7}301";
    match parse_attendance(&page(&row(bad, "Theory")), NOW) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, attendance::PAGE);
            assert!(
                !detail.chars().any(char::is_control),
                "error must not echo the control character: {detail:?}"
            );
        }
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }
}

#[test]
fn semester_session_are_term_identity_not_free_text() {
    // Present, agreeing labels ride verbatim (trimmed).
    let body = format!(
        "{MARKER}<body data-mock-semester=\" Sem 5 \" data-mock-session=\"2026-27\" \
         {SUMMARY}><div data-mock-semester=\"Sem 5\"></div>{}</body>",
        row("MOCK301", "Theory")
    );
    let data = parse_attendance(&body, NOW).expect("term labels parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));

    // Exactly at the TermKey bound is accepted.
    let at_bound = "S".repeat(MAX_TERM_LABEL_CHARS);
    let body = format!(
        "{MARKER}<body data-mock-semester=\"{at_bound}\" data-mock-session=\"{at_bound}\" \
         {SUMMARY}>{}</body>",
        row("MOCK301", "Theory")
    );
    assert!(parse_attendance(&body, NOW).is_ok());

    // Control characters or an over-bound label can never form a
    // TermKey: storing one would file the page under an identity no
    // later fetch may use. Drift, in either label, never echoed.
    let over_bound = "S".repeat(MAX_TERM_LABEL_CHARS + 1);
    for (semester, session) in [
        ("Sem\u{7}5", "2026-27"),
        ("Sem 5", "2026\u{1b}-27"),
        (over_bound.as_str(), "2026-27"),
        ("Sem 5", over_bound.as_str()),
    ] {
        let body = format!(
            "{MARKER}<body data-mock-semester=\"{semester}\" \
             data-mock-session=\"{session}\" {SUMMARY}>{}</body>",
            row("MOCK301", "Theory")
        );
        match parse_attendance(&body, NOW) {
            Err(ErpError::UnrecognisedLayout { page, detail }) => {
                assert_eq!(page, attendance::PAGE);
                assert!(
                    !detail.chars().any(char::is_control),
                    "error must not echo the label: {detail:?}"
                );
            }
            other => panic!("expected UnrecognisedLayout, got {other:?}"),
        }
    }
}

#[test]
fn inconsistent_counts_percent_and_summary_are_carried_verbatim() {
    // Present+Absent+OD != Total, present above total, a printed %
    // consistent with neither OD rule, and summary boxes that do not
    // sum the rows: the identities are inferred, and whether OD
    // counts toward the % is unverified — so all of it is stored as
    // printed for the consistency warnings, never a parse error and
    // never "corrected" by an assumed rule.
    let body = format!(
        "{MARKER}<body data-mock-summary-total=\"999\" data-mock-summary-present=\"1\" \
         data-mock-summary-absent=\"2\" data-mock-summary-od=\"3\" \
         data-mock-summary-percent=\"12.5\">\
         <tr data-mock-row=\"attendance\" data-code=\"MOCK301\" data-name=\"Mock\" \
         data-type=\"Theory\" data-total=\"40\" data-present=\"50\" data-absent=\"5\" \
         data-od=\"5\" data-percent=\"99.0\"></tr>\
         <tr data-mock-row=\"attendance\" data-code=\"MOCK302\" data-name=\"Mock Two\" \
         data-type=\"Lab\" data-total=\"40\" data-present=\"20\" data-absent=\"10\" \
         data-od=\"10\" data-percent=\"60.0\"></tr></body>"
    );
    let data = parse_attendance(&body, NOW).expect("inconsistent page still parses");
    assert_eq!(data.courses[0].classes_present, 50);
    assert_eq!(data.courses[0].erp_percent, Some(99.0));
    assert!(!data.courses[0].counts_add_up());
    assert!(!data.summary_matches_courses());
    assert_eq!(data.summary.total, 999);
    assert_eq!(data.summary.percent, Some(12.5));
    // 20/40 present-only = 50%, (20+10)/40 OD-counts = 75%; the
    // printed 60% matches neither and is reported as such, verbatim.
    assert!(matches!(
        data.courses[1].percent_consistency(),
        PercentConsistency::Inconsistent { erp_percent, .. } if erp_percent == 60.0
    ));
}

#[test]
fn rowless_page_parses_empty_unrecognised_body_is_failure() {
    // Summary boxes survive, course rows vanished: the parse is
    // empty and the ExpectedNonEmpty guard, not the parser, refuses
    // to store it over good cache.
    let data = parse_attendance(&page(""), NOW).expect("rowless page parses");
    assert!(data.courses.is_empty());
    assert_eq!(data.summary.total, 40);
    assert!((pagespec::ATTENDANCE.is_empty)(&data));

    // No mock marker = a body this parser does not recognise (today:
    // anything the real ERP returns, login bounce included) — typed
    // drift, never silent empty, even with lookalike rows/summary.
    for body in [
        String::new(),
        "<html><body>login</body></html>".to_string(),
        format!("<body {SUMMARY}>{}</body>", row("MOCK301", "Theory")),
    ] {
        assert_layout(parse_attendance(&body, NOW));
    }
}

#[test]
fn row_order_and_duplicate_codes_are_preserved_as_printed() {
    // Same code as Theory and Lab rows, out of code order: the
    // parser neither sorts nor dedups — printed order is the data.
    let rows = [
        row("MOCK302", "Theory"),
        row("MOCK301", "Theory"),
        row("MOCK301", "Lab"),
    ]
    .concat();
    let data = parse_attendance(&page(&rows), NOW).expect("rows parse");
    let printed: Vec<(&str, &CourseType)> = data
        .courses
        .iter()
        .map(|course| (course.course_code.as_str(), &course.course_type))
        .collect();
    assert_eq!(
        printed,
        [
            ("MOCK302", &CourseType::Theory),
            ("MOCK301", &CourseType::Theory),
            ("MOCK301", &CourseType::Lab),
        ]
    );
}

#[test]
fn hostile_bodies_fail_typed_never_panic() {
    // Unterminated row tag and duplicate attribute on one row.
    assert_layout(parse_attendance(
        &page("<tr data-mock-row=\"attendance\" data-code=\"MOCK301\""),
        NOW,
    ));
    assert_layout(parse_attendance(
        &page(
            &row("MOCK301", "Theory")
                .replace("data-total=\"40\"", "data-total=\"40\" data-total=\"41\""),
        ),
        NOW,
    ));

    // Lookalike markup in comments/scripts invents no courses, and
    // unknown extra attributes on a real row are inert.
    let body = format!(
        "{MARKER}<body {SUMMARY}>\u{0}héllo \
         <!-- {} --> <script>\"{}\"</script>{}</body>",
        row("FAKE1", "Theory"),
        row("FAKE2", "Theory").replace('"', "\\\""),
        row("MOCK301", "Theory").replace(
            "data-percent=\"85.0\"",
            "data-percent=\"85.0\" data-faculty=\"Invented\" data-history=\"x\"",
        ),
    );
    let data = parse_attendance(&body, NOW).expect("inert garbage parses");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "MOCK301");
    assert!(data.courses[0].history.is_empty());

    // Row flood past the shared page budget is a typed refusal, not
    // unbounded allocation.
    let flood = row("MOCK301", "Theory").repeat(10_001);
    assert_layout(parse_attendance(&page(&flood), NOW));
}
