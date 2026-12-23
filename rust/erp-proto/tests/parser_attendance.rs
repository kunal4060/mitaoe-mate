//! Contract tests for the `attendance` parser alone: both real
//! shapes (22 Dec 2026) — Shape A (Attendance Details tab: Course
//! Code/Name/Component/Course Type/Faculty Name/Total Classes/
//! Present/Absent/%, no per-subject OD) and Shape B (Student
//! Attendance Details: Course Code/Name/Subject Type/Total Classes/
//! Total Present/Total Absent/Total OD/Total Attendance(%)); summary
//! Total Classes/Present/Absent/OD/percent in both (`%` label in A,
//! `Total Attendance (%)` in B).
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
//! No payment surface exists on this page. Mock fixtures pin the
//! contract above (mock fallback kept for now; remove before ship);
//! the real-shape fixtures (`fixtures_real_attendance.rs`, 22 Dec
//! 2026 structures, invented names/counts) pin the real HTML table
//! extraction for both shapes: exact header-text anchoring (no
//! guessed synonyms, hybrid headers are drift), Shape A per-subject
//! OD as `None` with Faculty Name/Component stored verbatim, Shape B
//! ASP.NET id-segment matching (`lvAttendanceDetails` / `lnkccode`)
//! and its 5x2 summary block, and a login bounce reading as
//! `SessionExpired`, not drift.

use erp_proto::cache_guard::EmptyPolicy;
use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::attendance::{self, parse_attendance};
use erp_proto::term::MAX_TERM_LABEL_CHARS;
use erp_proto::types::{CourseType, PercentConsistency};

#[path = "fixtures_real_attendance.rs"]
mod fixtures_real_attendance;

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
        (40, 34, 5, Some(1), Some(85.0))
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

    // No mock marker and no real summary/subject table = a body this
    // parser does not recognise — typed drift, never silent empty,
    // even with lookalike mock rows/summary attributes. (A real
    // login bounce carries a password field and reads as
    // SessionExpired instead; see the real-shape tests below. The
    // bare word "login" alone is not that signal.)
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

#[test]
fn real_check_sem_iii_codes_summary_and_verbatim_spelling() {
    // Real check 22 Dec 2026 structure: Sem III summary 130 total /
    // 116 present / 14 absent / OD 0 at 89.23%, seven subjects with
    // digit+T/L codes, and the ERP's own 'ENVORONMENTAL SCIENCE'
    // spelling carried verbatim (never "corrected"). Per-subject
    // counts below are mock, chosen to sum to the real summary.
    let rows = [
        ("2301286T", "Mock Subject A", "Theory", 20, 18, 2),
        // Same code/spelling pairing as fixtures_real_attendance.rs.
        ("2301287T", "ENVORONMENTAL SCIENCE", "Theory", 20, 18, 2),
        ("2310212T", "Mock Subject C", "Theory", 20, 17, 3),
        ("2310214L", "Mock Lab D", "Lab", 15, 14, 1),
        ("2310218L", "Mock Lab E", "Lab", 15, 13, 2),
        ("2310218T", "Mock Subject F", "Theory", 20, 18, 2),
        ("2310261L", "Mock Lab G", "Lab", 20, 18, 2),
    ];
    let mut body = String::from(
        "<!-- MOCK FIXTURE --><body data-mock-semester=\"Sem III\" \
         data-mock-summary-total=\"130\" data-mock-summary-present=\"116\" \
         data-mock-summary-absent=\"14\" data-mock-summary-od=\"0\" \
         data-mock-summary-percent=\"89.23\">",
    );
    for (code, name, kind, total, present, absent) in rows {
        body.push_str(&format!(
            "<tr data-mock-row=\"attendance\" data-code=\"{code}\" \
             data-name=\"{name}\" data-type=\"{kind}\" data-total=\"{total}\" \
             data-present=\"{present}\" data-absent=\"{absent}\" data-od=\"0\"></tr>"
        ));
    }
    body.push_str("</body>");
    let data = parse_attendance(&body, NOW).expect("real-shape attendance parses");
    assert_eq!(data.semester.as_deref(), Some("Sem III"));
    assert_eq!(
        (
            data.summary.total,
            data.summary.present,
            data.summary.absent,
            data.summary.od,
            data.summary.percent,
        ),
        (130, 116, 14, 0, Some(89.23))
    );
    assert!(data.summary_matches_courses());
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "2301286T", "2301287T", "2310212T", "2310214L", "2310218L", "2310218T", "2310261L"
        ],
        "full digit+T/L code is the identity; 2310218L != 2310218T"
    );
    assert_eq!(data.courses[1].course_name, "ENVORONMENTAL SCIENCE");
    assert_eq!(data.courses[3].course_type, CourseType::Lab);
    assert_eq!(data.courses[5].course_type, CourseType::Theory);
}

// ---------------------------------------------------------------------------
// Real-shape HTML table extraction (22 Dec 2026 real check structure).
// ---------------------------------------------------------------------------

/// A real-shape page around a caller-built subject table.
fn real_page(subject_table_inner: &str) -> String {
    format!(
        "<html><body><form id=\"form1\">{}\
         <div id=\"ctl00_ContentPlaceHolder1_lvAttendanceDetails\">\
         <table>{subject_table_inner}</table></div></form></body></html>",
        fixtures_real_attendance::REAL_SUMMARY_HTML
    )
}

const REAL_HEADER: &str = "<tr><th>Course Code</th><th>Course Name</th>\
    <th>Subject Type</th><th>Total Classes</th><th>Total Present</th>\
    <th>Total Absent</th><th>Total OD</th><th>Total Attendance(%)</th></tr>";

fn real_row(code: &str, name: &str, course_type: &str, cells: &str) -> String {
    format!(
        "<tr><td><a id=\"ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl0_lnkccode\" \
         href=\"#\">{code}</a></td><td>{name}</td><td>{course_type}</td>{cells}</tr>"
    )
}

#[test]
fn real_shape_fixture_parses_summary_and_all_subjects() {
    let data = parse_attendance(fixtures_real_attendance::REAL_ATTENDANCE_HTML, NOW)
        .expect("real-shape attendance parses");
    assert_eq!(data.fetched_at_unix, NOW);
    // Real toggle markup is unverified: absent, never invented.
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(
        (
            data.summary.total,
            data.summary.present,
            data.summary.absent,
            data.summary.od,
            data.summary.percent
        ),
        (130, 116, 14, 0, Some(89.23))
    );
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|course| course.course_code.as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "2301286T", "2301287T", "2310212T", "2310214L", "2310218L", "2310218T", "2310261L"
        ]
    );
    // The ERP's own spelling rides verbatim, never "corrected".
    assert_eq!(data.courses[1].course_name, "ENVORONMENTAL SCIENCE");
    assert_eq!(data.courses[0].course_type, CourseType::Theory);
    assert_eq!(data.courses[3].course_type, CourseType::Lab);
    // Same code stem, Theory and Lab rows stay distinct identities.
    assert_eq!(data.courses[4].course_code, "2310218L");
    assert_eq!(data.courses[5].course_code, "2310218T");
    let last = &data.courses[6];
    assert_eq!(
        (
            last.classes_total,
            last.classes_present,
            last.classes_absent,
            last.classes_od,
            last.erp_percent
        ),
        (26, 22, 4, Some(0), Some(84.62))
    );
    assert!(data.courses.iter().all(|course| course.history.is_empty()));
    // Shape B prints no Component/Faculty Name column: both `None`,
    // and every row's OD is the printed `Total OD` value.
    assert!(
        data.courses
            .iter()
            .all(|course| course.component.is_none() && course.faculty_name.is_none())
    );
    assert!(
        data.courses
            .iter()
            .all(|course| course.classes_od.is_some())
    );
    assert!(data.summary_matches_courses());
    assert!(!(pagespec::ATTENDANCE.is_empty)(&data));
}

#[test]
fn real_columns_anchor_by_header_text_not_position() {
    // Every column moved: percent first, code last. Header-text
    // anchoring must still land each value in its own field.
    let table = "<tr><th>Total Attendance(%)</th><th>Total OD</th><th>Total Absent</th>\
         <th>Total Present</th><th>Total Classes</th><th>Subject Type</th>\
         <th>Course Name</th><th>Course Code</th></tr>\
         <tr><td>85</td><td>1</td><td>5</td><td>34</td><td>40</td><td>Theory</td>\
         <td>Sample Reordered</td>\
         <td><a id=\"x_lvAttendanceDetails_ctrl0_lnkccode\" href=\"#\">2301286T</a></td></tr>"
        .to_string();
    let data = parse_attendance(&real_page(&table), NOW).expect("reordered columns parse");
    assert_eq!(data.courses.len(), 1);
    let course = &data.courses[0];
    assert_eq!(course.course_code, "2301286T");
    assert_eq!(course.course_name, "Sample Reordered");
    assert_eq!(course.course_type, CourseType::Theory);
    assert_eq!(
        (
            course.classes_total,
            course.classes_present,
            course.classes_absent,
            course.classes_od,
            course.erp_percent
        ),
        (40, 34, 5, Some(1), Some(85.0))
    );
}

#[test]
fn real_missing_column_is_drift_naming_the_header() {
    // Total OD vanished from header and rows alike: recognised as
    // this table, reported as drift naming the missing column —
    // never silently parsed with OD defaulted to zero.
    let table = format!(
        "<tr><th>Course Code</th><th>Course Name</th><th>Subject Type</th>\
         <th>Total Classes</th><th>Total Present</th><th>Total Absent</th>\
         <th>Total Attendance(%)</th></tr>{}",
        real_row(
            "2301286T",
            "Sample Missing Od",
            "Theory",
            "<td>40</td><td>34</td><td>5</td><td>85</td>"
        )
    );
    match parse_attendance(&real_page(&table), NOW) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, attendance::PAGE);
            assert!(
                detail.contains("Total OD"),
                "drift must name the missing column: {detail}"
            );
        }
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }
}

#[test]
fn real_empty_subject_table_parses_empty_summary_intact() {
    // Header + summary survive, no subject rows (plus the ListView
    // empty-template row shape): the parse is empty and the
    // ExpectedNonEmpty guard, not the parser, refuses to store it
    // over good cache — same contract as the mock rowless page.
    for inner in [
        REAL_HEADER.to_string(),
        format!("{REAL_HEADER}<tr><td colspan=\"8\">No records found</td></tr>"),
    ] {
        let data = parse_attendance(&real_page(&inner), NOW).expect("empty table parses");
        assert!(data.courses.is_empty());
        assert_eq!(data.summary.total, 130);
        assert_eq!(data.summary.percent, Some(89.23));
        assert!((pagespec::ATTENDANCE.is_empty)(&data));
    }
}

#[test]
fn real_login_bounce_is_session_expired_not_drift() {
    // Session expired mid-fetch: the ERP answers with the login form
    // instead of the attendance tab. That is SessionExpired (sign in
    // again), never layout drift and never silent empty.
    let login = "<html><body><form method=\"post\" action=\"./Login.aspx\" id=\"form1\">\
        <input name=\"txtUserName\" type=\"text\" id=\"txtUserName\">\
        <input name=\"txtPassword\" type=\"password\" id=\"txtPassword\">\
        <input type=\"submit\" name=\"btnLogin\" value=\"Login\" id=\"btnLogin\">\
        </form></body></html>";
    assert_eq!(parse_attendance(login, NOW), Err(ErpError::SessionExpired));
    // A password field mentioned in a script is not a login bounce.
    let scripted = "<html><body><script>\"<input type=password>\"</script>\
        <p>maintenance</p></body></html>";
    assert_layout(parse_attendance(scripted, NOW));
}

#[test]
fn real_percent_shapes_and_blank_cells() {
    // A trailing % is print dressing; blank/dash is "not shown",
    // never zero; above 100 is drift, same as the mock path.
    let row = |percent: &str| {
        real_row(
            "2301286T",
            "Sample Percent",
            "Theory",
            &format!("<td>40</td><td>34</td><td>5</td><td>1</td><td>{percent}</td>"),
        )
    };
    let data = parse_attendance(&real_page(&format!("{REAL_HEADER}{}", row("85%"))), NOW)
        .expect("percent sign parses");
    assert_eq!(data.courses[0].erp_percent, Some(85.0));
    for blank in ["", " ", "-", "--", "&nbsp;"] {
        let data = parse_attendance(&real_page(&format!("{REAL_HEADER}{}", row(blank))), NOW)
            .unwrap_or_else(|err| panic!("blank percent {blank:?} must parse: {err:?}"));
        assert_eq!(data.courses[0].erp_percent, None);
    }
    for bad in ["100.01", "999", "-1", "eighty", "8 5"] {
        assert_layout(parse_attendance(
            &real_page(&format!("{REAL_HEADER}{}", row(bad))),
            NOW,
        ));
    }
    // A blank required count/name cell is drift, not a half-course.
    assert_layout(parse_attendance(
        &real_page(&format!(
            "{REAL_HEADER}{}",
            real_row(
                "2301286T",
                "Sample Blank Count",
                "Theory",
                "<td></td><td>34</td><td>5</td><td>1</td><td>85</td>"
            )
        )),
        NOW,
    ));
}

#[test]
fn real_summary_block_is_required_and_unambiguous() {
    let table = format!(
        "{REAL_HEADER}{}",
        real_row(
            "2301286T",
            "Sample Summary",
            "Theory",
            "<td>40</td><td>34</td><td>5</td><td>1</td><td>85</td>"
        )
    );
    // Subject table without the summary block: counts must not
    // default to silent zeros.
    let no_summary = format!(
        "<html><body><div id=\"ctl00_lvAttendanceDetails\"><table>{table}</table></div></body></html>"
    );
    assert_layout(parse_attendance(&no_summary, NOW));
    // A second, conflicting summary total is ambiguous — drift,
    // never first-wins.
    let conflicting = real_page(&table).replace(
        "</table>",
        "</table><table><tr><td>Total Classes</td><td>131</td></tr></table>",
    );
    assert_layout(parse_attendance(&conflicting, NOW));
}

#[test]
fn real_lookalike_markup_in_script_and_comment_invents_no_courses() {
    let fake = format!(
        "{REAL_HEADER}{}",
        real_row(
            "9999999T",
            "Fake Script Course",
            "Theory",
            "<td>1</td><td>1</td><td>0</td><td>0</td><td>100</td>"
        )
    );
    let body = format!(
        "<html><body><script>\"<table>{fake}</table>\"</script>\
         <!-- <table>{fake}</table> -->{}</body></html>",
        real_page(&format!(
            "{REAL_HEADER}{}",
            real_row(
                "2301286T",
                "Sample Real Course",
                "Theory",
                "<td>40</td><td>34</td><td>5</td><td>1</td><td>85</td>"
            )
        ))
    );
    let data = parse_attendance(&body, NOW).expect("real table parses past lookalikes");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "2301286T");
}

// ---------------------------------------------------------------------------
// Shape A (Attendance Details tab, 22 Dec 2026): nine columns, no
// per-subject OD, Faculty Name + Component columns, `%` summary label.
// ---------------------------------------------------------------------------

const REAL_HEADER_A: &str = "<tr><th>Course Code</th><th>Course Name</th>\
    <th>Component</th><th>Course Type</th><th>Faculty Name</th>\
    <th>Total Classes</th><th>Present</th><th>Absent</th><th>%</th></tr>";

fn real_page_a(subject_table_inner: &str) -> String {
    format!(
        "<html><body><form id=\"form1\">{}\
         <table>{subject_table_inner}</table></form></body></html>",
        fixtures_real_attendance::REAL_SUMMARY_SHAPE_A_HTML
    )
}

fn real_row_a(code: &str, name: &str, faculty: &str, cells: &str) -> String {
    format!(
        "<tr><td><a href=\"#\">{code}</a></td><td>{name}</td>\
         <td>Sample Component</td><td>Sample Type</td><td>{faculty}</td>{cells}</tr>"
    )
}

#[test]
fn real_shape_a_fixture_parses_summary_faculty_and_no_subject_od() {
    let data = parse_attendance(fixtures_real_attendance::REAL_ATTENDANCE_SHAPE_A_HTML, NOW)
        .expect("Shape A attendance parses");
    assert_eq!(data.fetched_at_unix, NOW);
    // The semester combobox's selected option is the printed
    // semester (23 Dec 2026 check: dropdown selected III); no
    // session combobox is printed, so session stays absent.
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.session, None);
    // Summary verbatim as the ERP printed it (Semester III figures).
    assert_eq!(
        (
            data.summary.total,
            data.summary.present,
            data.summary.absent,
            data.summary.od,
            data.summary.percent
        ),
        (130, 116, 14, 0, Some(89.23))
    );
    assert_eq!(data.courses.len(), 7);
    // No per-subject OD column in Shape A: `None` on every row,
    // never zero and never the summary OD distributed.
    assert!(
        data.courses
            .iter()
            .all(|course| course.classes_od.is_none())
    );
    // Faculty Name and Component stored verbatim; Course Type label
    // kept verbatim too (its vocabulary is unverified).
    assert_eq!(
        data.courses[0].faculty_name.as_deref(),
        Some("Sample Faculty One")
    );
    assert_eq!(
        data.courses[0].component.as_deref(),
        Some("Sample Component One")
    );
    assert_eq!(
        data.courses[0].course_type,
        CourseType::Other("Sample Type One".to_string())
    );
    assert_eq!(data.courses[1].course_name, "ENVORONMENTAL SCIENCE");
    let first = &data.courses[0];
    assert_eq!(
        (
            first.classes_total,
            first.classes_present,
            first.classes_absent,
            first.erp_percent
        ),
        (20, 18, 2, Some(90.0))
    );
    // ERP percent is the printed figure; the computed figure is a
    // separate, labelled derivation.
    assert_eq!(first.computed_percent(), Some(90.0));
    assert!(data.courses.iter().all(|course| course.counts_add_up()));
    assert!(data.summary_matches_courses());
    assert!(data.courses.iter().all(|course| course.history.is_empty()));
    assert!(!(pagespec::ATTENDANCE.is_empty)(&data));
}

#[test]
fn real_shape_a_summary_od_is_never_distributed_to_subjects() {
    // Summary OD 3 with no per-subject OD column: rows stay `None`;
    // the summary keeps its own printed OD verbatim.
    let body = fixtures_real_attendance::REAL_ATTENDANCE_SHAPE_A_HTML.replace(
        "<tr><td>OD</td><td>0</td></tr>",
        "<tr><td>OD</td><td>3</td></tr>",
    );
    let data = parse_attendance(&body, NOW).expect("Shape A with summary OD parses");
    assert_eq!(data.summary.od, 3);
    assert!(
        data.courses
            .iter()
            .all(|course| course.classes_od.is_none())
    );
}

#[test]
fn real_shape_a_missing_faculty_or_percent_column_is_drift() {
    for (header, row, missing) in [
        (
            "<tr><th>Course Code</th><th>Course Name</th><th>Component</th>\
             <th>Course Type</th><th>Total Classes</th><th>Present</th>\
             <th>Absent</th><th>%</th></tr>",
            "<tr><td><a href=\"#\">2301286T</a></td><td>Sample</td>\
             <td>Sample Component</td><td>Sample Type</td>\
             <td>20</td><td>18</td><td>2</td><td>90</td></tr>",
            "Faculty Name",
        ),
        (
            "<tr><th>Course Code</th><th>Course Name</th><th>Component</th>\
             <th>Course Type</th><th>Faculty Name</th><th>Total Classes</th>\
             <th>Present</th><th>Absent</th></tr>",
            "<tr><td><a href=\"#\">2301286T</a></td><td>Sample</td>\
             <td>Sample Component</td><td>Sample Type</td>\
             <td>Sample Faculty</td><td>20</td><td>18</td><td>2</td></tr>",
            "%",
        ),
    ] {
        match parse_attendance(&real_page_a(&format!("{header}{row}")), NOW) {
            Err(ErpError::UnrecognisedLayout { page, detail }) => {
                assert_eq!(page, attendance::PAGE);
                assert!(
                    detail.contains(missing),
                    "drift must name the missing column {missing}: {detail}"
                );
            }
            other => panic!("expected UnrecognisedLayout, got {other:?}"),
        }
    }
}

#[test]
fn real_hybrid_and_bare_od_headers_are_drift() {
    // Shape A table wearing Shape B's Total OD column: a hybrid
    // neither check saw — drift, never guessed into either shape.
    let hybrid = REAL_HEADER_A
        .to_string()
        .replace("<th>%</th>", "<th>Total OD</th><th>%</th>");
    let hybrid = format!(
        "{hybrid}{}",
        real_row_a(
            "2301286T",
            "Sample Hybrid",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>0</td><td>90</td>"
        )
    );
    assert_layout(parse_attendance(&real_page_a(&hybrid), NOW));

    // A bare OD subject column is printed by neither shape.
    let bare_od = format!(
        "{}{}",
        REAL_HEADER_A.replace("<th>%</th>", "<th>OD</th><th>%</th>"),
        real_row_a(
            "2301286T",
            "Sample Bare Od",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>0</td><td>90</td>"
        )
    );
    assert_layout(parse_attendance(&real_page_a(&bare_od), NOW));

    // Shape B table wearing Shape A's Faculty Name column.
    let hybrid_b = format!(
        "{}{}",
        REAL_HEADER.replace(
            "<th>Total Attendance(%)</th>",
            "<th>Faculty Name</th><th>Total Attendance(%)</th>"
        ),
        real_row(
            "2301286T",
            "Sample Hybrid B",
            "Theory",
            "<td>40</td><td>34</td><td>5</td><td>1</td><td>Sample Faculty</td><td>85</td>"
        )
    );
    assert_layout(parse_attendance(&real_page(&hybrid_b), NOW));
}

#[test]
fn real_shape_a_blank_faculty_and_component_are_none() {
    let table = format!(
        "{REAL_HEADER_A}<tr><td><a href=\"#\">2301286T</a></td><td>Sample Blank</td>\
         <td></td><td>Sample Type</td><td> </td>\
         <td>20</td><td>18</td><td>2</td><td>90</td></tr>"
    );
    let data = parse_attendance(&real_page_a(&table), NOW).expect("blank faculty parses");
    assert_eq!(data.courses[0].component, None);
    assert_eq!(data.courses[0].faculty_name, None);
    assert_eq!(data.courses[0].classes_od, None);
}

#[test]
fn real_shape_a_summary_geometries_and_exact_labels() {
    let table = format!(
        "{REAL_HEADER_A}{}",
        real_row_a(
            "2301286T",
            "Sample Summary Geometry",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>90</td>"
        )
    );
    // Horizontal label/value pairs in one row.
    let horizontal = format!(
        "<html><body><table><tr><td>Total Classes</td><td>130</td>\
         <td>Present</td><td>116</td><td>Absent</td><td>14</td>\
         <td>OD</td><td>0</td><td>%</td><td>89.23</td></tr></table>\
         <table>{table}</table></body></html>"
    );
    let data = parse_attendance(&horizontal, NOW).expect("horizontal summary parses");
    assert_eq!(
        (
            data.summary.total,
            data.summary.present,
            data.summary.percent
        ),
        (130, 116, Some(89.23))
    );
    // Labels row followed by a values row.
    let stacked = format!(
        "<html><body><table>\
         <tr><td>Total Classes</td><td>Present</td><td>Absent</td><td>OD</td><td>%</td></tr>\
         <tr><td>130</td><td>116</td><td>14</td><td>0</td><td>89.23</td></tr></table>\
         <table>{table}</table></body></html>"
    );
    let data = parse_attendance(&stacked, NOW).expect("stacked summary parses");
    assert_eq!(
        (data.summary.total, data.summary.absent, data.summary.od),
        (130, 14, 0)
    );
    // Guessed summary synonyms are not accepted: the subject table's
    // `Total Present` / `Total Absent` / `Total OD` spellings are not
    // summary labels, so this summary is missing Present/Absent/OD.
    let synonyms = format!(
        "<html><body><table>\
         <tr><td>Total Classes</td><td>130</td></tr>\
         <tr><td>Total Present</td><td>116</td></tr>\
         <tr><td>Total Absent</td><td>14</td></tr>\
         <tr><td>Total OD</td><td>0</td></tr>\
         <tr><td>Total Attendance %</td><td>89.23</td></tr></table>\
         <table>{table}</table></body></html>"
    );
    assert_layout(parse_attendance(&synonyms, NOW));
}

#[test]
fn real_semester_combobox_selected_iii_with_past_options() {
    // 23 Dec 2026 browser check, real shape, no mock marker:
    // Attendance Type [Semester checked | Session], semester
    // dropdown selected III with I/II also offered. The selected
    // option is the semester; session is not printed here.
    let table = format!(
        "{REAL_HEADER_A}{}",
        real_row_a(
            "2301286T",
            "Sample Combobox",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>90</td>"
        )
    );
    let page = |controls: &str| {
        format!(
            "<html><body><form id=\"form1\">{controls}{}\
             <table>{table}</table></form></body></html>",
            fixtures_real_attendance::REAL_SUMMARY_SHAPE_A_HTML
        )
    };
    let radios = "<span>Attendance Type</span>\
        <input type=\"radio\" name=\"attendanceType\" value=\"Semester\" checked>Semester\
        <input type=\"radio\" name=\"attendanceType\" value=\"Session\">Session\
        <span>Semester</span>";
    let data = parse_attendance(
        &page(&format!(
            "{radios}<select name=\"semester\">\
             <option value=\"I\">I</option><option value=\"II\">II</option>\
             <option value=\"III\" selected>III</option></select>"
        )),
        NOW,
    )
    .expect("semester combobox page parses");
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.session, None);
    assert_eq!(data.courses.len(), 1);

    // An ASP.NET-generated id naming the semester reads the same,
    // and a generic id is read from the consecutive roman shape.
    for select in [
        "<select id=\"ctl00_ContentPlaceHolder1_ddlSemester\">\
         <option>I</option><option>II</option>\
         <option selected>III</option></select>",
        "<select id=\"ctl00_ContentPlaceHolder1_ddlTerm\">\
         <option>I</option><option>II</option>\
         <option selected>III</option></select>",
    ] {
        let data = parse_attendance(&page(&format!("{radios}{select}")), NOW)
            .expect("combobox variant parses");
        assert_eq!(data.semester.as_deref(), Some("III"), "{select}");
    }

    // No explicit selected option: the first option (I, a past
    // semester) is a browser default, not a print — absent.
    let data = parse_attendance(
        &page(&format!(
            "{radios}<select name=\"semester\">\
             <option value=\"I\">I</option><option value=\"II\">II</option>\
             <option value=\"III\">III</option></select>"
        )),
        NOW,
    )
    .expect("unselected combobox parses");
    assert_eq!(data.semester, None);

    // Conflicting semester comboboxes, a hidden combobox, and a
    // non-roman generic combobox all leave the label absent —
    // never first-wins, never invented.
    for controls in [
        format!(
            "{radios}<select name=\"semester\"><option selected>III</option></select>\
             <select name=\"semester\"><option selected>II</option></select>"
        ),
        format!(
            "{radios}<div style=\"display:none\">\
             <select name=\"semester\"><option selected>III</option></select></div>"
        ),
        format!(
            "{radios}<select id=\"ddlSection\">\
             <option selected>A</option><option>B</option></select>"
        ),
        format!(
            "{radios}<select name=\"semester\">\
             <option selected>-- Select Semester --</option>\
             <option>III</option></select>"
        ),
    ] {
        let data = parse_attendance(&page(&controls), NOW).expect("variant parses");
        assert_eq!(data.semester, None, "{controls}");
    }

    // A session combobox prints the session label the same way.
    let data = parse_attendance(
        &page(
            "<select name=\"session\">\
             <option>MAY 2026</option>\
             <option selected>DECEMBER 2026</option></select>",
        ),
        NOW,
    )
    .expect("session combobox parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(data.semester, None);
}

#[test]
fn real_combobox_placeholder_sem_spelling_and_selected_variants() {
    // FIX C: leading placeholder options and `Sem I/II/III`
    // spellings still read as the roman semester combobox;
    // `selected` in any spelling counts; placeholder/blank/
    // no-selected/conflicting outcomes leave `None` with a
    // reason slug; `December 2026` canonicalises to the printed
    // `DECEMBER 2026`.
    let table = format!(
        "{REAL_HEADER_A}{}",
        real_row_a(
            "2301286T",
            "Sample Combobox Variants",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>90</td>"
        )
    );
    let page = |controls: &str| {
        format!(
            "<html><body><form id=\"form1\">{controls}{}\
             <table>{table}</table></form></body></html>",
            fixtures_real_attendance::REAL_SUMMARY_SHAPE_A_HTML
        )
    };
    for (controls, want) in [
        // Generic id, leading placeholder, roman sequence.
        (
            "<select id=\"ctl00_ContentPlaceHolder1_ddlTerm\">\
             <option value=\"\">-- Select Semester --</option>\
             <option>I</option><option>II</option>\
             <option selected>III</option></select>",
            Some("III"),
        ),
        // Generic id, `Sem …` spellings, selected="selected".
        (
            "<select id=\"ddlTerm\"><option>Sem I</option>\
             <option>Sem II</option>\
             <option selected=\"selected\">Sem III</option></select>",
            Some("III"),
        ),
        // Named combobox, uppercase SELECTED, Sem spelling.
        (
            "<select name=\"semester\"><option>Sem I</option>\
             <option SELECTED>Sem III</option></select>",
            Some("III"),
        ),
        // Empty selected value spelling; option text in a span.
        (
            "<select name=\"semester\"><option>I</option>\
             <option selected=''><span>III</span></option></select>",
            Some("III"),
        ),
        // Blank text falls back to the value attribute.
        (
            "<select name=\"semester\"><option value=\"I\">I</option>\
             <option value=\"III\" selected></option></select>",
            Some("III"),
        ),
    ] {
        let html = page(controls);
        let data = parse_attendance(&html, NOW).expect("combobox variant parses");
        assert_eq!(data.semester.as_deref(), want, "{controls}");
        assert_eq!(
            attendance::attendance_semester_none_reason(&html),
            None,
            "{controls}"
        );
    }

    for (controls, reason) in [
        (
            "<select name=\"semester\">\
             <option selected>Choose Semester</option>\
             <option>III</option></select>",
            "semester_combobox_placeholder_selected",
        ),
        (
            "<select name=\"semester\">\
             <option selected>Please Select</option>\
             <option>III</option></select>",
            "semester_combobox_placeholder_selected",
        ),
        (
            "<select name=\"semester\">\
             <option value=\"\" selected></option>\
             <option>III</option></select>",
            "semester_combobox_blank_selected",
        ),
        (
            "<select name=\"semester\"><option>I</option>\
             <option>II</option><option>III</option></select>",
            "semester_combobox_no_selected_option",
        ),
        ("", "no_semester_combobox"),
        (
            "<select name=\"semester\"><option selected>III</option></select>\
             <select name=\"semester\"><option selected>II</option></select>",
            "conflicting_semester_comboboxes",
        ),
        // Two selected options in one combobox conflict too.
        (
            "<select name=\"semester\"><option selected>II</option>\
             <option selected>III</option></select>",
            "conflicting_semester_comboboxes",
        ),
    ] {
        let html = page(controls);
        let data = parse_attendance(&html, NOW).expect("absent variant parses");
        assert_eq!(data.semester, None, "{controls}");
        assert_eq!(
            attendance::attendance_semester_none_reason(&html),
            Some(reason),
            "{controls}"
        );
    }

    // Session combobox December case canonicalises.
    let data = parse_attendance(
        &page(
            "<select name=\"session\"><option>May 2026</option>\
             <option selected>December 2026</option></select>",
        ),
        NOW,
    )
    .expect("session combobox parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
}

#[test]
fn real_fixed_semester_text_anchored_fallback_and_poisoning_guard() {
    // FIX C: when the combobox prints no semester, anchored
    // fixed text supplies it (heading parenthetical, label
    // segment — whole-segment, visible,
    // non-cell, before the subject table). A selected combobox
    // value governs over the fixed text (history view), and
    // conflicting comboboxes are never resurrected by it.
    let table = format!(
        "{REAL_HEADER_A}{}",
        real_row_a(
            "2301286T",
            "Sample Fixed Text",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>90</td>"
        )
    );
    let page = |before: &str, after: &str| {
        format!(
            "<html><body><form id=\"form1\">{before}{}\
             <table>{table}</table>{after}</form></body></html>",
            fixtures_real_attendance::REAL_SUMMARY_SHAPE_A_HTML
        )
    };
    let placeholder = "<select name=\"semester\">\
        <option selected>-- Select Semester --</option>\
        <option>I</option><option>II</option><option>III</option></select>";
    for before in [
        format!("<h2>Attendance Details (Semester III)</h2>{placeholder}"),
        format!("<h2>Student Attendance Details (Sem III)</h2>{placeholder}"),
        format!("<div>Semester : Sem III</div>{placeholder}"),
        format!("<div>Current Semester : III</div>{placeholder}"),
        // No combobox at all: fixed text alone names the term.
        "<h2>Attendance Details (Semester III)</h2>".to_string(),
        // Heading split across inline spans still reads whole.
        format!(
            "<div>Attendance <span>Details</span> \
             <span>(Semester III)</span></div>{placeholder}"
        ),
    ] {
        let html = page(&before, "");
        let data = parse_attendance(&html, NOW).expect("fixed-text page parses");
        assert_eq!(data.semester.as_deref(), Some("III"), "{before}");
        assert_eq!(attendance::attendance_semester_none_reason(&html), None);
    }

    // Selected past semester governs over current fixed text.
    let html = page(
        "<h2>Attendance Details (Semester III)</h2>\
         <select name=\"semester\"><option selected>I</option>\
         <option>II</option><option>III</option></select>",
        "",
    );
    let data = parse_attendance(&html, NOW).expect("history page parses");
    assert_eq!(data.semester.as_deref(), Some("I"));

    // Conflicting comboboxes stay unknown despite fixed text.
    let html = page(
        "<h2>Attendance Details (Semester III)</h2>\
         <select name=\"semester\"><option selected>III</option></select>\
         <select name=\"semester\"><option selected>II</option></select>",
        "",
    );
    let data = parse_attendance(&html, NOW).expect("conflict page parses");
    assert_eq!(data.semester, None);
    assert_eq!(
        attendance::attendance_semester_none_reason(&html),
        Some("conflicting_semester_comboboxes")
    );

    // Poisoning attempts supply nothing.
    for (before, after) in [
        // Notice sentence mentioning the heading shape.
        (
            format!(
                "<div>Notice: Attendance Details (Semester II) \
                 are published</div>{placeholder}"
            ),
            String::new(),
        ),
        // Hidden heading.
        (
            format!(
                "<div style=\"display:none\">\
                 <h2>Attendance Details (Semester II)</h2></div>{placeholder}"
            ),
            String::new(),
        ),
        // Footer heading after the subject table.
        (
            placeholder.to_string(),
            "<h2>Attendance Details (Semester II)</h2>".to_string(),
        ),
        // A standalone `Sem III` segment is not an anchor: any
        // widget could print one.
        (format!("<div>Sem III</div>{placeholder}"), String::new()),
    ] {
        let html = page(&before, &after);
        let data = parse_attendance(&html, NOW).expect("poison page parses");
        assert_eq!(data.semester, None, "{before} {after}");
        assert_eq!(
            attendance::attendance_semester_none_reason(&html),
            Some("semester_combobox_placeholder_selected"),
            "{before} {after}"
        );
    }

    // A course-name cell reading `Sem III` is cell text, not
    // fixed page text.
    let cell_table = format!(
        "{REAL_HEADER_A}{}",
        real_row_a(
            "2301286T",
            "Sem III",
            "Sample Faculty",
            "<td>20</td><td>18</td><td>2</td><td>90</td>"
        )
    );
    let html = format!(
        "<html><body><form id=\"form1\">{placeholder}{}\
         <table>{cell_table}</table></form></body></html>",
        fixtures_real_attendance::REAL_SUMMARY_SHAPE_A_HTML
    );
    let data = parse_attendance(&html, NOW).expect("cell page parses");
    assert_eq!(data.semester, None);

    // Two fixed-text prints disagreeing stay unknown with their
    // own reason slug.
    let html = page(
        &format!(
            "<h2>Attendance Details (Semester II)</h2>\
             <div>Semester : Sem III</div>{placeholder}"
        ),
        "",
    );
    let data = parse_attendance(&html, NOW).expect("fixed conflict page parses");
    assert_eq!(data.semester, None);
    assert_eq!(
        attendance::attendance_semester_none_reason(&html),
        Some("conflicting_fixed_semester_text")
    );
}
