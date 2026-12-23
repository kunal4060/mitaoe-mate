//! Dedicated tests for the Result Details parser
//! (`parsers::results`), one worker per parser.
//!
//! Real shape verified 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): Semester/Year radios
//! [I | II], then a table with exact headers [Show | Session |
//! Section | Registered Courses | Failed Courses | Registered
//! Credits | Earned Credits | SGPA | CGPA | Result Date], one row
//! per semester, Show cell empty. The real-shape tests at the
//! bottom pin that anchor (the earlier course-code/grade and
//! label/inline-SGPA guesses are pruned and must not anchor); the
//! mock fixture format remains a fixtures-only fallback. These
//! tests pin the contract on both paths:
//!
//! - printed fields are carried verbatim (session/section/result
//!   date, SGPA/CGPA) — no normalisation, no scale check;
//! - an absent/blank optional is `None`, never `0`; a printed `0`
//!   is `Some(0)`/`Some(0.0)`, a different fact;
//! - SGPA/CGPA are never recomputed from credits, counts or each
//!   other; registered/earned credits stay separate;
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
    assert!(data.summaries.is_empty());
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
        "no results table header",
    );
    assert_layout(results::parse_results("", NOW), "no results table header");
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

// ---------------------------------------------------------------------------
// Real HTML table shape, verified 22 Dec 2026
// (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): Semester/Year radios
// [I | II] first (request builder's job), then a table with the
// exact headers below, one row per semester, first Show cell empty.
// Session/section/date labels and every Sem I/II figure are
// invented; only the header shape is the verified one. (The real
// capture's grades must never be copied into this public repo.)
// ---------------------------------------------------------------------------

const REAL_HEADER: &str = "<tr><th>Show</th><th>Session</th><th>Section</th>\
    <th>Registered Courses</th><th>Failed Courses</th>\
    <th>Registered Credits</th><th>Earned Credits</th>\
    <th>SGPA</th><th>CGPA</th><th>Result Date</th></tr>";

fn real_page(rows: &str) -> String {
    format!(
        "<html><body><h3>Result Details</h3>\
         <table><tr><td>Student Complete Detail</td><td>Result Details</td></tr></table>\
         <table class=\"grid\">{REAL_HEADER}{rows}</table></body></html>"
    )
}

/// One summary row in the verified shape; Show cell empty.
#[allow(
    clippy::too_many_arguments,
    reason = "test fixture builder mirrors the nine printed summary columns one-to-one"
)]
fn summary_row(
    session: &str,
    section: &str,
    registered: &str,
    failed: &str,
    reg_credits: &str,
    earned_credits: &str,
    sgpa: &str,
    cgpa: &str,
    date: &str,
) -> String {
    format!(
        "<tr><td></td><td>{session}</td><td>{section}</td><td>{registered}</td>\
         <td>{failed}</td><td>{reg_credits}</td><td>{earned_credits}</td>\
         <td>{sgpa}</td><td>{cgpa}</td><td>{date}</td></tr>"
    )
}

#[test]
fn real_semester_i_row_exact_headers_verbatim() {
    let html = real_page(&summary_row(
        "SESSION-A",
        "SEC-1",
        "12",
        "0",
        "22",
        "22",
        "7.42",
        "7.42",
        "01-Jan-2026",
    ));
    let data = results::parse_results(&html, NOW).expect("Sem I row parses");
    assert_eq!(data.summaries.len(), 1);
    let summary = &data.summaries[0];
    assert_eq!(summary.session.as_deref(), Some("SESSION-A"));
    assert_eq!(summary.section.as_deref(), Some("SEC-1"));
    assert_eq!(summary.registered_courses, Some(12));
    assert_eq!(summary.failed_courses, Some(0), "printed 0 failed is data");
    assert_eq!(summary.registered_credits, Some(22.0));
    assert_eq!(summary.earned_credits, Some(22.0));
    assert_eq!(summary.sgpa, Some(7.42), "printed SGPA verbatim");
    assert_eq!(summary.cgpa, Some(7.42));
    assert_eq!(summary.result_date.as_deref(), Some("01-Jan-2026"));
    // Legacy mirrors; the table prints no semester and no courses.
    assert_eq!(data.session.as_deref(), Some("SESSION-A"));
    assert_eq!(data.sgpa, Some(7.42));
    assert_eq!(data.cgpa, Some(7.42));
    assert_eq!(
        data.semester, None,
        "no checked radio printed, none invented"
    );
    assert!(data.courses.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(!pagespec::RESULTS.is_empty(&data));

    // Cache JSON round-trips the summary, and pre-summaries cache
    // JSON (no `summaries` key) still deserialises as empty.
    let json = serde_json::to_string(&data).expect("cache JSON");
    let back: ResultData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
    let old: ResultData = serde_json::from_str(
        "{\"semester\":null,\"session\":null,\"courses\":[],\"sgpa\":null,\
         \"cgpa\":null,\"fetched_at_unix\":0}",
    )
    .expect("old cache JSON deserializes");
    assert!(old.summaries.is_empty());
}

#[test]
fn real_semester_ii_row_and_both_rows_keep_printed_order() {
    // Sem II on its own page (radio II selected): SGPA 7.58 with
    // CGPA 7.51 — the CGPA is the printed figure, never recomputed
    // from the two SGPAs or the credits.
    let html = real_page(&summary_row(
        "SESSION-B",
        "SEC-1",
        "12",
        "0",
        "22",
        "22",
        "7.58",
        "7.51",
        "01-Jun-2026",
    ));
    let data = results::parse_results(&html, NOW).expect("Sem II row parses");
    assert_eq!(data.summaries.len(), 1);
    assert_eq!(data.summaries[0].sgpa, Some(7.58));
    assert_eq!(data.summaries[0].cgpa, Some(7.51));
    assert_eq!(data.sgpa, Some(7.58));
    assert_eq!(data.cgpa, Some(7.51));

    // Both semesters in one table: both rows kept in printed
    // order, registered/earned credits and counts stay separate,
    // and the legacy mirror follows the last row.
    let html = real_page(&format!(
        "{}{}",
        summary_row(
            "SESSION-A",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "7.42",
            "7.42",
            "01-Jan-2026"
        ),
        summary_row(
            "SESSION-B",
            "SEC-2",
            "12",
            "1",
            "22",
            "20",
            "7.58",
            "7.51",
            "01-Jun-2026"
        ),
    ));
    let data = results::parse_results(&html, NOW).expect("both rows parse");
    assert_eq!(data.summaries.len(), 2);
    assert_eq!(data.summaries[0].session.as_deref(), Some("SESSION-A"));
    assert_eq!(data.summaries[1].session.as_deref(), Some("SESSION-B"));
    assert_eq!(data.summaries[1].section.as_deref(), Some("SEC-2"));
    assert_eq!(data.summaries[1].failed_courses, Some(1));
    assert_eq!(data.summaries[1].registered_credits, Some(22.0));
    assert_eq!(data.summaries[1].earned_credits, Some(20.0));
    assert_eq!(data.session.as_deref(), Some("SESSION-B"));
    assert_eq!(data.sgpa, Some(7.58));
    assert_eq!(data.cgpa, Some(7.51));
}

#[test]
fn real_placeholders_are_none_and_printed_zeroes_are_data() {
    let html = real_page(&summary_row(
        "SESSION-A",
        "-",
        "-",
        "-",
        "-",
        "-",
        "-",
        "-",
        "-",
    ));
    let data = results::parse_results(&html, NOW).expect("placeholder row parses");
    let summary = &data.summaries[0];
    assert_eq!(summary.section, None);
    assert_eq!(summary.registered_courses, None, "unprinted is not 0");
    assert_eq!(summary.failed_courses, None);
    assert_eq!(summary.registered_credits, None);
    assert_eq!(summary.earned_credits, None);
    assert_eq!(summary.sgpa, None, "unprinted SGPA never derived");
    assert_eq!(summary.cgpa, None);
    assert_eq!(summary.result_date, None);
    assert_eq!(data.sgpa, None);

    let html = real_page(&summary_row(
        "SESSION-A",
        "SEC-1",
        "0",
        "0",
        "0",
        "0.0",
        "0",
        "0.00",
        "01-Jan-2026",
    ));
    let data = results::parse_results(&html, NOW).expect("printed zeroes parse");
    let summary = &data.summaries[0];
    assert_eq!(summary.registered_courses, Some(0));
    assert_eq!(summary.failed_courses, Some(0));
    assert_eq!(summary.registered_credits, Some(0.0));
    assert_eq!(summary.earned_credits, Some(0.0));
    assert_eq!(summary.sgpa, Some(0.0));
    assert_eq!(summary.cgpa, Some(0.0));
}

#[test]
fn real_recognised_empties_never_collapse_with_drift() {
    // Anchored header + no-records row: the empty tab.
    let data = results::parse_results(
        &real_page("<tr><td colspan=\"10\">No records found</td></tr>"),
        NOW,
    )
    .expect("no-records table is a recognised empty");
    assert!(data.summaries.is_empty());
    assert_eq!((data.sgpa, data.cgpa), (None, None));
    assert!(pagespec::RESULTS.is_empty(&data));

    // Anchored header with no rows at all is likewise empty.
    let data = results::parse_results(&real_page(""), NOW).expect("header-only parses");
    assert!(data.summaries.is_empty());

    // No table, but the page identifies itself (heading) and prints
    // the empty marker: recognised empty, still no invented figures.
    let data = results::parse_results(
        "<html><body><h3>Result Details</h3><div>No records found</div></body></html>",
        NOW,
    )
    .expect("heading + no-records is a recognised empty");
    assert!(data.summaries.is_empty());
    assert_eq!(data.sgpa, None);

    // A result grid id + empty marker identifies the page too.
    let data = results::parse_results(
        "<table id=\"ctl00_gvResult\"><tr><td>No Record Found</td></tr></table>",
        NOW,
    )
    .expect("result grid + no-records is a recognised empty");
    assert!(data.summaries.is_empty());

    // Nav chrome alone does not identify the page: a tab link plus
    // another grid's empty marker is drift, not "not published".
    assert_layout(
        results::parse_results(
            "<html><body><a href=\"#\">Result Details</a>\
             <div>No records found</div></body></html>",
            NOW,
        ),
        "no results table header",
    );
    // Heading without the marker, and marker without the heading,
    // are each only half the empty shape.
    for html in [
        "<h3>Result Details</h3><div>Loading</div>",
        "<div>No records found</div>",
    ] {
        assert_layout(results::parse_results(html, NOW), "no results table header");
    }
}

#[test]
fn real_pre_selection_radio_page_is_recon_pending_never_empty() {
    // FIX E (browser-proven 23 Dec 2026): Result Details offers
    // Semester/Year radios I | II only and the table appears
    // after a selection. The generic tab GET lands here; the
    // radio postback mechanics are uncaptured, so this is the
    // honest unavailable state — ReconPending, never a recognised
    // empty ("not published" would be false: results sit behind
    // the radios) and never layout drift. Invented markup in the
    // generic ASP.NET radio+label shape; no real figures.
    for html in [
        // Wrapping labels, nothing checked.
        "<html><body><h3>Result Details</h3>\
         <label><input type=\"radio\" name=\"sem\" value=\"1\">I</label>\
         <label><input type=\"radio\" name=\"sem\" value=\"2\">II</label></body></html>",
        // Sibling labels (RadioButtonList shape), plus a
        // no-records placeholder grid: still pre-selection, the
        // empty shape must not win.
        "<html><body><div>Result Details</div>\
         <input id=\"r1\" type=\"radio\" name=\"sem\" value=\"1\"><label for=\"r1\">I</label>\
         <input id=\"r2\" type=\"radio\" name=\"sem\" value=\"2\"><label for=\"r2\">II</label>\
         <table id=\"gvResult\"><tr><td>No records found</td></tr></table></body></html>",
    ] {
        assert_eq!(
            results::parse_results(html, NOW),
            Err(ErpError::ReconPending("results".to_string())),
            "{html}"
        );
    }
    // Not the pre-selection shape: a neighbouring tab's radios
    // (Semester/Session, no roman labels) beside nav chrome, a
    // single roman radio, and checked radios with no table and
    // no empty marker all stay loud layout drift.
    for html in [
        "<a href=\"#\">Result Details</a>\
         <label><input type=\"radio\" checked>Semester</label>\
         <label><input type=\"radio\">Session</label>",
        "<h3>Result Details</h3><label><input type=\"radio\">I</label>",
        "<h3>Result Details</h3>\
         <label><input type=\"radio\">I</label>\
         <label><input type=\"radio\" checked=\"checked\">II</label><div>Loading</div>",
    ] {
        assert_layout(results::parse_results(html, NOW), "no results table header");
    }
    // A checked selection with a no-records marker is the honest
    // empty for that semester, labelled by the printed radio.
    let data = results::parse_results(
        "<h3>Result Details</h3>\
         <label><input type=\"radio\" name=\"sem\">I</label>\
         <label><input type=\"radio\" name=\"sem\" checked>II</label>\
         <div>No records found</div>",
        NOW,
    )
    .expect("checked radio + no-records is a recognised empty");
    assert!(data.summaries.is_empty());
    assert_eq!(data.semester.as_deref(), Some("II"));
    assert_eq!((data.sgpa, data.cgpa), (None, None));
}

#[test]
fn real_checked_radio_labels_the_row_semester_figures_verbatim() {
    // One selection, one printed row: the checked radio's roman
    // label is the row's semester identity; SGPA/CGPA are the
    // printed figures verbatim (invented here), CGPA never
    // recomputed from SGPA or credits.
    let html = format!(
        "<html><body><h3>Result Details</h3>\
         <input id=\"r1\" type=\"radio\" name=\"sem\" value=\"1\"><label for=\"r1\">I</label>\
         <input id=\"r2\" type=\"radio\" name=\"sem\" value=\"2\" checked=\"checked\">\
         <label for=\"r2\">II</label>\
         <table class=\"grid\">{REAL_HEADER}{}</table></body></html>",
        summary_row(
            "SESSION-B",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "7.58",
            "7.51",
            "01-Jun-2026"
        )
    );
    let data = results::parse_results(&html, NOW).expect("selected Sem II page parses");
    assert_eq!(data.semester.as_deref(), Some("II"));
    assert_eq!(data.summaries.len(), 1);
    assert_eq!(data.summaries[0].sgpa, Some(7.58));
    assert_eq!(data.summaries[0].cgpa, Some(7.51));
    assert_eq!(data.cgpa, Some(7.51), "printed CGPA, never recomputed");

    // No checked radio beside the table: semester stays unknown,
    // never inferred from the single row's position.
    let html = format!(
        "<h3>Result Details</h3>\
         <label><input type=\"radio\" name=\"sem\">I</label>\
         <label><input type=\"radio\" name=\"sem\">II</label>\
         <table class=\"grid\">{REAL_HEADER}{}</table>",
        summary_row(
            "SESSION-A",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "7.42",
            "7.42",
            "01-Jan-2026"
        )
    );
    let data = results::parse_results(&html, NOW).expect("unchecked radios + table parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.summaries.len(), 1);

    // Two checked radios are ambiguous: no label is guessed.
    let html = format!(
        "<h3>Result Details</h3>\
         <label><input type=\"radio\" name=\"a\" checked>I</label>\
         <label><input type=\"radio\" name=\"b\" checked>II</label>\
         <table class=\"grid\">{REAL_HEADER}{}</table>",
        summary_row(
            "SESSION-A",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "7.42",
            "7.42",
            "01-Jan-2026"
        )
    );
    let data = results::parse_results(&html, NOW).expect("ambiguous radios + table parses");
    assert_eq!(data.semester, None);
}

#[test]
fn real_table_boundaries_and_fake_tables() {
    // A fake anchored table inside a comment/script is text; the
    // real table follows. A pager row ends the summaries and rows
    // of the next table never leak into this one.
    let html = format!(
        "<!-- <table>{REAL_HEADER}\
         <tr><td></td><td>FAKE</td><td>X</td><td>1</td><td>0</td><td>1</td>\
         <td>1</td><td>9.99</td><td>9.99</td><td>01-Jan-2026</td></tr></table> -->\
         <script>var t = '{REAL_HEADER}';</script>\
         {}\
         <table><tr><td>SESSION-LEAK</td><td>9.99</td></tr></table>",
        real_page(&format!(
            "{}<tr><td colspan=\"10\">1</td></tr>",
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "0",
                "22",
                "22",
                "7.42",
                "7.42",
                "01-Jan-2026"
            )
        ))
    );
    let data = results::parse_results(&html, NOW).expect("real table parses");
    assert_eq!(data.summaries.len(), 1);
    assert_eq!(data.summaries[0].session.as_deref(), Some("SESSION-A"));
    assert_eq!(data.summaries[0].sgpa, Some(7.42));
}

#[test]
fn real_pruned_guesses_and_neighbouring_tabs_do_not_anchor() {
    for html in [
        // Login bounce / no anchored header at all.
        "<html><body>Please login</body></html>",
        // Pruned guess: course code + grade table.
        "<table><tr><th>Subject Code</th><th>Subject Name</th><th>Grade</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>A</td></tr></table>",
        // Pruned guess: credits + total marks table.
        "<table><tr><th>Subject Code</th><th>Credits</th><th>Total Marks</th></tr>\
         <tr><td>2310211T</td><td>4</td><td>90</td></tr></table>",
        // Pruned guess: SGPA/CGPA label/value rows and inline text.
        "<table><tr><td>SGPA</td><td>8.75</td></tr>\
         <tr><td>CGPA</td><td>8.50</td></tr></table>",
        "<div>SGPA : 8.75</div><div>CGPA : 8.50</div>",
        // Course Registered shape (real headers of the neighbour tab).
        "<table><tr><th>Course Code</th><th>Course Name</th><th>Course Credit</th>\
         <th>Semester</th><th>Section</th><th>Course Status</th><th>Course Type</th>\
         <th>Exam Type</th><th>Registration Type</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>4</td><td>III</td><td>SEC-1</td>\
         <td>Registered</td><td>Regular</td><td>Regular</td><td>Regular</td></tr></table>",
        // Internal Marks shape.
        "<table><tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th>\
         <th>Internal Mark</th></tr>\
         <tr><td>2310211T</td><td>SESSION-A</td><td>Mock</td><td>14</td></tr></table>",
        // Renamed column (synonym) does not anchor.
        "<table><tr><th>Show</th><th>Session</th><th>Section</th>\
         <th>Registered Courses</th><th>Failed Courses</th>\
         <th>Registered Credits</th><th>Earned Credits</th>\
         <th>Semester GPA</th><th>CGPA</th><th>Result Date</th></tr></table>",
        // Missing Show column does not anchor.
        "<table><tr><th>Session</th><th>Section</th>\
         <th>Registered Courses</th><th>Failed Courses</th>\
         <th>Registered Credits</th><th>Earned Credits</th>\
         <th>SGPA</th><th>CGPA</th><th>Result Date</th></tr></table>",
        // Extra column does not anchor.
        "<table><tr><th>Show</th><th>Session</th><th>Section</th>\
         <th>Registered Courses</th><th>Failed Courses</th>\
         <th>Registered Credits</th><th>Earned Credits</th>\
         <th>SGPA</th><th>CGPA</th><th>Result Date</th><th>Remarks</th></tr></table>",
        // Reordered columns do not anchor.
        "<table><tr><th>Show</th><th>Section</th><th>Session</th>\
         <th>Registered Courses</th><th>Failed Courses</th>\
         <th>Registered Credits</th><th>Earned Credits</th>\
         <th>SGPA</th><th>CGPA</th><th>Result Date</th></tr></table>",
    ] {
        assert_layout(results::parse_results(html, NOW), "no results table header");
    }
}

#[test]
fn real_drifted_row_fails_whole_page_loudly() {
    // Wrong width: a summary row missing its Result Date cell.
    assert_layout(
        results::parse_results(
            &real_page(
                "<tr><td></td><td>SESSION-A</td><td>SEC-1</td><td>12</td><td>0</td>\
                 <td>22</td><td>22</td><td>7.42</td><td>7.42</td></tr>",
            ),
            NOW,
        ),
        "results row has 9 cells",
    );
    // Non-plain figures per field, naming the field: counts reject
    // decimals/signs, credits and GPAs reject grouped/percent text.
    for (row, detail) in [
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12.0",
                "0",
                "22",
                "22",
                "7.42",
                "7.42",
                "01-Jan-2026",
            ),
            "registered courses cell is not a plain count",
        ),
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "-1",
                "22",
                "22",
                "7.42",
                "7.42",
                "01-Jan-2026",
            ),
            "failed courses cell is not a plain count",
        ),
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "0",
                "22,0",
                "22",
                "7.42",
                "7.42",
                "01-Jan-2026",
            ),
            "registered credits cell is not a plain number",
        ),
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "0",
                "22",
                "22%",
                "7.42",
                "7.42",
                "01-Jan-2026",
            ),
            "earned credits cell is not a plain number",
        ),
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "0",
                "22",
                "22",
                "8,14",
                "7.42",
                "01-Jan-2026",
            ),
            "sgpa cell is not a plain number",
        ),
        (
            summary_row(
                "SESSION-A",
                "SEC-1",
                "12",
                "0",
                "22",
                "22",
                "7.42",
                "7.42/10",
                "01-Jan-2026",
            ),
            "cgpa cell is not a plain number",
        ),
    ] {
        assert_layout(results::parse_results(&real_page(&row), NOW), detail);
    }
    // One good row plus one drifted row: no partial result list.
    let html = real_page(&format!(
        "{}{}",
        summary_row(
            "SESSION-A",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "7.42",
            "7.42",
            "01-Jan-2026"
        ),
        summary_row(
            "SESSION-B",
            "SEC-1",
            "12",
            "0",
            "22",
            "22",
            "eight",
            "7.51",
            "01-Jun-2026"
        ),
    ));
    assert_layout(
        results::parse_results(&html, NOW),
        "sgpa cell is not a plain number",
    );
}
