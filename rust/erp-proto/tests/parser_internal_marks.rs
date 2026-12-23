//! Dedicated internal-marks (course table) parser tests.
//!
//! Two real shapes, both from the 22 Dec 2026 checks
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md,
//! docs/ERP-REAL-CHECK-2026-12-22.md). Shape A's headers are exact
//! captured text; Shape B's header vocabulary is an assumption
//! (its headers were unrecorded), disclosed as such below:
//! **Shape A** (Student Complete Detail → Internal Marks tab,
//! Session DECEMBER 2026) prints headers exactly
//! `[Show | SESSION NAME | COURSE NAME | Internal Mark]`, 9 rows,
//! the course code as link text under `Show`, no summary, and NO
//! maximum — max stays absent, never invented. **Shape B** (the
//! earlier check's different page/shape, headers unrecorded) lists
//! 9 subjects with obtained 20–24, theory codes included, also no
//! maximum; only a narrow code/name/obtained header vocabulary
//! anchors it and guessed synonyms are drift. The component-wise
//! columns (Assessment Type, Obtained, Max) are the row popup's
//! grain (`internal_marks_detail`), so this parser carries
//! code/name/obtained plus the session term label (Shape A's
//! printed session name, when rows agree) and leaves `components`
//! empty. Blank/placeholder obtained is `None`, distinct from a
//! posted 0. Codes are digits + `T`/`L` suffix, kept verbatim:
//! theory/lab twins (`2310218T` vs `2310218L`) are different
//! courses. The course code is identity (it keys the popup
//! request), so a missing/blank/control-carrying code is layout
//! drift; semester and session are term identity for the
//! term-scoped cache, so a present-but-malformed label is drift
//! too, while an absent one stays `None`. A body without a
//! recognised header fails loudly instead of parsing as an empty
//! course list. Payment is out of scope entirely: payment
//! affordances on a drifted/hostile page are never parsed or
//! stored.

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
            ("2301301T", Some("Mock Data Structures")),
            ("2301302T", Some("Mock Operating Systems")),
            ("2301301L", Some("Mock DS Lab")),
        ],
        "printed order, verbatim digit+T/L code/name"
    );
    // Tab-printed obtained is carried; absent stays None (never 0),
    // and no maximum exists anywhere on the tab to carry.
    let obtained: Vec<Option<f32>> = data.courses.iter().map(|c| c.obtained).collect();
    assert_eq!(obtained, [Some(22.0), Some(20.5), None]);
    for course in &data.courses {
        assert!(course.components.is_empty());
        assert_eq!(course.obtained_total(), course.obtained);
    }
    assert!(!pagespec::INTERNAL_MARKS.is_empty(&data));
    assert_eq!(internal_marks::PAGE, "internal_marks");
    assert_eq!(pagespec::INTERNAL_MARKS.name, internal_marks::PAGE);
    assert_eq!(pagespec::INTERNAL_MARKS.cache_file, "internal_marks.json");
    assert!(pagespec::INTERNAL_MARKS.args.is_empty());
}

#[test]
fn obtained_is_tab_grain_assessment_and_max_are_not_invented() {
    // The tab prints obtained (a posted 0 included) but no assessment
    // type and no maximum: stray popup rows / max attributes on the
    // same body must not become components or an invented max.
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
        data.courses[0].obtained,
        Some(0.0),
        "a posted 0 is a mark, distinct from absent"
    );
    assert_eq!(data.courses[0].obtained_total(), Some(0.0));
}

#[test]
fn real_check_code_shape_theory_lab_twins_stay_distinct() {
    // Real-check structure (22 Dec 2026): codes are digits + T/L, the
    // Internal Marks list includes theory subjects attendance does
    // not (2310211T/2310213T/2310217T/2310261T), and obtained marks
    // print with no maximum. Values here are mock, in the observed
    // 20-24 range; the code shapes are the real-check finding.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem III\">\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310211T\" data-obtained=\"21\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310213T\" data-obtained=\"24\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310217T\" data-obtained=\"20\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310261T\" data-obtained=\"23\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310218T\" data-obtained=\"22\"></tr>\
         <tr data-mock-row=\"internal-marks-course\" data-code=\"2310218L\" data-obtained=\"24\"></tr>\
         </body>"
    );
    let data = parse(&html).expect("real-shape rows parse");
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "2310211T", "2310213T", "2310217T", "2310261T", "2310218T", "2310218L"
        ],
        "full code incl. T/L suffix is the join key, never digits alone"
    );
    assert!(data.courses.iter().all(|c| {
        c.components.is_empty() && c.obtained.is_some_and(|mark| (20.0..=24.0).contains(&mark))
    }));
    // Malformed obtained is drift, not a guessed mark.
    for bad in ["-1", "AB", "1e2", "+21"] {
        let html = format!(
            "{MARKER}<tr data-mock-row=\"internal-marks-course\" \
             data-code=\"2310211T\" data-obtained=\"{bad}\"></tr>"
        );
        assert_layout(&html);
    }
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
        course.obtained = None;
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
    for banned in ["pay", "gateway", "checkout", "assessment", "max"] {
        assert!(
            !json.to_lowercase().contains(banned),
            "cached JSON must not carry {banned}: {json}"
        );
    }
    assert!(
        json.contains("\"components\":[]"),
        "empty popup grain: {json}"
    );
    assert!(
        json.contains("\"obtained\":null"),
        "unposted obtained is null, never 0: {json}"
    );
    let back: InternalMarksData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}

// ---------------------------------------------------------------------------
// Real HTML table shapes (header-anchored). Fixture values are invented;
// the headers are the 22 Dec 2026 real structure
// (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md).
// ---------------------------------------------------------------------------

/// Shape A page: Student Complete Detail → Internal Marks tab, exact
/// headers `[Show | SESSION NAME | COURSE NAME | Internal Mark]`.
fn shape_a_page(rows: &str) -> String {
    format!(
        "<html><body><table><tr><td>Student Complete Detail</td><td>Internal Marks</td></tr></table>\
         <table class=\"grid\">\
         <tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th><th>Internal Mark</th></tr>\
         {rows}</table></body></html>"
    )
}

fn shape_a_row(code: &str, session: &str, name: &str, mark: &str) -> String {
    format!(
        "<tr><td><a href=\"#\">{code}</a></td><td>{session}</td><td>{name}</td><td>{mark}</td></tr>"
    )
}

/// Shape B page: the earlier check's shape (headers unrecorded), in
/// the narrow code/name/obtained vocabulary the parser anchors on.
fn shape_b_page(rows: &str) -> String {
    format!(
        "<html><body><table><tr><td>Student Complete Detail</td><td>Internal Marks</td></tr></table>\
         <table class=\"grid\">\
         <tr><th>Sr. No.</th><th>Subject Code</th><th>Subject Name</th>\
         <th>Obtained Marks</th></tr>{rows}</table></body></html>"
    )
}

#[test]
fn shape_a_fixture_exact_headers_nine_rows_session_practical_no_max() {
    let data = parse(include_str!("../fixtures/internal_marks_shape_a.html"))
        .expect("Shape A fixture parses");
    assert_eq!(data.courses.len(), 9, "9 rows on the real tab");
    assert_eq!(
        data.session.as_deref(),
        Some("DECEMBER 2026"),
        "printed SESSION NAME, agreed by every row"
    );
    assert_eq!(data.semester, None, "not printed: never invented");
    assert_eq!(data.fetched_at_unix, NOW);
    let rows: Vec<(&str, Option<&str>, Option<f32>)> = data
        .courses
        .iter()
        .map(|c| (c.course_code.as_str(), c.course_name.as_deref(), c.obtained))
        .collect();
    assert_eq!(
        rows,
        [
            ("2310901T", Some("Mock Applied Mathematics"), Some(12.0)),
            ("2310902T", Some("Mock Data Structures"), Some(9.0)),
            ("2310903T", Some("Mock Digital Logic"), Some(18.0)),
            // `(Practical)` is part of the printed name, kept verbatim.
            (
                "2310904L",
                Some("Mock Programming Lab (Practical)"),
                Some(11.0)
            ),
            ("2310905T", Some("Mock Operating Systems"), Some(13.0)),
            ("2310906T", Some("Mock Database Systems"), Some(13.0)),
            ("2310907L", Some("Mock Networks Lab"), Some(10.0)),
            ("2310908T", Some("Mock Theory of Computation"), Some(16.0)),
            ("2310909T", Some("Mock Software Engineering"), Some(15.0)),
        ],
        "code from the Show link text, name verbatim, Internal Mark obtained"
    );
    for course in &data.courses {
        assert!(course.components.is_empty(), "popup grain not fetched");
        assert_eq!(course.obtained_total(), course.obtained);
    }
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(
        !json.contains("\"max\""),
        "max absent, never invented: {json}"
    );
}

#[test]
fn shape_a_blank_placeholder_obtained_is_none_posted_zero_is_zero() {
    let rows = [
        shape_a_row("2310901T", "DECEMBER 2026", "Mock Blank", ""),
        shape_a_row("2310902T", "DECEMBER 2026", "Mock Dash", "-"),
        shape_a_row("2310903T", "DECEMBER 2026", "Mock NA", "NA"),
        shape_a_row("2310904T", "DECEMBER 2026", "Mock Zero", "0"),
        shape_a_row("2310905L", "DECEMBER 2026", "Mock Lab (Practical)", "7.5"),
    ]
    .concat();
    let data = parse(&shape_a_page(&rows)).expect("Shape A placeholders parse");
    let obtained: Vec<Option<f32>> = data.courses.iter().map(|c| c.obtained).collect();
    assert_eq!(
        obtained,
        [None, None, None, Some(0.0), Some(7.5)],
        "blank/placeholder = not posted (None, never 0); posted 0 stays 0"
    );
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
}

#[test]
fn shape_a_session_conflict_or_blank_is_never_first_wins() {
    // Conflicting printed sessions: the page has no single session
    // identity, so it stays None instead of filing every course
    // under the first row's term. Courses still parse.
    let rows = [
        shape_a_row("2310901T", "DECEMBER 2026", "Mock One", "12"),
        shape_a_row("2310902T", "MAY 2026", "Mock Two", "9"),
    ]
    .concat();
    let data = parse(&shape_a_page(&rows)).expect("conflicting sessions parse courses");
    assert_eq!(data.courses.len(), 2);
    assert_eq!(data.session, None, "conflict is unknown, never first-wins");

    // A blank session cell carries no vote; the agreed print wins.
    let rows = [
        shape_a_row("2310901T", "", "Mock One", "12"),
        shape_a_row("2310902T", "DECEMBER 2026", "Mock Two", "9"),
    ]
    .concat();
    let data = parse(&shape_a_page(&rows)).expect("blank session cell parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));

    // An overlong agreed session is term-identity drift, like the
    // mock labels: storing it would file the page under an identity
    // no later fetch may use.
    let overlong = "x".repeat(MAX_TERM_LABEL_CHARS + 1);
    assert_layout(&shape_a_page(&shape_a_row(
        "2310901T", &overlong, "Mock One", "12",
    )));
}

#[test]
fn shape_b_fixture_nine_subjects_obtained_only_no_max() {
    let data = parse(include_str!("../fixtures/internal_marks_shape_b.html"))
        .expect("Shape B fixture parses");
    assert_eq!(data.courses.len(), 9, "9 subjects in the earlier check");
    assert_eq!(data.semester, None, "no trustworthy label: never invented");
    assert_eq!(data.session, None, "Shape B prints no session column");
    assert_eq!(data.fetched_at_unix, NOW);
    let codes: Vec<&str> = data
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(
        codes,
        [
            "2310211T", "2310213T", "2310217T", "2310261T", "2310218T", "2310218L", "2310219T",
            "2310219L", "2310220L"
        ],
        "theory codes included, verbatim digits+T/L, twins distinct"
    );
    for course in &data.courses {
        assert!(course.course_name.is_some());
        assert!(
            course
                .obtained
                .is_some_and(|mark| (20.0..=24.0).contains(&mark)),
            "obtained in the observed 20-24 range"
        );
        assert!(course.components.is_empty(), "popup grain not fetched");
        assert_eq!(course.obtained_total(), course.obtained);
    }
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(
        !json.contains("\"max\""),
        "max absent, never invented: {json}"
    );
}

#[test]
fn shape_b_header_anchor_maps_by_text_not_position() {
    // Shuffled columns and td (not th) headers, within the narrow
    // Shape B vocabulary: columns map by header text, entities
    // decode, blank/dash obtained is None and a posted 0 is 0.
    let html = "<table>\
        <tr><td>Course Name</td><td>Marks Obtained</td><td>Course Code</td></tr>\
        <tr><td>Mock Data &amp; Structures</td><td>22</td><td>2310211T</td></tr>\
        <tr><td>Mock Lab</td><td>-</td><td>2310211L</td></tr>\
        <tr><td>Mock Blank</td><td></td><td>2310213L</td></tr>\
        <tr><td>Mock Zero</td><td>0</td><td>2310213T</td></tr></table>";
    let data = parse(html).expect("shuffled Shape B header parses");
    assert_eq!(data.courses.len(), 4);
    assert_eq!(data.courses[0].course_code, "2310211T");
    assert_eq!(
        data.courses[0].course_name.as_deref(),
        Some("Mock Data & Structures")
    );
    assert_eq!(data.courses[0].obtained, Some(22.0));
    assert_eq!(data.courses[1].obtained, None, "dash = not posted, never 0");
    assert_eq!(
        data.courses[2].obtained, None,
        "blank = not posted, never 0"
    );
    assert_eq!(data.courses[3].obtained, Some(0.0), "posted 0 is 0");
    assert!(data.courses.iter().all(|c| c.components.is_empty()));

    // The other obtained wording in the vocabulary anchors too.
    let data = parse(
        "<table><tr><th>Subject Code</th><th>Internal Marks</th></tr>\
         <tr><td>2310217T</td><td>23</td></tr></table>",
    )
    .expect("Internal Marks wording parses");
    assert_eq!(data.courses[0].course_code, "2310217T");
    assert_eq!(data.courses[0].course_name, None, "no name column: None");
    assert_eq!(data.courses[0].obtained, Some(23.0));
}

#[test]
fn real_table_boundaries_fake_tables_and_footer_rows() {
    // A fake anchored table inside a comment/script is text; the real
    // table follows. Total + pager rows are not courses, and rows of
    // the next table never leak into this one.
    let html = format!(
        "<!-- <table><tr><th>Subject Code</th><th>Obtained Marks</th></tr>\
         <tr><td>FAKE1</td><td>99</td></tr></table> -->\
         <script>var t = '<tr><th>Subject Code</th><th>Obtained Marks</th></tr>';</script>\
         {}\
         <table><tr><td>2310999T</td><td>Leaked</td><td>10</td></tr></table>",
        shape_b_page(
            "<tr><td>1</td><td>2310211T</td><td>Mock Theory</td><td>21</td></tr>\
             <tr><td></td><td>Total</td><td></td><td>21</td></tr>\
             <tr><td colspan=\"4\">1</td></tr>"
        )
    );
    let data = parse(&html).expect("real table parses");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "2310211T");
    assert_eq!(data.courses[0].obtained, Some(21.0));

    // Same boundary on Shape A: a following table never leaks in.
    let html = format!(
        "{}<table><tr><td>2310999T</td><td>DECEMBER 2026</td><td>Leaked</td><td>10</td></tr></table>",
        shape_a_page(&shape_a_row("2310901T", "DECEMBER 2026", "Mock One", "12"))
    );
    let data = parse(&html).expect("Shape A table parses");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "2310901T");
}

#[test]
fn real_recognised_empty_both_shapes() {
    // Headers-only Shape A table: recognised empty, no session.
    let data = parse(&shape_a_page("")).expect("headers-only Shape A is a recognised empty");
    assert!(data.courses.is_empty());
    assert_eq!(data.session, None);
    assert!(pagespec::INTERNAL_MARKS.is_empty(&data));

    // "No records" row under either shape's headers: recognised empty.
    for page in [
        shape_a_page("<tr><td colspan=\"4\">No records found</td></tr>"),
        shape_b_page("<tr><td colspan=\"4\">No records found</td></tr>"),
    ] {
        let data = parse(&page).expect("no-records table is a recognised empty");
        assert!(data.courses.is_empty());
        assert!(pagespec::INTERNAL_MARKS.is_empty(&data));
    }
}

#[test]
fn guessed_synonyms_and_near_miss_headers_are_drift() {
    // Pruned assumptions: none of these header rows was seen on
    // either real shape, so none anchors — the page fails loudly
    // instead of filing marks under a guessed column.
    for html in [
        // Shape A near misses: plural marks, extra serial column,
        // reordered columns, renamed session column.
        "<table><tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th><th>Internal Marks</th></tr>\
         <tr><td>2310901T</td><td>DECEMBER 2026</td><td>Mock</td><td>12</td></tr></table>",
        "<table><tr><th>Sr. No.</th><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th><th>Internal Mark</th></tr>\
         <tr><td>1</td><td>2310901T</td><td>DECEMBER 2026</td><td>Mock</td><td>12</td></tr></table>",
        "<table><tr><th>SESSION NAME</th><th>Show</th><th>COURSE NAME</th><th>Internal Mark</th></tr>\
         <tr><td>DECEMBER 2026</td><td>2310901T</td><td>Mock</td><td>12</td></tr></table>",
        "<table><tr><th>Show</th><th>Session</th><th>COURSE NAME</th><th>Internal Mark</th></tr>\
         <tr><td>2310901T</td><td>DECEMBER 2026</td><td>Mock</td><td>12</td></tr></table>",
        // Shape B guessed synonyms: paper columns, plain/total
        // marks, bare code/name, subject/course without "name".
        "<table><tr><th>Paper Code</th><th>Paper Name</th><th>Obtained Marks</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>21</td></tr></table>",
        "<table><tr><th>Subject Code</th><th>Subject Name</th><th>Marks</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>21</td></tr></table>",
        "<table><tr><th>Subject Code</th><th>Subject Name</th><th>Total Marks</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>21</td></tr></table>",
        "<table><tr><th>Code</th><th>Name</th><th>Obtained</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>21</td></tr></table>",
        "<table><tr><th>Subject Code</th><th>Subject</th><th>Obtained Marks</th></tr>\
         <tr><td>2310211T</td><td>Mock</td><td>21</td></tr></table>",
        // A max column was seen on neither shape: max is absent and
        // is never read as obtained, alone or beside obtained.
        "<table><tr><th>Subject Code</th><th>Max Marks</th></tr>\
         <tr><td>2310211T</td><td>25</td></tr></table>",
        "<table><tr><th>Subject Code</th><th>Obtained Marks</th><th>Max Marks</th></tr>\
         <tr><td>2310211T</td><td>21</td><td>25</td></tr></table>",
        // Assessment Type is the popup's grain, not this table's.
        "<table><tr><th>Subject Code</th><th>Assessment Type</th><th>Obtained Marks</th></tr>\
         <tr><td>2310211T</td><td>Mock A1</td><td>21</td></tr></table>",
    ] {
        assert_layout(html);
    }
}

#[test]
fn real_drift_is_loud_never_silent_empty_or_guessed() {
    for html in [
        // Login bounce / no anchored header at all.
        "<html><body>Please login</body></html>",
        // Code + name but no marks column.
        "<table><tr><th>Subject Code</th><th>Subject Name</th></tr>\
         <tr><td>2310211T</td><td>Mock</td></tr></table>",
        // Marks but no code column.
        "<table><tr><th>Subject Name</th><th>Obtained Marks</th></tr>\
         <tr><td>Mock</td><td>21</td></tr></table>",
        // Duplicate obtained anchors: ambiguous, never first-wins.
        "<table><tr><th>Subject Code</th><th>Obtained Marks</th><th>Marks Obtained</th></tr>\
         <tr><td>2310211T</td><td>21</td><td>22</td></tr></table>",
        // Duplicate code anchors likewise.
        "<table><tr><th>Subject Code</th><th>Course Code</th><th>Obtained Marks</th></tr>\
         <tr><td>2310211T</td><td>2310211T</td><td>21</td></tr></table>",
    ] {
        assert_layout(html);
    }
    // Malformed obtained / missing code poison the whole page, on
    // both shapes. A combined "code - name" cell was seen on
    // neither shape and is not split by guessing: the whitespace
    // makes it a malformed code identity.
    for rows in [
        "<tr><td>1</td><td>2310211T</td><td>Mock</td><td>22/25</td></tr>",
        "<tr><td>1</td><td>2310211T</td><td>Mock</td><td>AB</td></tr>",
        "<tr><td>1</td><td>2310211T</td><td>Mock</td><td>-3</td></tr>",
        "<tr><td>1</td><td></td><td>Mock</td><td>21</td></tr>",
        "<tr><td>1</td><td>2310211T - Mock Combined</td><td>Mock</td><td>21</td></tr>",
    ] {
        assert_layout(&shape_b_page(rows));
    }
    for mark in ["22/25", "AB", "-3", "22%"] {
        assert_layout(&shape_a_page(&shape_a_row(
            "2310901T",
            "DECEMBER 2026",
            "Mock One",
            mark,
        )));
    }
    // Blank Show link cell: no code identity, drift.
    assert_layout(&shape_a_page(
        "<tr><td><a href=\"#\"></a></td><td>DECEMBER 2026</td><td>Mock One</td><td>12</td></tr>",
    ));
}

#[test]
fn real_heading_parenthetical_prints_the_session() {
    // 23 Dec 2026 browser check, real shape, no mock marker:
    // heading `Internal Marks (Session DECEMBER 2026)`, rows
    // printing the same session, no semester anywhere on the tab
    // (discovery composes semester from another page).
    let page = |heading: &str, rows: &str| {
        format!(
            "<html><body><a href=\"#tab\">Internal Marks</a>{heading}\
             <table class=\"grid\">\
             <tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th>\
             <th>Internal Mark</th></tr>{rows}</table></body></html>"
        )
    };
    let rows = shape_a_row("2310901T", "DECEMBER 2026", "Mock One", "12");
    let data = parse(&page(
        "<h2>Internal Marks (Session DECEMBER 2026)</h2>",
        &rows,
    ))
    .expect("heading page parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(data.semester, None, "not printed: never invented");
    assert_eq!(data.courses.len(), 1);

    // Anchored but empty: the heading alone still names the
    // session, so discovery can compose it with another page's
    // semester before any mark is posted.
    let data = parse(&page(
        "<h2>Internal Marks (Session DECEMBER 2026)</h2>",
        "<tr><td colspan=\"4\">No records found</td></tr>",
    ))
    .expect("empty heading page parses");
    assert!(data.courses.is_empty());
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));

    // Heading vs rows disagreeing is unknown, never either side
    // winning; courses still parse.
    let data = parse(&page("<h2>Internal Marks (Session MAY 2026)</h2>", &rows))
        .expect("disagreeing heading parses courses");
    assert_eq!(data.session, None);
    assert_eq!(data.courses.len(), 1);

    // A qualifier parenthetical and a script-spelled heading
    // supply nothing; the rows' agreed session stands alone.
    for heading in [
        "<h2>Internal Marks (Regular)</h2>",
        "<script>var h = 'Internal Marks (Session MAY 2026)';</script>\
         <h2>Internal Marks</h2>",
    ] {
        let data = parse(&page(heading, &rows)).expect("variant parses");
        assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"), "{heading}");
    }
}

#[test]
fn real_december_case_heading_poisoning_and_fixed_semester() {
    // FIX C: `December 2026` rows and a `DECEMBER 2026` heading
    // are one session (and vice versa); the heading scan is
    // anchored (visible, non-cell, segment-whole, before the
    // anchored table) so notices, hidden panes and footers
    // cannot poison it; a heading conflict is not resurrected by
    // the rows; an anchored `(Sem III)` parenthetical names the
    // fixed semester canonicalised.
    let page = |before: &str, rows: &str, after: &str| {
        format!(
            "<html><body><a href=\"#tab\">Internal Marks</a>{before}\
             <table class=\"grid\">\
             <tr><th>Show</th><th>SESSION NAME</th><th>COURSE NAME</th>\
             <th>Internal Mark</th></tr>{rows}</table>{after}</body></html>"
        )
    };
    let december_rows = shape_a_row("2310901T", "December 2026", "Mock One", "12");
    let upper_rows = shape_a_row("2310901T", "DECEMBER 2026", "Mock One", "12");

    for (before, rows) in [
        (
            "<h2>Internal Marks (Session DECEMBER 2026)</h2>",
            &december_rows,
        ),
        (
            "<h2>Internal Marks (Session December 2026)</h2>",
            &upper_rows,
        ),
        ("", &december_rows),
    ] {
        let data = parse(&page(before, rows, "")).expect("December variant parses");
        assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"), "{before}");
        assert_eq!(data.semester, None, "not printed: never invented");
    }

    // Poisoning attempts supply nothing; the rows' session stands.
    for (before, after) in [
        // Notice sentence mentioning the heading shape.
        (
            "<div>Notice: Internal Marks (Session MAY 2026) are published</div>",
            "",
        ),
        // Hidden other-tab pane heading.
        (
            "<div style=\"display:none\">\
             <h2>Internal Marks (Session MAY 2026)</h2></div>",
            "",
        ),
        // Footer heading after the anchored table.
        ("", "<h2>Internal Marks (Session MAY 2026)</h2>"),
    ] {
        let data = parse(&page(before, &upper_rows, after)).expect("poison page parses");
        assert_eq!(
            data.session.as_deref(),
            Some("DECEMBER 2026"),
            "{before} {after}"
        );
        assert_eq!(data.courses.len(), 1);
    }

    // Two anchored headings disagreeing is a conflict the rows
    // do not resurrect, even when one heading agrees with them.
    let data = parse(&page(
        "<h2>Internal Marks (Session DECEMBER 2026)</h2>\
         <h2>Internal Marks (Session MAY 2026)</h2>",
        &upper_rows,
        "",
    ))
    .expect("conflicting headings parse courses");
    assert_eq!(data.session, None);
    assert_eq!(data.courses.len(), 1);

    // Anchored fixed-semester parenthetical, alone and combined
    // with the session, on an anchored-but-empty tab.
    let empty = "<tr><td colspan=\"4\">No records found</td></tr>";
    let data = parse(&page("<h2>Internal Marks (Sem III)</h2>", empty, ""))
        .expect("heading-semester page parses");
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.session, None);
    let data = parse(&page(
        "<h2>Internal Marks (Session DECEMBER 2026, Sem III)</h2>",
        &upper_rows,
        "",
    ))
    .expect("combined heading page parses");
    assert_eq!(data.session.as_deref(), Some("DECEMBER 2026"));
    assert_eq!(data.semester.as_deref(), Some("III"));
}
