//! Course Registered tab parser contracts (`parsers::course_registered`).
//!
//! Real columns verified 22 Dec 2026
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): exactly Course Code |
//! Course Name | Course Credit | Semester | Section | Course
//! Status | Course Type | Exam Type | Registration Type, first
//! cell a link, plus a Registration Slip button. No
//! Audit/Honor/Backlog columns exist on the real page. The
//! real-table tests below use that exact shape with invented
//! codes/values (no real student data, no payment surface; the
//! slip is an availability flag only). The mock-fixture tests pin
//! the fallback format, which still carries the old flag fields.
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

// ---------------------------------------------------------------------------
// Real table (exact nine-header anchor, 22 Dec 2026). Invented
// codes/values in the verified shape.
// ---------------------------------------------------------------------------

const REAL_HEADER: &str = "<tr><th>Course Code</th><th>Course Name</th>\
    <th>Course Credit</th><th>Semester</th><th>Section</th>\
    <th>Course Status</th><th>Course Type</th><th>Exam Type</th>\
    <th>Registration Type</th></tr>";

fn real_page(rows: &str) -> String {
    format!(
        "<html><body><h2>Course Registered</h2>\
         <table class=\"grid\"><thead>{REAL_HEADER}</thead><tbody>{rows}</tbody></table>\
         <button>Registration Slip</button></body></html>"
    )
}

/// One real-shape row: code cell is a link, Semester III /
/// Registered / Regular as verified; code, name, credit, section
/// and course type are invented test values.
fn real_row(code: &str, name: &str, credit: &str, section: &str, ty: &str) -> String {
    format!(
        "<tr><td><a href=\"#\">{code}</a></td><td>{name}</td><td>{credit}</td>\
         <td>III</td><td>{section}</td><td>Registered</td><td>{ty}</td>\
         <td>Regular</td><td>Regular</td></tr>"
    )
}

#[test]
fn real_exact_headers_13_rows_credits_1_to_3_sum_22() {
    // The verified shape: 13 rows, all Sem III / Registered /
    // Regular, credits 1-3 totalling 22. Codes/names/sections/types
    // are invented; the total is checked here only — the parser
    // stores no total/footer value.
    let credits = [3, 3, 3, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1];
    let rows: String = credits
        .iter()
        .enumerate()
        .map(|(i, credit)| {
            real_row(
                &format!("99000{:02}{}", i + 1, if i % 3 == 2 { "L" } else { "T" }),
                &format!("Invented Course {}", i + 1),
                &credit.to_string(),
                "A",
                if i % 3 == 2 { "Lab" } else { "Theory" },
            )
        })
        .collect();
    let data = parse_course_registered(&real_page(&rows), NOW).expect("real table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.courses.len(), 13, "exact printed row count");
    assert!(data.registration_slip_available, "slip button printed");
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.session, None, "no session printed, none invented");
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(codes.first().copied(), Some("9900001T"));
    assert_eq!(codes.last().copied(), Some("9900013T"));
    for (course, credit) in data.courses.iter().zip(credits) {
        assert_eq!(course.credits, Some(credit as f32));
        assert_eq!(course.semester.as_deref(), Some("III"));
        assert_eq!(course.session, None, "no session column on real grid");
        // No Audit/Honor/Backlog column exists to set these.
        assert!(!course.is_audit && !course.is_honor && !course.is_backlog);
        // Section/Status/Exam/Registration Type preserved verbatim.
        assert_eq!(course.section.as_deref(), Some("A"));
        assert_eq!(course.course_status.as_deref(), Some("Registered"));
        assert_eq!(course.exam_type.as_deref(), Some("Regular"));
        assert_eq!(course.registration_type.as_deref(), Some("Regular"));
    }
    assert_eq!(data.courses[0].course_type, Some(CourseType::Theory));
    assert_eq!(data.courses[2].course_type, Some(CourseType::Lab));
    let total: f32 = data.courses.iter().filter_map(|c| c.credits).sum();
    assert_eq!(total, 22.0, "credits sum to the verified 22");
    assert!(!pagespec::COURSE_REGISTERED.is_empty(&data));
}

#[test]
fn real_anchor_is_exact_nine_headers_only() {
    let row = real_row("9900001T", "Invented Course", "3", "A", "Theory");
    // The old guessed Audit/Honor/Backlog shape does not anchor.
    assert_layout(parse_course_registered(
        &format!(
            "<table><tr><th>Subject Code</th><th>Subject Name</th><th>Credits</th>\
             <th>Audit</th><th>Honor</th><th>Backlog</th><th>Type</th>\
             <th>Session</th><th>Semester</th></tr>{row}</table>"
        ),
        NOW,
    ));
    // A neighbouring grid (Exam Registration shape) does not anchor.
    assert_layout(parse_course_registered(
        "<table><tr><th>All</th><th>Course Code</th><th>Course Name</th>\
         <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>\
         <tr><td></td><td>9900001T</td><td>Invented Course</td><td>3</td>\
         <td>Theory</td><td>Regular</td></tr></table>",
        NOW,
    ));
    // Missing, extra or reordered columns do not anchor either.
    for header in [
        // 8 columns: Registration Type missing.
        "<tr><th>Course Code</th><th>Course Name</th><th>Course Credit</th>\
         <th>Semester</th><th>Section</th><th>Course Status</th>\
         <th>Course Type</th><th>Exam Type</th></tr>",
        // 10 columns: Sr. No. added.
        "<tr><th>Sr. No.</th><th>Course Code</th><th>Course Name</th>\
         <th>Course Credit</th><th>Semester</th><th>Section</th>\
         <th>Course Status</th><th>Course Type</th><th>Exam Type</th>\
         <th>Registration Type</th></tr>",
        // Semester/Section swapped.
        "<tr><th>Course Code</th><th>Course Name</th><th>Course Credit</th>\
         <th>Section</th><th>Semester</th><th>Course Status</th>\
         <th>Course Type</th><th>Exam Type</th><th>Registration Type</th></tr>",
    ] {
        assert_layout(parse_course_registered(
            &format!("<table>{header}{row}</table>"),
            NOW,
        ));
    }
    // The exact table still anchors after unrelated page chrome /
    // another table, and its rows are the only ones read.
    let html = format!(
        "<html><body><table><tr><th>Slot</th><th>CCode</th></tr>\
         <tr><td>1</td><td>9900099T</td></tr></table>\
         <table>{REAL_HEADER}{row}</table></body></html>"
    );
    let data = parse_course_registered(&html, NOW).expect("exact table anchors");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "9900001T");
    assert!(
        !data.registration_slip_available,
        "no slip affordance printed"
    );
}

#[test]
fn real_empty_table_is_ok_empty_unanchored_body_is_failure() {
    // Exact header, no data rows (plus the ERP's empty-grid row):
    // legitimately empty, the cache guard decides storage.
    let data = parse_course_registered(
        &real_page("<tr><td colspan=\"9\">No records found</td></tr>"),
        NOW,
    )
    .expect("anchored empty table parses");
    assert!(data.courses.is_empty());
    assert!(pagespec::COURSE_REGISTERED.is_empty(&data));

    // No anchor at all is failure, never empty data.
    assert_layout(parse_course_registered(
        "<html><body>Please sign in</body></html>",
        NOW,
    ));
}

#[test]
fn real_drifted_cells_fail_loudly() {
    // Credits are required and strict in real cells.
    for credit in ["four", "-1", "1e1", "", "-"] {
        let rows = real_row("9900001T", "Invented Course", credit, "A", "Theory");
        assert_layout(parse_course_registered(&real_page(&rows), NOW));
    }
    // Code, name and semester are required; a short row is drift.
    for rows in [
        real_row("", "Invented Course", "3", "A", "Theory"),
        real_row("9900001T", "", "3", "A", "Theory"),
        "<tr><td><a href=\"#\">9900001T</a></td><td>Invented Course</td>\
         <td>3</td><td></td><td>A</td><td>Registered</td><td>Theory</td>\
         <td>Regular</td><td>Regular</td></tr>"
            .to_string(),
        "<tr><td><a href=\"#\">9900001T</a></td><td>Invented Course</td>\
         <td>3</td><td>III</td><td>A</td><td>Registered</td><td>Theory</td>\
         <td>Regular</td></tr>"
            .to_string(),
    ] {
        assert_layout(parse_course_registered(&real_page(&rows), NOW));
    }
    // An unknown course type is kept verbatim, never coerced.
    let rows = real_row("9900001T", "Invented Course", "2", "A", "Tutorial");
    let data = parse_course_registered(&real_page(&rows), NOW).expect("unknown type parses");
    assert_eq!(
        data.courses[0].course_type,
        Some(CourseType::Other("Tutorial".to_string()))
    );
    // Printed rows are kept as printed, exact duplicates included:
    // the parser must not dedup identical rows into one.
    let rows = format!("{rows}{rows}");
    let data = parse_course_registered(&real_page(&rows), NOW).expect("duplicate rows parse");
    assert_eq!(data.courses.len(), 2);
}

#[test]
fn real_page_session_label_and_slip_flag_only() {
    // The page prints its session; rows carry no session column.
    let rows = real_row("9900001T", "Invented Course", "3", "A", "Theory");
    let html = format!(
        "<html><body><div>Session : DECEMBER 2026</div>\
         <table>{REAL_HEADER}{rows}</table>\
         <button>Registration Slip</button></body></html>"
    );
    let data = parse_course_registered(&html, NOW).expect("labelled session parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.courses[0].session, None);
    assert!(data.registration_slip_available);

    // A slip mention inside a script is not an affordance.
    let html = format!(
        "<html><head><script>var x = 'Registration Slip';</script></head><body>\
         <table>{REAL_HEADER}{rows}</table></body></html>"
    );
    let data = parse_course_registered(&html, NOW).expect("table parses");
    assert!(!data.registration_slip_available);
}

#[test]
fn real_heading_parenthetical_prints_the_session() {
    // 23 Dec 2026 browser check, real shape, no mock marker: the
    // heading is `Course Registered (DECEMBER 2026)` — no
    // `Session :` label, no picker — and every row is Semester
    // III. Both labels must land on the payload so discovery can
    // compose (or read this page alone).
    let rows = real_row("9900001T", "Invented Course", "3", "A", "Theory");
    for heading in [
        "<h2>Course Registered (DECEMBER 2026)</h2>",
        "<h2>Course Registered (Session DECEMBER 2026)</h2>",
        "<h2>Course Registered (Session : DECEMBER 2026)</h2>",
        "<div class=\"card-header\">Course <span>Registered</span> \
         <span>(DECEMBER 2026)</span></div>",
    ] {
        // The tab list's bare link rides along, as on the real
        // page; it carries no parenthetical and supplies nothing.
        let html = format!(
            "<html><body><a href=\"#tab\">Course Registered</a>{heading}\
             <table>{REAL_HEADER}{rows}</table>\
             <button>Registration Slip</button></body></html>"
        );
        let data = parse_course_registered(&html, NOW).expect("heading page parses");
        assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"), "{heading}");
        assert_eq!(data.semester.as_deref(), Some("III"), "{heading}");
        assert_eq!(data.courses.len(), 1);
    }

    // A qualifier parenthetical is not a session, and a heading
    // spelled in a script/attribute supplies nothing.
    for heading in [
        "<h2>Course Registered (Regular)</h2>",
        "<script>var h = 'Course Registered (DECEMBER 2026)';</script>\
         <h2>Course Registered</h2>",
        "<h2 title=\"Course Registered (DECEMBER 2026)\">Course Registered</h2>",
    ] {
        let html = format!("<html><body>{heading}<table>{REAL_HEADER}{rows}</table></body></html>");
        let data = parse_course_registered(&html, NOW).expect("variant parses");
        assert_eq!(data.session, None, "{heading}");
        assert_eq!(data.semester.as_deref(), Some("III"), "{heading}");
    }

    // Printed sources disagreeing is unknown, never first-wins:
    // heading vs `Session :` label, and two headings.
    for chrome in [
        "<div>Session : MAY 2026</div>\
         <h2>Course Registered (DECEMBER 2026)</h2>",
        "<h2>Course Registered (DECEMBER 2026)</h2>\
         <h2>Course Registered (MAY 2026)</h2>",
    ] {
        let html = format!("<html><body>{chrome}<table>{REAL_HEADER}{rows}</table></body></html>");
        let data = parse_course_registered(&html, NOW).expect("conflict page parses");
        assert_eq!(data.session, None, "{chrome}");
        assert_eq!(data.courses.len(), 1, "rows still parse");
    }
}

#[test]
fn real_page_semester_never_overrides_unanimous_rows() {
    // FIX C: a printed page semester that contradicts unanimous
    // rows is unknown, never an override; `Sem III` fixed text
    // and row `III` are the same semester; a printed conflict is
    // not resurrected by the rows; a placeholder selection prints
    // no label and the rows stand.
    let rows = real_row("9900001T", "Invented Course", "3", "A", "Theory");
    let page_with = |chrome: &str, rows: &str| {
        format!("<html><body>{chrome}<table>{REAL_HEADER}{rows}</table></body></html>")
    };
    for (chrome, want) in [
        // Dropdown selecting a past semester over III rows.
        (
            "<select name=\"semester\"><option>I</option>\
             <option selected>II</option><option>III</option></select>",
            None,
        ),
        // `Sem III` spelling agrees with row `III` canonically.
        (
            "<select name=\"semester\"><option>Sem I</option>\
             <option selected=\"selected\">Sem III</option></select>",
            Some("III"),
        ),
        // Fixed-text label, disagreeing and agreeing.
        ("<div>Semester : Sem II</div>", None),
        ("<div>Semester : Sem III</div>", Some("III")),
        ("<div>Semester : III</div>", Some("III")),
        // Conflicting dropdowns: rows do not resurrect a guess.
        (
            "<select name=\"semester\"><option selected>III</option></select>\
             <select name=\"semester\"><option selected>II</option></select>",
            None,
        ),
        // Placeholder selections print no label; rows stand.
        (
            "<select name=\"semester\">\
             <option selected>-- Select Semester --</option>\
             <option>III</option></select>",
            Some("III"),
        ),
        (
            "<select name=\"semester\">\
             <option selected>Choose Semester</option>\
             <option>III</option></select>",
            Some("III"),
        ),
    ] {
        let data = parse_course_registered(&page_with(chrome, &rows), NOW).expect("variant parses");
        assert_eq!(data.semester.as_deref(), want, "{chrome}");
        assert_eq!(data.courses.len(), 1, "rows still parse: {chrome}");
    }

    // Mixed rows (a backlog row beside current rows) do not veto
    // a printed page semester.
    let backlog = "<tr><td><a href=\"#\">9900002T</a></td><td>Invented Backlog</td>\
        <td>3</td><td>II</td><td>A</td><td>Registered</td><td>Theory</td>\
        <td>Regular</td><td>Regular</td></tr>";
    let data = parse_course_registered(
        &page_with("<div>Semester : Sem III</div>", &format!("{rows}{backlog}")),
        NOW,
    )
    .expect("mixed rows parse");
    assert_eq!(data.semester.as_deref(), Some("III"));

    // A row printing `Sem III` canonicalises to the row identity
    // `III` the other pages print.
    let sem_row = "<tr><td><a href=\"#\">9900001T</a></td><td>Invented Course</td>\
        <td>3</td><td>Sem III</td><td>A</td><td>Registered</td><td>Theory</td>\
        <td>Regular</td><td>Regular</td></tr>";
    let data = parse_course_registered(&page_with("", sem_row), NOW).expect("Sem III row parses");
    assert_eq!(data.courses[0].semester.as_deref(), Some("III"));
    assert_eq!(data.semester.as_deref(), Some("III"));
}

#[test]
fn real_december_case_and_heading_poisoning_guard() {
    // FIX C: `December 2026` and `DECEMBER 2026` are one session;
    // the heading scan is anchored (segment-start phrase,
    // segment-ending parenthetical, before the anchored table),
    // so notices and footers cannot poison the term identity.
    let rows = real_row("9900001T", "Invented Course", "3", "A", "Theory");
    let page_with = |before: &str, after: &str, rows: &str| {
        format!("<html><body>{before}<table>{REAL_HEADER}{rows}</table>{after}</body></html>")
    };
    // December case variants agree and canonicalise.
    for before in [
        "<div>Session : December 2026</div>\
         <h2>Course Registered (DECEMBER 2026)</h2>",
        "<h2>Course Registered (December 2026)</h2>",
        "<div>Session : december 2026</div>",
    ] {
        let data = parse_course_registered(&page_with(before, "", &rows), NOW)
            .expect("December variant parses");
        assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"), "{before}");
    }
    // A notice sentence mentioning the heading shape is not a
    // heading; the real heading stands.
    let data = parse_course_registered(
        &page_with(
            "<div>Notice: Course Registered (MAY 2026) applications are open</div>\
             <h2>Course Registered (DECEMBER 2026)</h2>",
            "",
            &rows,
        ),
        NOW,
    )
    .expect("notice page parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    // Trailing prose after the parenthetical is not a heading.
    let data = parse_course_registered(
        &page_with(
            "<div>Course Registered (MAY 2026) applications are open</div>",
            "",
            &rows,
        ),
        NOW,
    )
    .expect("prose page parses");
    assert_eq!(data.session, None);
    // A footer heading after the table supplies nothing, and
    // cannot conflict the real heading either.
    let data = parse_course_registered(
        &page_with(
            "<h2>Course Registered (DECEMBER 2026)</h2>",
            "<h2>Course Registered (MAY 2026)</h2>",
            &rows,
        ),
        NOW,
    )
    .expect("footer page parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    let data = parse_course_registered(
        &page_with("", "<h2>Course Registered (MAY 2026)</h2>", &rows),
        NOW,
    )
    .expect("footer-only page parses");
    assert_eq!(data.session, None);

    // Anchored heading semester parenthetical names the fixed
    // semester even before any course row prints.
    let empty = "<tr><td colspan=\"9\">No records found</td></tr>";
    let data = parse_course_registered(
        &page_with("<h2>Course Registered (Sem III)</h2>", "", empty),
        NOW,
    )
    .expect("empty heading-semester page parses");
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.session, None);
    let data = parse_course_registered(
        &page_with(
            "<h2>Course Registered (Session DECEMBER 2026, Sem III)</h2>",
            "",
            empty,
        ),
        NOW,
    )
    .expect("combined heading page parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(data.semester.as_deref(), Some("III"));
}
