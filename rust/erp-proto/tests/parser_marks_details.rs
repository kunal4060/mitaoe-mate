//! Marks Details parser contracts (disabled page).
//!
//! The real check (22 Dec 2026,
//! `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`) found **no Marks Details
//! tab or menu item** in the ERP — the 11 Student Complete Detail
//! tabs do not include one — so `pagespec::MARKS_DETAILS` is
//! disabled (`NavSpec::disabled()`, build_request refuses; pinned
//! in `fixtures.rs`) and must stay disabled until a real source
//! page is captured. These tests pin only the dormant parser's
//! behaviour if it is ever re-enabled against a captured page:
//! rows are generic label/value pairs and an empty list is
//! legitimate. Extraction anchors generically on a
//! real HTML table header naming a subject-grain and a marks-grain
//! column (every printed column kept verbatim as a field), with the
//! mock fixture format as fallback when no such header exists.
//! These tests pin the distinction that
//! matters for the cache guard: a recognised layout with no rows is
//! `Ok(empty)`, while an unrecognised or drifted body is a typed
//! [`ErpError::UnrecognisedLayout`] naming the page — never a panic,
//! never silent empty, never invented marks/columns. Semester/session
//! are optional term identity: absent/blank/conflicting is `None`,
//! present-but-malformed (control characters, over-long) is drift.
//! All values below are invented MOCK values; no real student data.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::marks_details::{self, parse_marks_details};
use erp_proto::types::MarksDetailsData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn body(rows: &str) -> String {
    format!("{MARKER}<html><body><table>{rows}</table></body></html>")
}

fn body_attrs(attrs: &str, rows: &str) -> String {
    format!("{MARKER}<html><body {attrs}><table>{rows}</table></body></html>")
}

fn row(fields: &str) -> String {
    format!(r#"<tr data-mock-row="marks-details-row" data-fields="{fields}"></tr>"#)
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) -> String {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "marks_details", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for marks_details, got {other:?}"),
    }
}

#[test]
fn page_name_and_fetched_at_pass_through_verbatim() {
    assert_eq!(marks_details::PAGE, "marks_details");
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_marks_details(MARKER, stamp).expect("marker-only body parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

#[test]
fn recon_empty_fixture_is_legitimate_empty_with_term_labels() {
    // The shipped fixture is the recon empty state: tab exists, no
    // rows, semester/session printed.
    let data = parse_marks_details(include_str!("../fixtures/marks_details.html"), NOW)
        .expect("empty marks-details fixture parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert!(data.rows.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(pagespec::MARKS_DETAILS.is_empty(&data));

    // Marker with an empty table, and marker alone, are the same
    // legitimate empty — the cache guard decides whether storing it
    // over good data is allowed, the parser must not error. No term
    // labels printed means `None`, never an invented semester.
    for html in [MARKER.to_string(), body("")] {
        let data = parse_marks_details(&html, NOW).expect("recognised empty parses");
        assert!(data.rows.is_empty());
        assert_eq!(data.semester, None);
        assert_eq!(data.session, None);
    }
}

#[test]
fn unrecognised_layout_is_typed_error_never_empty() {
    // Empty-vs-failure: without the recognised marker every body —
    // including an empty one, a login bounce, and one carrying
    // row-shaped markup plus plausible term labels — is drift, not
    // "marks not published yet".
    for html in [
        "",
        "   \n\t ",
        "<html><body>real ERP page?</body></html>",
        "<html><body><form>Username Password Login</form></body></html>",
        "<!-- mock fixture --><table></table>", // marker is case-sensitive
        r#"<body data-mock-semester="Sem 5" data-mock-session="2026-27"><tr data-mock-row="marks-details-row" data-fields="Subject=Mock;Marks=85"></tr></body>"#,
    ] {
        assert_layout(parse_marks_details(html, NOW));
    }
}

#[test]
fn rows_keep_order_fields_and_lifted_status() {
    let html = body_attrs(
        r#"data-mock-semester="Sem 5" data-mock-session="2026-27""#,
        &format!(
            "{}{}",
            row("Subject=Mock Maths;Marks=85;Status=Published"),
            row("Subject=Mock Physics;Marks=72;Status=Withheld"),
        ),
    );
    let data = parse_marks_details(&html, NOW).expect("two rows parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.rows.len(), 2);
    assert!(!pagespec::MARKS_DETAILS.is_empty(&data));

    let first = &data.rows[0];
    assert_eq!(first.status.as_deref(), Some("Published"));
    // Status is lifted out AND stays in fields: nothing is dropped.
    assert_eq!(first.fields.len(), 3);
    assert_eq!(first.get("subject"), Some("Mock Maths"));
    assert_eq!(first.get("MARKS"), Some("85"));
    assert_eq!(first.get("Status"), Some("Published"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Withheld"));
    assert_eq!(data.rows[1].get("Subject"), Some("Mock Physics"));
}

#[test]
fn absent_blank_or_conflicting_term_labels_are_none_never_invented() {
    // One label present, the other absent: each stands alone.
    let data = parse_marks_details(
        &body_attrs(r#"data-mock-semester="Sem 5""#, &row("Marks=85")),
        NOW,
    )
    .expect("semester-only page parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session, None);
    assert_eq!(data.rows.len(), 1);

    // Blank labels are absence, not an empty-string identity.
    let data = parse_marks_details(
        &body_attrs(r#"data-mock-semester="  " data-mock-session="""#, ""),
        NOW,
    )
    .expect("blank term labels parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);

    // Conflicting duplicates are ambiguous: never first-wins, the
    // label reads as absent while the rows still parse.
    let data = parse_marks_details(
        &body_attrs(
            r#"data-mock-semester="Sem 5" data-mock-semester="Sem 6" data-mock-session="2026-27""#,
            &row("Marks=85"),
        ),
        NOW,
    )
    .expect("conflicting semester page parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.rows.len(), 1);

    // Agreeing duplicates (padding aside) are the same identity.
    let data = parse_marks_details(
        &body_attrs(
            r#"data-mock-semester=" Sem 5 " data-mock-semester="Sem 5""#,
            "",
        ),
        NOW,
    )
    .expect("agreeing semester page parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
}

#[test]
fn term_labels_are_trimmed_and_entities_decoded() {
    let data = parse_marks_details(
        &body_attrs(
            r#"data-mock-semester="  Sem 5 &amp; 6  " data-mock-session=" 2026-27 ""#,
            "",
        ),
        NOW,
    )
    .expect("padded term labels parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5 & 6"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
}

#[test]
fn malformed_term_labels_are_drift_and_never_echoed() {
    // Term identity, not display text: a label TermKey would refuse
    // (control characters / over-long) must fail loudly instead of
    // filing the page under an unusable identity.
    let detail = assert_layout(parse_marks_details(
        &body_attrs("data-mock-semester=\"Sem\u{1b}[31m5\"", &row("Marks=85")),
        NOW,
    ));
    assert!(
        detail.contains("data-mock-semester"),
        "detail names the field: {detail:?}"
    );
    assert!(
        !detail.contains('\u{1b}'),
        "detail must not echo the hostile value: {detail:?}"
    );

    let detail = assert_layout(parse_marks_details(
        &body_attrs("data-mock-session=\"2026\u{0}-27\"", ""),
        NOW,
    ));
    assert!(detail.contains("data-mock-session"), "{detail:?}");

    // Over the 128-char term-label cap is drift; exactly at it parses.
    let over = "S".repeat(129);
    let detail = assert_layout(parse_marks_details(
        &body_attrs(&format!(r#"data-mock-semester="{over}""#), ""),
        NOW,
    ));
    assert!(detail.contains("128"), "{detail:?}");

    let at_cap = "S".repeat(128);
    let data = parse_marks_details(
        &body_attrs(&format!(r#"data-mock-semester="{at_cap}""#), ""),
        NOW,
    )
    .expect("at-cap semester parses");
    assert_eq!(data.semester.as_deref(), Some(at_cap.as_str()));
}

#[test]
fn fake_term_labels_in_text_comments_and_scripts_are_ignored() {
    let html = format!(
        "{MARKER}<!-- <body data-mock-semester=\"Sem 9\"> -->\
         <script>var s = 'data-mock-session=\"1999-00\"';</script>\
         <p>data-mock-semester=\"Sem 8\"</p>{}",
        body_attrs(r#"data-mock-semester="Sem 5""#, &row("Marks=85"))
    );
    let data = parse_marks_details(&html, NOW).expect("fake labels ignored");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session, None);
    assert_eq!(data.rows.len(), 1);
}

#[test]
fn absent_or_blank_status_is_none_never_invented() {
    // No Status field at all.
    let data = parse_marks_details(&body(&row("Subject=Mock Maths;Marks=85")), NOW)
        .expect("row without status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);

    // Blank Status beside a real field: the blank pair is carried
    // verbatim, but it is absence, not a status value.
    let data = parse_marks_details(&body(&row("Status= ;Marks=85")), NOW)
        .expect("row with blank status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(data.rows[0].fields[0].value, "");

    // A stray data-status attribute is not a column: columns are
    // unverified, so only data-fields may supply a status or marks.
    let html = body(
        r#"<tr data-mock-row="marks-details-row" data-status="Published" data-marks="99" data-fields="Subject=Mock Maths"></tr>"#,
    );
    let data = parse_marks_details(&html, NOW).expect("row with stray attrs parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 1);
    assert_eq!(data.rows[0].get("Marks"), None);
}

#[test]
fn conflicting_status_is_withheld_agreeing_status_is_lifted() {
    let data = parse_marks_details(
        &body(&row("Status=Published;Marks=85;status=Withheld")),
        NOW,
    )
    .expect("conflicting status row parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);
    assert_eq!(data.rows[0].fields.len(), 3);

    let data = parse_marks_details(&body(&row("Status= Published ;STATUS=Published")), NOW)
        .expect("agreeing status row parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("Published"));
    assert_eq!(data.rows[0].get("status"), Some("Published"));
}

#[test]
fn blank_or_missing_field_rows_are_drift_not_empty_records() {
    // A row tag with no data is a drifted layout, distinct from a
    // page with no rows: it must fail loudly, not render a blank
    // card or count as a non-empty parse.
    for html in [
        body(r#"<tr data-mock-row="marks-details-row"></tr>"#),
        body(r#"<tr data-mock-row="marks-details-row" data-fields></tr>"#),
        body(&row("")),
        body(&row("   ")),
        body(&row(";;;")),
        body(&row("Status=;Marks=  ")),
        // One good row does not rescue a blank one after it.
        body(&format!("{}{}", row("Marks=85"), row("Status=;Marks="))),
    ] {
        assert_layout(parse_marks_details(&html, NOW));
    }
}

#[test]
fn malformed_generic_fields_fail_loudly_never_partially() {
    for fields in [
        "Marks without equals",
        "=orphan value",
        "Marks=85;trailing junk",
        // A ';' inside a value cannot be represented in the mock
        // encoding; that is loud drift, never silent truncation.
        "Remark=late; again",
    ] {
        assert_layout(parse_marks_details(&body(&row(fields)), NOW));
    }

    // '=' inside a value is data, kept whole (split on first '=').
    let data = parse_marks_details(&body(&row("Remark=grade=a;Status=Published")), NOW)
        .expect("value containing '=' parses");
    assert_eq!(data.rows[0].get("Remark"), Some("grade=a"));
}

#[test]
fn marks_looking_values_stay_verbatim_no_coercion() {
    // Columns are unverified: the parser must not parse, normalise,
    // total or invent numbers (no float rounding, no percent math,
    // no grade scheme). Verbatim text is the only honest output —
    // including a printed 0, which is data, not absence.
    let data = parse_marks_details(
        &body(&row(
            "Marks=085;Total=+100;Ratio=1e2;Percent=85%;Delta=-0;Zero=0;Grade=A+;Absent=AB",
        )),
        NOW,
    )
    .expect("marks-looking fields parse");
    let row = &data.rows[0];
    assert_eq!(row.get("Marks"), Some("085"));
    assert_eq!(row.get("Total"), Some("+100"));
    assert_eq!(row.get("Ratio"), Some("1e2"));
    assert_eq!(row.get("Percent"), Some("85%"));
    assert_eq!(row.get("Delta"), Some("-0"));
    assert_eq!(row.get("Zero"), Some("0"));
    assert_eq!(row.get("Grade"), Some("A+"));
    assert_eq!(row.get("Absent"), Some("AB"));
    assert_eq!(row.status, None);
}

#[test]
fn labels_and_values_are_trimmed_internal_spacing_kept() {
    let data = parse_marks_details(
        &body(&row(
            "  Subject  =  Mock  double  space  ; Status = Published ",
        )),
        NOW,
    )
    .expect("padded fields parse");
    assert_eq!(data.rows[0].fields[0].label, "Subject");
    assert_eq!(data.rows[0].get("Subject"), Some("Mock  double  space"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Published"));
}

#[test]
fn other_row_kinds_and_fake_rows_do_not_invent_records() {
    // Rows of other pages' kinds are not marks records; the row-kind
    // value is case-sensitive data.
    let html = body(
        r#"<tr data-mock-row="internal-marks-course" data-fields="Status=Published"></tr>
           <tr data-mock-row="Marks-Details-Row" data-fields="Status=Published"></tr>"#,
    );
    let data = parse_marks_details(&html, NOW).expect("foreign rows parse as empty");
    assert!(data.rows.is_empty());

    // Row-shaped text in comments, scripts and plain text is text.
    let html = format!(
        "{MARKER}<!-- <tr data-mock-row=\"marks-details-row\" data-fields=\"Marks=99\"> -->\
         <script>var s = '<tr data-mock-row=\"marks-details-row\" data-fields=\"Marks=99\">';</script>\
         <p>data-mock-row=\"marks-details-row\"</p>{}",
        row("Subject=Mock real row;Marks=85")
    );
    let data = parse_marks_details(&html, NOW).expect("fake rows ignored");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Marks"), Some("85"));
}

#[test]
fn attribute_names_case_insensitive_and_entities_decoded() {
    let html = body(
        r#"<tr DATA-MOCK-ROW="marks-details-row" DATA-FIELDS="Subject=Fish &amp; Chips;Status=Published"></tr>"#,
    );
    let data = parse_marks_details(&html, NOW).expect("uppercase attrs parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Subject"), Some("Fish & Chips"));

    // Single-quoted values and a '>' inside a quoted value.
    let html = body(
        "<tr data-mock-row=\"marks-details-row\" data-fields='Remark=marks > 40;Status=Published'></tr>",
    );
    let data = parse_marks_details(&html, NOW).expect("single-quoted fields parse");
    assert_eq!(data.rows[0].get("Remark"), Some("marks > 40"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Published"));
}

#[test]
fn duplicate_attributes_and_unterminated_tags_are_drift() {
    for html in [
        // Duplicate data-fields: ambiguous, never first-wins.
        body(
            r#"<tr data-mock-row="marks-details-row" data-fields="Marks=85" data-fields="Marks=99"></tr>"#,
        ),
        body(
            r#"<tr data-mock-row="marks-details-row" data-fields="Marks=85" DATA-FIELDS="Marks=99"></tr>"#,
        ),
        // Unterminated tag / quote: truncated body, not a partial row.
        format!("{MARKER}<tr data-mock-row=\"marks-details-row\" data-fields=\"Marks=85\""),
        format!("{MARKER}<tr data-mock-row=\"marks-details-row\" data-fields=\"Marks=85>"),
    ] {
        assert_layout(parse_marks_details(&html, NOW));
    }
}

#[test]
fn unicode_values_survive_verbatim_without_panic() {
    let data = parse_marks_details(&body(&row("Subject=Mock नोट 📌 café;Marks=85")), NOW)
        .expect("unicode fields parse");
    assert_eq!(data.rows[0].get("Subject"), Some("Mock नोट 📌 café"));

    // Hostile bytes in a field value are drift (as in the real
    // table), never stored and never a panic: dropping the result
    // would also pass if the ESC/NUL were silently cached.
    let html = body(&row("Remark=Mock\u{0}note\u{1b}[31m;Marks=85"));
    assert_layout(parse_marks_details(&html, NOW));
}

#[test]
fn parser_caps_fail_as_layout_errors_not_panics() {
    // Oversized body.
    let huge = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
    assert_layout(parse_marks_details(&huge, NOW));

    // More rows than the page budget allows.
    let many = body(&row("Marks=85").repeat(10_001));
    assert_layout(parse_marks_details(&many, NOW));

    // More generic fields in one row than the per-row cap allows.
    let fields = (0..257)
        .map(|i| format!("F{i}=v"))
        .collect::<Vec<_>>()
        .join(";");
    assert_layout(parse_marks_details(&body(&row(&fields)), NOW));
}

#[test]
fn parsed_payload_round_trips_and_status_is_recomputed() {
    let data = parse_marks_details(
        &body_attrs(
            r#"data-mock-semester="Sem 5" data-mock-session="2026-27""#,
            &row("Subject=Mock Maths;Marks=85;Status=Published"),
        ),
        NOW,
    )
    .expect("row parses");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: MarksDetailsData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);

    // A hand-edited cache claiming a different status is corrected
    // from the row's own fields on the way back in.
    let forged = r#"{"semester":"Sem 5","session":"2026-27","rows":[{"fields":[
        {"label":"Subject","value":"Mock Maths"},
        {"label":"Status","value":"Published"}],
        "status":"Withheld"}],"fetched_at_unix":1}"#;
    let back: MarksDetailsData = serde_json::from_str(forged).expect("forged cache reads");
    assert_eq!(back.rows[0].status.as_deref(), Some("Published"));
    assert_eq!(back.semester.as_deref(), Some("Sem 5"));
}

// ---------------------------------------------------------------------------
// Real HTML table shape (generic header anchor, mock fallback).
// All values invented; no real student data.
// ---------------------------------------------------------------------------

#[test]
fn real_table_anchors_on_header_text_and_keeps_every_column_verbatim() {
    // ASP.NET-grid shape: layout chrome around the grid, columns in
    // an order no position-based parser could assume, an unknown
    // extra column, and a Status column lifted AND kept.
    let html = r#"<html><body><div class="tab"><h3>Marks Details</h3>
        <table id="ctl00_grid"><thead><tr>
        <th>Sr. No.</th><th>Status</th><th>Subject Name</th>
        <th>Marks Obtained</th><th>Max Marks</th><th>Grade</th>
        </tr></thead><tbody>
        <tr><td>1</td><td>Published</td><td>Mock Maths</td>
        <td>085</td><td>100</td><td>A+</td></tr>
        <tr><td>2</td><td>Withheld</td><td>Mock Physics &amp; Lab</td>
        <td>AB</td><td>100</td><td>-</td></tr>
        </tbody></table></div></body></html>"#;
    let data = parse_marks_details(html, NOW).expect("real table parses");
    // Real tab prints no trustworthy term labels: never invented.
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    assert!(!pagespec::MARKS_DETAILS.is_empty(&data));

    let first = &data.rows[0];
    assert_eq!(first.status.as_deref(), Some("Published"));
    assert_eq!(first.fields.len(), 6);
    assert_eq!(first.fields[0].label, "Sr. No.");
    assert_eq!(first.get("subject name"), Some("Mock Maths"));
    // Verbatim: no coercion of 085, no invented total/percent.
    assert_eq!(first.get("Marks Obtained"), Some("085"));
    assert_eq!(first.get("Max Marks"), Some("100"));
    assert_eq!(first.get("Grade"), Some("A+"));
    assert_eq!(first.get("Status"), Some("Published"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Withheld"));
    assert_eq!(data.rows[1].get("Subject Name"), Some("Mock Physics & Lab"));
    assert_eq!(data.rows[1].get("Marks Obtained"), Some("AB"));
}

#[test]
fn real_header_anchor_variants_and_assessment_grain() {
    // Course-code grain, punctuation/case/spacing variants, a
    // %-only marks column, td (not th) header cells, nested markup
    // and &nbsp; in labels/values.
    let html = "<table><tr><td>COURSE&nbsp;CODE</td><td><span>Course</span></td>\
                <td>%</td><td>Result</td></tr>\
                <tr><td>MOCK101</td><td>Mock&nbsp; Maths</td><td>85%</td><td>Pass</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("course/% header anchors");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("COURSE CODE"), Some("MOCK101"));
    assert_eq!(data.rows[0].get("%"), Some("85%"));
    assert_eq!(data.rows[0].get("Result"), Some("Pass"));
    assert_eq!(data.rows[0].status, None);

    // Assessment grain (component rows, no subject column).
    let html = "<table><tr><th>Assessment Type</th><th>Obtained</th><th>Max</th></tr>\
                <tr><td>Mock IA</td><td>22</td><td>25</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("assessment header anchors");
    assert_eq!(data.rows[0].get("Assessment Type"), Some("Mock IA"));
    assert_eq!(data.rows[0].get("Obtained"), Some("22"));
}

#[test]
fn real_empty_tab_is_legitimate_only_under_recognised_header() {
    for html in [
        // Header only.
        "<table><tr><th>Subject</th><th>Marks</th></tr></table>",
        // Header plus the spanning empty-grid row.
        "<table><tr><th>Subject</th><th>Marks</th><th>Status</th></tr>\
         <tr><td colspan=\"3\">No records found</td></tr></table>",
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td colspan=\"2\">Marks not available</td></tr></table>",
    ] {
        let data = parse_marks_details(html, NOW).expect("recognised empty parses");
        assert!(data.rows.is_empty(), "{html}");
        assert_eq!(data.semester, None);
        assert!(pagespec::MARKS_DETAILS.is_empty(&data));
    }
}

#[test]
fn tables_without_both_anchor_grains_are_not_marks() {
    // No anchor anywhere -> mock fallback -> unrecognised layout,
    // never the other widget's rows filed as marks.
    for html in [
        // Subject grain only.
        "<table><tr><th>Subject</th><th>Faculty</th></tr>\
         <tr><td>Mock Maths</td><td>Mock Prof</td></tr></table>",
        // Marks grain only.
        "<table><tr><th>Marks</th><th>Max Marks</th></tr>\
         <tr><td>85</td><td>100</td></tr></table>",
        // Attendance shape: Course + Total never anchors.
        "<table><tr><th>Course Code</th><th>Course Name</th><th>Total</th><th>Present</th></tr>\
         <tr><td>MOCK101</td><td>Mock Maths</td><td>40</td><td>36</td></tr></table>",
        // Remarks is not Marks; Status alone is not a marks grain.
        "<table><tr><th>Subject</th><th>Remarks</th><th>Status</th></tr>\
         <tr><td>Mock Maths</td><td>Good</td><td>Published</td></tr></table>",
        // Both grains crammed in one cell is one column, not a table.
        "<table><tr><th>Subject Marks</th><th>Faculty</th></tr>\
         <tr><td>85</td><td>Mock Prof</td></tr></table>",
    ] {
        assert_layout(parse_marks_details(html, NOW));
    }
}

#[test]
fn real_table_wins_over_mock_and_drift_never_falls_back() {
    // Both shapes in one body: the real table is the data, mock
    // rows/term attributes are fixture residue, not a second source.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\">\
         <table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock Real</td><td>85</td></tr></table>{}</body>",
        row("Subject=Mock Fixture;Marks=99")
    );
    let data = parse_marks_details(&html, NOW).expect("real table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Subject"), Some("Mock Real"));
    assert_eq!(data.semester, None);

    // Anchored but drifted real table + perfectly good mock rows:
    // loud drift, the mock fallback must not mask it.
    let html = format!(
        "{MARKER}<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock Real</td></tr></table>{}",
        row("Subject=Mock Fixture;Marks=99")
    );
    assert_layout(parse_marks_details(&html, NOW));
}

#[test]
fn malformed_real_rows_are_drift_not_partial_or_blank() {
    for html in [
        // Width mismatch either way.
        "<table><tr><th>Subject</th><th>Marks</th></tr><tr><td>Mock</td></tr></table>",
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock</td><td>85</td><td>extra</td></tr></table>",
        // Blank data row under the header (spacer tr with no cells
        // is fine; a full-width blank row is a blank card).
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td> </td><td>&nbsp;</td></tr></table>",
        // One good row does not rescue a blank one after it.
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock</td><td>85</td></tr><tr><td></td><td></td></tr></table>",
        // Single-cell footnote/pager row is not a record.
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock</td><td>85</td></tr>\
         <tr><td colspan=\"2\">Page 1 of 2</td></tr></table>",
        // Blank header label: no invented column name.
        "<table><tr><th>Subject</th><th>Marks</th><th></th></tr>\
         <tr><td>Mock</td><td>85</td><td>x</td></tr></table>",
        // Control character smuggled through an entity.
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock&#27;[31m</td><td>85</td></tr></table>",
    ] {
        assert_layout(parse_marks_details(html, NOW));
    }
}

#[test]
fn real_sections_repeat_headers_and_other_widgets() {
    // Repeated identical header inside the grid is skipped; a
    // different all-th header ends the section; a second anchored
    // table appends with its own labels; rows after the table end
    // never leak in.
    let html = "<table><tr><th>Subject</th><th>Marks</th></tr>\
                <tr><td>Mock Maths</td><td>85</td></tr>\
                <tr><th>Subject</th><th>Marks</th></tr>\
                <tr><td>Mock Physics</td><td>72</td></tr></table>\
                <table><tr><th>Day</th><th>Slot</th></tr>\
                <tr><td>Mon</td><td>1</td></tr></table>\
                <table><tr><th>Assessment</th><th>Score</th></tr>\
                <tr><td>Mock IA</td><td>22</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("sections parse");
    assert_eq!(data.rows.len(), 3);
    assert_eq!(data.rows[0].get("Subject"), Some("Mock Maths"));
    assert_eq!(data.rows[1].get("Subject"), Some("Mock Physics"));
    assert_eq!(data.rows[2].get("Assessment"), Some("Mock IA"));
    assert_eq!(data.rows[2].get("Score"), Some("22"));
}

#[test]
fn fake_real_tables_in_comments_and_scripts_do_not_anchor() {
    let html = "<!-- <table><tr><th>Subject</th><th>Marks</th></tr>\
                <tr><td>Fake</td><td>99</td></tr></table> -->\
                <script>var s = '<table><tr><th>Subject</th><th>Marks</th></tr>';</script>\
                <table><tr><th>Subject</th><th>Marks</th></tr>\
                <tr><td>Mock Real</td><td>85</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("real table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Marks"), Some("85"));

    // Only the fake table: no anchor, no mock marker -> drift.
    let html = "<!-- <table><tr><th>Subject</th><th>Marks</th></tr></table> -->\
                <p>Marks Details</p>";
    assert_layout(parse_marks_details(html, NOW));
}

#[test]
fn conflicting_real_status_columns_are_withheld() {
    // Duplicate Status columns ride along verbatim; conflicting
    // values withhold the lifted status, agreeing ones lift it.
    let html = "<table><tr><th>Subject</th><th>Marks</th><th>Status</th><th>Status</th></tr>\
                <tr><td>Mock</td><td>85</td><td>Published</td><td>Withheld</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("duplicate status parses");
    assert_eq!(data.rows[0].fields.len(), 4);
    assert_eq!(data.rows[0].status, None);

    let html = "<table><tr><th>Subject</th><th>Marks</th><th>Status</th><th>Status</th></tr>\
                <tr><td>Mock</td><td>85</td><td>Published</td><td>Published</td></tr></table>";
    let data = parse_marks_details(html, NOW).expect("agreeing status parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("Published"));
}

#[test]
fn real_table_caps_fail_as_layout_errors_not_panics() {
    // More data rows than the page cap.
    let mut html = String::from("<table><tr><th>Subject</th><th>Marks</th></tr>");
    html.push_str(&"<tr><td>Mock</td><td>85</td></tr>".repeat(10_001));
    html.push_str("</table>");
    assert_layout(parse_marks_details(&html, NOW));

    // Header wider than the per-row cell cap: columns are never
    // silently dropped to fit.
    let mut html = String::from("<table><tr><th>Subject</th><th>Marks</th>");
    for i in 0..64 {
        html.push_str(&format!("<th>Extra {i}</th>"));
    }
    html.push_str("</tr></table>");
    assert_layout(parse_marks_details(&html, NOW));

    // One oversized data cell.
    let big = "x".repeat(64 * 1024 + 1);
    let html = format!(
        "<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>{big}</td><td>85</td></tr></table>"
    );
    assert_layout(parse_marks_details(&html, NOW));
}
