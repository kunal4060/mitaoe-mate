//! Dedicated tests for the Result Details parser
//! (`parsers::results`), one worker per parser.
//!
//! The tab was EMPTY in the recon session (docs/ERP-DATA-LAYER.md:
//! "Result Details and Marks Details were empty", SGPA/grade/credit
//! schema entirely unverified), so every field here is provisional.
//! These tests pin the contract that must survive the real-layout
//! rewrite, without assuming any SGPA/CGPA scale or grade scheme:
//!
//! - provisional fields are carried verbatim (grade text, course
//!   code/name, semester/session) — no normalisation, no scale check;
//! - an absent/blank optional is `None`, never `0`; a printed `0`
//!   is `Some(0.0)`, a different fact;
//! - SGPA/CGPA are never derived from course rows (or each other):
//!   unprinted stays `None` even when courses are published;
//! - a present-but-non-plain number (sign, exponent, comma, percent,
//!   placeholder text, NaN/inf, overflow) fails loudly as
//!   `UnrecognisedLayout` naming page `results`, never coerces to
//!   `None`/`0`;
//! - an empty recognised page is a legitimate state, an unrecognised
//!   body is a layout error — the two never collapse.
//!
//! Fixtures are invented mock values; no real student data.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::results;
use erp_proto::types::ResultData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(body_attrs: &str, rows: &str) -> String {
    format!("{MARKER}<body {body_attrs}><table>{rows}</table></body>")
}

fn row(attrs: &str) -> String {
    format!("<tr data-mock-row=\"results\" {attrs}></tr>")
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>, detail_part: &str) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "results", "layout error must name the page");
            assert!(
                detail.contains(detail_part),
                "detail {detail:?} must mention {detail_part:?}"
            );
        }
        other => panic!("expected UnrecognisedLayout for results, got {other:?}"),
    }
}

#[test]
fn recon_empty_fixture_is_legitimate_empty_not_zeroes() {
    let data = results::parse_results(include_str!("../fixtures/results.html"), NOW)
        .expect("empty Result Details parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert!(data.courses.is_empty());
    assert_eq!(data.sgpa, None, "unprinted SGPA is unknown, never 0");
    assert_eq!(data.cgpa, None, "unprinted CGPA is unknown, never 0");
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(pagespec::RESULTS.is_empty(&data));
}

#[test]
fn unrecognised_body_fails_loudly_even_though_empty_is_legitimate() {
    // A session-expiry login bounce (HTTP 200, no marker) must not
    // parse as "results not published yet" and erase a good cache.
    assert_layout(
        results::parse_results(
            "<html><body><form>Username Password Login</form></body></html>",
            NOW,
        ),
        "no recognised layout",
    );
    assert_layout(results::parse_results("", NOW), "no recognised layout");
}

#[test]
fn provisional_fields_are_verbatim_and_order_is_kept() {
    let html = page(
        "data-mock-semester=\"Sem 5\" data-mock-session=\"2026-27\" \
         data-mock-sgpa=\"8.75\" data-mock-cgpa=\"8.50\"",
        &format!(
            "{}{}",
            row(
                "data-code=\"MOCK301\" data-name=\"Mock Data Structures &amp; Algorithms\" \
                 data-credits=\"4\" data-grade=\"A+\" data-points=\"10\" data-total=\"92.5\""
            ),
            // Lowercase code and a non-letter grade ride through
            // untouched: no case folding, no grade vocabulary assumed.
            row(
                "data-code=\"mock302\" data-name=\"Mock Lab\" data-credits=\"1.5\" \
                 data-grade=\"Pass\" data-points=\"9.5\" data-total=\"88\""
            ),
        ),
    );
    let data = results::parse_results(&html, NOW).expect("published results parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.sgpa, Some(8.75));
    assert_eq!(data.cgpa, Some(8.5));
    assert_eq!(data.courses.len(), 2);
    let first = &data.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(
        first.course_name.as_deref(),
        Some("Mock Data Structures & Algorithms")
    );
    assert_eq!(first.credits, Some(4.0));
    assert_eq!(first.grade.as_deref(), Some("A+"));
    assert_eq!(first.grade_points, Some(10.0));
    assert_eq!(first.total_marks, Some(92.5));
    let second = &data.courses[1];
    assert_eq!(second.course_code, "mock302");
    assert_eq!(second.credits, Some(1.5));
    assert_eq!(second.grade.as_deref(), Some("Pass"));
    assert!(!pagespec::RESULTS.is_empty(&data));
}

#[test]
fn absent_and_blank_optionals_are_none_never_zero() {
    // Bare row + blank-string optionals + blank page figures: every
    // unprinted provisional number is unknown, not a printed zero.
    let html = page(
        "data-mock-sgpa=\"  \" data-mock-cgpa=\"\"",
        &format!(
            "{}{}",
            row("data-code=\"MOCK301\""),
            row("data-code=\"MOCK302\" data-name=\"  \" data-credits=\"\" \
                 data-grade=\" \" data-points=\"  \" data-total=\"\""),
        ),
    );
    let data = results::parse_results(&html, NOW).expect("bare rows parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.sgpa, None);
    assert_eq!(data.cgpa, None);
    for course in &data.courses {
        assert_eq!(course.course_name, None);
        assert_eq!(course.credits, None, "unprinted credits are not 0");
        assert_eq!(course.grade, None);
        assert_eq!(course.grade_points, None, "unprinted points are not 0");
        assert_eq!(course.total_marks, None, "unprinted total is not 0");
    }
}

#[test]
fn printed_zero_is_some_zero_distinct_from_absent() {
    let html = page(
        "data-mock-sgpa=\"0\" data-mock-cgpa=\"0.0\"",
        &row("data-code=\"MOCK301\" data-credits=\"0\" data-grade=\"F\" \
             data-points=\"0\" data-total=\"0\""),
    );
    let data = results::parse_results(&html, NOW).expect("printed zeroes parse");
    assert_eq!(data.sgpa, Some(0.0));
    assert_eq!(data.cgpa, Some(0.0));
    let course = &data.courses[0];
    assert_eq!(course.credits, Some(0.0));
    assert_eq!(course.grade_points, Some(0.0));
    assert_eq!(course.total_marks, Some(0.0));
    assert!(!pagespec::RESULTS.is_empty(&data), "a printed 0 is data");

    // The cache JSON keeps the distinction: null vs 0.0.
    let json = serde_json::to_string(&data).expect("cache JSON");
    assert!(
        json.contains("\"sgpa\":0.0"),
        "printed zero serialises: {json}"
    );
    let absent = results::parse_results(MARKER, NOW).expect("empty parses");
    let json = serde_json::to_string(&absent).expect("cache JSON");
    assert!(
        json.contains("\"sgpa\":null"),
        "absent serialises null: {json}"
    );
    let back: ResultData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, absent);
}

#[test]
fn sgpa_cgpa_are_never_derived_from_rows_or_each_other() {
    // Courses with credits/points but no printed SGPA/CGPA: the
    // parser must not invent a scheme and compute one.
    let html = page(
        "",
        &row("data-code=\"MOCK301\" data-credits=\"4\" data-grade=\"A\" \
             data-points=\"10\" data-total=\"95\""),
    );
    let data = results::parse_results(&html, NOW).expect("rows without SGPA parse");
    assert_eq!(data.sgpa, None, "SGPA is ERP-printed or unknown");
    assert_eq!(data.cgpa, None, "CGPA is ERP-printed or unknown");

    // SGPA printed, CGPA not: CGPA does not fall back to SGPA.
    let html = page("data-mock-sgpa=\"9.25\"", &row("data-code=\"MOCK301\""));
    let data = results::parse_results(&html, NOW).expect("SGPA-only page parses");
    assert_eq!(data.sgpa, Some(9.25));
    assert_eq!(data.cgpa, None);

    // A printed SGPA that disagrees with the rows is kept verbatim:
    // ERP-printed wins, the parser does not "correct" it.
    let html = page(
        "data-mock-sgpa=\"7.0\"",
        &row("data-code=\"MOCK301\" data-credits=\"4\" data-points=\"10\""),
    );
    let data = results::parse_results(&html, NOW).expect("disagreeing SGPA parses");
    assert_eq!(data.sgpa, Some(7.0));
}

#[test]
fn no_scale_is_assumed_for_any_provisional_number() {
    // Scales are unverified (10-point, 4-point and percent are all
    // still possible), so no upper cap may reject a printed figure.
    // If a cap is ever wanted, it needs a captured real result first.
    let html = page(
        "data-mock-sgpa=\"85.5\" data-mock-cgpa=\"84.25\"",
        &row(
            "data-code=\"MOCK301\" data-credits=\"20\" data-points=\"100\" \
             data-total=\"450\"",
        ),
    );
    let data = results::parse_results(&html, NOW).expect("uncapped figures parse");
    assert_eq!(data.sgpa, Some(85.5));
    assert_eq!(data.cgpa, Some(84.25));
    assert_eq!(data.courses[0].credits, Some(20.0));
    assert_eq!(data.courses[0].grade_points, Some(100.0));
    assert_eq!(data.courses[0].total_marks, Some(450.0));
}

#[test]
fn plain_decimal_shapes_parse() {
    // The plain shapes an ERP prints: integer, fraction, leading-dot
    // and trailing-dot decimals, and outer padding (trimmed like
    // every other mock attribute).
    let html = page(
        "data-mock-sgpa=\" 8.75 \"",
        &row(
            "data-code=\"MOCK301\" data-credits=\".5\" data-points=\"9.\" \
             data-total=\" 92 \"",
        ),
    );
    let data = results::parse_results(&html, NOW).expect("plain decimals parse");
    assert_eq!(data.sgpa, Some(8.75));
    assert_eq!(data.courses[0].credits, Some(0.5));
    assert_eq!(data.courses[0].grade_points, Some(9.0));
    assert_eq!(data.courses[0].total_marks, Some(92.0));
}

#[test]
fn non_plain_row_numbers_fail_loudly_per_field() {
    // Every provisional row number is strict plain decimal. A
    // drifted column (signed, exponent, grouped, percent, ratio,
    // placeholder text, NaN/inf, overflow) must error naming the
    // field — never coerce to None or 0 and publish a wrong result.
    let shapes = [
        "+4", "-1", "1e1", "4,5", "1,000", "92%", "92/100", "AB", "--", "NaN", "inf", "4.5.6", ".",
        "0x10", "4 5",
    ];
    for key in ["credits", "points", "total"] {
        for shape in shapes {
            let html = page(
                "",
                &row(&format!("data-code=\"MOCK301\" data-{key}=\"{shape}\"")),
            );
            assert_layout(
                results::parse_results(&html, NOW),
                &format!("data-{key} is not a number"),
            );
        }
        // Plain digits that overflow f32 are drift, not infinity.
        let huge = "9".repeat(400);
        let html = page(
            "",
            &row(&format!("data-code=\"MOCK301\" data-{key}=\"{huge}\"")),
        );
        assert_layout(
            results::parse_results(&html, NOW),
            &format!("data-{key} is not a number"),
        );
    }
}

#[test]
fn non_plain_sgpa_cgpa_fail_loudly_per_field() {
    let shapes = [
        "+8.5", "-1", "8.5e0", "8,5", "85%", "AB", "--", "NaN", "inf", "-inf", "8.5.1", ".",
    ];
    for key in ["sgpa", "cgpa"] {
        for shape in shapes {
            let html = page(&format!("data-mock-{key}=\"{shape}\""), "");
            assert_layout(
                results::parse_results(&html, NOW),
                &format!("data-mock-{key} is not a number"),
            );
        }
        let huge = "9".repeat(400);
        let html = page(&format!("data-mock-{key}=\"{huge}\""), "");
        assert_layout(
            results::parse_results(&html, NOW),
            &format!("data-mock-{key} is not a number"),
        );
    }
}

#[test]
fn course_code_identity_is_required_and_control_free() {
    for attrs in [
        "data-grade=\"A\"",                  // missing
        "data-code=\"  \" data-grade=\"A\"", // blank is not an identity
        "data-code=\"MOCK\u{7}301\"",        // control character
        "data-code=\"MOCK\n301\"",           // embedded newline
    ] {
        assert_layout(
            results::parse_results(&page("", &row(attrs)), NOW),
            "data-code",
        );
    }
    // One drifted row fails the whole page: no partial result list
    // may be published as if it were the semester's result.
    let html = page(
        "data-mock-sgpa=\"8.75\"",
        &format!(
            "{}{}",
            row("data-code=\"MOCK301\" data-grade=\"A\""),
            row("data-grade=\"B\""),
        ),
    );
    assert_layout(results::parse_results(&html, NOW), "data-code");
}

#[test]
fn duplicate_course_rows_are_never_silently_dropped_or_merged() {
    // Whether the ERP can print one code twice (repeat/backlog
    // attempt) is unverified, so the parser carries both lines
    // verbatim; deduping here would silently lose a printed line.
    // Decision to revisit against the first non-empty capture.
    let html = page(
        "",
        &format!(
            "{}{}",
            row("data-code=\"MOCK301\" data-grade=\"F\" data-points=\"0\""),
            row("data-code=\"MOCK301\" data-grade=\"B\" data-points=\"8\""),
        ),
    );
    let data = results::parse_results(&html, NOW).expect("duplicate codes parse");
    assert_eq!(data.courses.len(), 2);
    assert_eq!(data.courses[0].grade.as_deref(), Some("F"));
    assert_eq!(data.courses[1].grade.as_deref(), Some("B"));
}

#[test]
fn unknown_extra_attributes_do_not_break_the_parse() {
    // Forward compatibility: columns the provisional schema does not
    // know yet must not fail the page (they are dropped until the
    // schema is verified — flagged, not silently trusted).
    let html = page(
        "data-mock-semester=\"Sem 5\" data-mock-result-date=\"2026-12-20\"",
        &row(
            "data-code=\"MOCK301\" data-grade=\"A\" data-result-status=\"Pass\" \
             data-internal=\"30\"",
        ),
    );
    let data = results::parse_results(&html, NOW).expect("extra attributes parse");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].grade.as_deref(), Some("A"));
    assert_eq!(data.sgpa, None);
}

#[test]
fn fetched_at_is_stamped_verbatim() {
    let data = results::parse_results(MARKER, 0).expect("empty parses");
    assert_eq!(data.fetched_at_unix, 0);
    let data = results::parse_results(MARKER, u64::MAX).expect("empty parses");
    assert_eq!(data.fetched_at_unix, u64::MAX);
}
