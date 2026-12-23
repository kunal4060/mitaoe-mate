//! Revaluation Details parser contracts (disabled page).
//!
//! The real check (22 Dec 2026,
//! `docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`) found **no Revaluation
//! Details tab and no revaluation menu item** in the ERP, so
//! `pagespec::REVALUATION_DETAILS` is disabled
//! (`NavSpec::disabled()`, build_request refuses; pinned in
//! `fixtures.rs`) and must stay disabled until a real source page
//! is captured; applying/paying is never parsed or submitted here.
//! These tests pin only the dormant parser's behaviour if it is
//! ever re-enabled against a captured page. Columns are
//! unverified, so rows are
//! generic label/value pairs with `Status` lifted only when present
//! and unambiguous, and an empty list (nothing applied for) is
//! legitimate. These tests pin the distinction that matters for the
//! cache guard: a recognised layout with no rows is `Ok(empty)`,
//! while an unrecognised or drifted body is a typed
//! [`ErpError::UnrecognisedLayout`] naming the page — never a panic,
//! never silent empty, never invented data, and never an apply/pay
//! affordance (a printed fee amount or payment status is read-only
//! data carried verbatim; paying is never parsed or offered). The first half pins the mock-fixture fallback; the
//! second half pins the real-shape HTML table extraction (generic
//! header anchor, no mock marker). All values below are invented
//! MOCK values; no real student data.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::revaluation_details::{self, parse_revaluation_details};
use erp_proto::types::RevaluationData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn body(rows: &str) -> String {
    format!("{MARKER}<html><body><table>{rows}</table></body></html>")
}

fn row(fields: &str) -> String {
    format!(r#"<tr data-mock-row="revaluation-row" data-fields="{fields}"></tr>"#)
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(
                page, "revaluation_details",
                "layout error must name the page"
            );
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for revaluation_details, got {other:?}"),
    }
}

#[test]
fn page_name_and_fetched_at_pass_through_verbatim() {
    assert_eq!(revaluation_details::PAGE, "revaluation_details");
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_revaluation_details(MARKER, stamp).expect("marker-only body parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

#[test]
fn shipped_fixture_parses_with_status_lifted_and_kept() {
    let data = parse_revaluation_details(include_str!("../fixtures/revaluation_details.html"), NOW)
        .expect("mock revaluation fixture parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(!pagespec::REVALUATION_DETAILS.is_empty(&data));

    let first = &data.rows[0];
    assert_eq!(first.status.as_deref(), Some("In Process"));
    // Status is lifted out AND stays in fields: nothing is dropped.
    assert_eq!(first.fields.len(), 3);
    assert_eq!(first.get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(first.get("applied on"), Some("2026-12-01"));
    assert_eq!(first.get("Status"), Some("In Process"));
}

#[test]
fn recognised_empty_layout_is_ok_empty_not_failure() {
    // Nothing applied for: marker alone and marker with an empty
    // table are the same legitimate empty — the cache guard decides
    // whether storing it over good data is allowed, the parser must
    // not error.
    for html in [MARKER.to_string(), body("")] {
        let data = parse_revaluation_details(&html, NOW).expect("recognised empty parses");
        assert!(data.rows.is_empty());
        assert_eq!(data.fetched_at_unix, NOW);
        assert!(pagespec::REVALUATION_DETAILS.is_empty(&data));
    }
}

#[test]
fn unrecognised_layout_is_typed_error_never_empty() {
    // Empty-vs-failure: without the recognised marker every body —
    // including an empty one and one carrying row-shaped markup —
    // is drift, not "no revaluation applied for".
    for html in [
        "",
        "   \n\t ",
        "<html><body>real ERP page?</body></html>",
        "<!-- mock fixture --><table></table>", // marker is case-sensitive
        r#"<tr data-mock-row="revaluation-row" data-fields="Status=In Process"></tr>"#,
    ] {
        assert_layout(parse_revaluation_details(html, NOW));
    }
}

#[test]
fn rows_keep_order_fields_and_lifted_status() {
    let html = body(&format!(
        "{}{}",
        row("Course=MOCK201 Mock Mathematics;Applied On=2026-12-01;Status=In Process"),
        row("Course=MOCK202 Mock Physics;Applied On=2026-12-03;Status=Completed"),
    ));
    let data = parse_revaluation_details(&html, NOW).expect("two rows parse");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
    assert_eq!(data.rows[0].get("COURSE"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Completed"));
    assert_eq!(data.rows[1].get("Course"), Some("MOCK202 Mock Physics"));
    assert_eq!(data.rows[1].get("Applied On"), Some("2026-12-03"));
}

#[test]
fn absent_or_blank_status_is_none_never_invented() {
    // No Status field at all.
    let data = parse_revaluation_details(&body(&row("Course=MOCK201 Mock Mathematics")), NOW)
        .expect("row without status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);

    // Blank Status beside a real field: the blank pair is carried
    // verbatim, but it is absence, not a status value.
    let data =
        parse_revaluation_details(&body(&row("Status= ;Course=MOCK201 Mock Mathematics")), NOW)
            .expect("row with blank status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(data.rows[0].fields[0].value, "");
}

#[test]
fn stray_attributes_invent_no_status_apply_or_payment_field() {
    // Columns are unverified and this is the read side only: only
    // data-fields may supply data. A stray data-status must not
    // become the status, and apply/payment-shaped attributes must
    // not surface as fields — applying and paying are never parsed.
    let html = body(
        r#"<tr data-mock-row="revaluation-row" data-status="Approved" data-apply="true" data-amount="500" data-fields="Course=MOCK201 Mock Mathematics"></tr>"#,
    );
    let data = parse_revaluation_details(&html, NOW).expect("row with stray attrs parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 1);
    assert_eq!(data.rows[0].get("Apply"), None);
    assert_eq!(data.rows[0].get("Amount"), None);
}

#[test]
fn conflicting_status_is_withheld_agreeing_status_is_lifted() {
    // Conflicting duplicates are ambiguous: never first-wins, both
    // fields stay visible in the row.
    let data = parse_revaluation_details(
        &body(&row(
            "Status=In Process;Course=MOCK201 Mock Mathematics;status=Completed",
        )),
        NOW,
    )
    .expect("conflicting status row parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);
    assert_eq!(data.rows[0].fields.len(), 3);

    // Agreeing duplicates (label case / padding aside) lift cleanly.
    let data = parse_revaluation_details(&body(&row("Status= In Process ;STATUS=In Process")), NOW)
        .expect("agreeing status row parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
    assert_eq!(data.rows[0].get("status"), Some("In Process"));
}

#[test]
fn blank_or_missing_field_rows_are_drift_not_empty_records() {
    // A row tag with no data is a drifted layout, distinct from a
    // page with no rows: it must fail loudly, not render a blank
    // card or count as a non-empty parse.
    for html in [
        body(r#"<tr data-mock-row="revaluation-row"></tr>"#),
        body(r#"<tr data-mock-row="revaluation-row" data-fields></tr>"#),
        body(&row("")),
        body(&row("   ")),
        body(&row(";;;")),
        body(&row("Status=;Course=  ")),
        // One good row does not rescue a blank one after it.
        body(&format!(
            "{}{}",
            row("Course=MOCK201 Mock Mathematics"),
            row("Status=;Course=")
        )),
    ] {
        assert_layout(parse_revaluation_details(&html, NOW));
    }
}

#[test]
fn malformed_generic_fields_fail_loudly_never_partially() {
    for fields in [
        "Course without equals",
        "=orphan value",
        "Course=MOCK201;trailing junk",
        // A ';' inside a value cannot be represented in the mock
        // encoding; that is loud drift, never silent truncation.
        "Remark=checked; again",
    ] {
        assert_layout(parse_revaluation_details(&body(&row(fields)), NOW));
    }

    // '=' inside a value is data, kept whole (split on first '=').
    let data = parse_revaluation_details(&body(&row("Remark=grade=a;Status=In Process")), NOW)
        .expect("value containing '=' parses");
    assert_eq!(data.rows[0].get("Remark"), Some("grade=a"));
}

#[test]
fn numeric_looking_values_stay_verbatim_no_coercion() {
    // Columns are unverified: the parser must not parse, normalise
    // or invent numbers (no marks parsing, no paise conversion, no
    // float rounding). Strict-number rules apply to typed columns;
    // here verbatim text is the only honest output.
    let data = parse_revaluation_details(
        &body(&row(
            "Old Marks=050;New Marks=+5;Ratio=1e3;Fee=1,000.50;Delta=-0;Percent=85%",
        )),
        NOW,
    )
    .expect("numeric-looking fields parse");
    let parsed = &data.rows[0];
    assert_eq!(parsed.get("Old Marks"), Some("050"));
    assert_eq!(parsed.get("New Marks"), Some("+5"));
    assert_eq!(parsed.get("Ratio"), Some("1e3"));
    assert_eq!(parsed.get("Fee"), Some("1,000.50"));
    assert_eq!(parsed.get("Delta"), Some("-0"));
    assert_eq!(parsed.get("Percent"), Some("85%"));
    assert_eq!(parsed.status, None);
}

#[test]
fn labels_and_values_are_trimmed_internal_spacing_kept() {
    let data = parse_revaluation_details(
        &body(&row(
            "  Course  =  MOCK201  Mock  Mathematics  ; Status = In Process ",
        )),
        NOW,
    )
    .expect("padded fields parse");
    assert_eq!(data.rows[0].fields[0].label, "Course");
    assert_eq!(
        data.rows[0].get("Course"),
        Some("MOCK201  Mock  Mathematics")
    );
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn other_row_kinds_and_fake_rows_do_not_invent_records() {
    // Rows of other pages' kinds are not revaluation records, and
    // the row-kind value is case-sensitive data.
    let html = body(
        r#"<tr data-mock-row="disciplinary-row" data-fields="Status=Pending"></tr>
           <tr data-mock-row="Revaluation-Row" data-fields="Status=In Process"></tr>"#,
    );
    let data = parse_revaluation_details(&html, NOW).expect("foreign rows parse as empty");
    assert!(data.rows.is_empty());

    // Row-shaped text in comments, scripts and plain text is text.
    let html = format!(
        "{MARKER}<!-- <tr data-mock-row=\"revaluation-row\" data-fields=\"Status=Fake\"> -->\
         <script>var s = '<tr data-mock-row=\"revaluation-row\" data-fields=\"Status=Fake\">';</script>\
         <p>data-mock-row=\"revaluation-row\"</p>{}",
        row("Course=MOCK201 Mock Mathematics;Status=In Process")
    );
    let data = parse_revaluation_details(&html, NOW).expect("fake rows ignored");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK201 Mock Mathematics"));
}

#[test]
fn attribute_names_case_insensitive_and_entities_decoded() {
    // HTML attribute names are case-insensitive; the row kind value
    // is case-sensitive data (covered above).
    let html = body(
        r#"<tr DATA-MOCK-ROW="revaluation-row" DATA-FIELDS="Course=Fish &amp; Chips;Status=In Process"></tr>"#,
    );
    let data = parse_revaluation_details(&html, NOW).expect("uppercase attrs parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("Fish & Chips"));

    // Single-quoted values and a '>' inside a quoted value.
    let html = body(
        "<tr data-mock-row=\"revaluation-row\" data-fields='Remark=marks > 40;Status=In Process'></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("single-quoted fields parse");
    assert_eq!(data.rows[0].get("Remark"), Some("marks > 40"));
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn duplicate_attributes_and_unterminated_tags_are_drift() {
    for html in [
        // Duplicate data-fields: ambiguous, never first-wins.
        body(
            r#"<tr data-mock-row="revaluation-row" data-fields="Course=One" data-fields="Course=Two"></tr>"#,
        ),
        body(
            r#"<tr data-mock-row="revaluation-row" data-fields="Course=One" DATA-FIELDS="Course=Two"></tr>"#,
        ),
        // Unterminated tag / quote: truncated body, not a partial row.
        format!("{MARKER}<tr data-mock-row=\"revaluation-row\" data-fields=\"Course=MOCK201\""),
        format!("{MARKER}<tr data-mock-row=\"revaluation-row\" data-fields=\"Course=MOCK201>"),
    ] {
        assert_layout(parse_revaluation_details(&html, NOW));
    }
}

#[test]
fn unicode_values_survive_verbatim_without_panic() {
    let data = parse_revaluation_details(
        &body(&row("Course=MOCK201 Mock गणित 📌 café;Status=In Process")),
        NOW,
    )
    .expect("unicode fields parse");
    assert_eq!(
        data.rows[0].get("Course"),
        Some("MOCK201 Mock गणित 📌 café")
    );

    // Hostile bytes in a value are drift (as in the real table),
    // never stored and never a panic: dropping the result would
    // also pass if the ESC/NUL were silently cached.
    let html = body(&row("Course=Mock\u{0}note\u{1b}[31m;Status=In Process"));
    assert_layout(parse_revaluation_details(&html, NOW));
}

#[test]
fn parser_caps_fail_as_layout_errors_not_panics() {
    // Oversized body.
    let huge = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
    assert_layout(parse_revaluation_details(&huge, NOW));

    // More rows than the page budget allows.
    let many = body(&row("Course=MOCK201 Mock Mathematics").repeat(10_001));
    assert_layout(parse_revaluation_details(&many, NOW));

    // More generic fields in one row than the per-row cap allows.
    let fields = (0..257)
        .map(|i| format!("F{i}=v"))
        .collect::<Vec<_>>()
        .join(";");
    assert_layout(parse_revaluation_details(&body(&row(&fields)), NOW));
}

#[test]
fn parsed_payload_round_trips_and_status_is_recomputed() {
    let data = parse_revaluation_details(
        &body(&row("Course=MOCK201 Mock Mathematics;Status=In Process")),
        NOW,
    )
    .expect("row parses");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: RevaluationData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);

    // A hand-edited cache claiming a different status is corrected
    // from the row's own fields on the way back in.
    let forged = r#"{"rows":[{"fields":[
        {"label":"Course","value":"MOCK201 Mock Mathematics"},
        {"label":"Status","value":"In Process"}],
        "status":"Approved"}],"fetched_at_unix":1}"#;
    let back: RevaluationData = serde_json::from_str(forged).expect("forged cache reads");
    assert_eq!(back.rows[0].status.as_deref(), Some("In Process"));
}

// ── Real-shape HTML table (generic header anchor, mock fallback) ──
//
// No MOCK marker below: these bodies are shaped like a MasterSoft
// GridView tab (thead/th, tbody rows, action links, hidden
// viewstate) with invented values. The parser must anchor on header
// text alone, carry fields verbatim, drop write-side columns and
// form controls, and never invent an apply/pay affordance.

fn real_table(headers: &[&str], rows: &str) -> String {
    let head: String = headers.iter().map(|h| format!("<th>{h}</th>")).collect();
    format!(
        "<html><body><form><input type=\"hidden\" name=\"__VIEWSTATE\" value=\"SECRET-TOKEN\">\
         <table class=\"grid\"><thead><tr>{head}</tr></thead><tbody>{rows}</tbody></table>\
         </form></body></html>"
    )
}

#[test]
fn real_gridview_table_parses_by_header_text_status_lifted() {
    let html = real_table(
        &[
            "Sr. No.",
            "Course",
            "Applied On",
            "Revaluation Status",
            "Action",
        ],
        "<tr><td>1</td><td><a href=\"/detail?id=9\">MOCK201 Mock Mathematics</a></td>\
         <td>01-12-2026</td><td>In Process</td>\
         <td><a href=\"/apply?id=9\">Apply</a> <a href=\"/pay?id=9\">Pay Now</a></td></tr>\
         <tr><td>2</td><td>MOCK202 Mock Physics</td><td>03-12-2026</td>\
         <td>Completed</td><td></td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("real table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    assert!(!pagespec::REVALUATION_DETAILS.is_empty(&data));

    let first = &data.rows[0];
    assert_eq!(first.status.as_deref(), Some("In Process"));
    // Action column dropped; hrefs and the viewstate never stored.
    assert_eq!(first.fields.len(), 4);
    assert_eq!(first.get("Sr. No."), Some("1"));
    assert_eq!(first.get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(first.get("Applied On"), Some("01-12-2026"));
    // "Revaluation Status" canonicalised to Status, lifted and kept.
    assert_eq!(first.get("Status"), Some("In Process"));
    assert_eq!(first.get("Action"), None);
    for row in &data.rows {
        for field in &row.fields {
            assert!(!field.value.contains("SECRET"), "token leaked: {field:?}");
            assert!(!field.value.contains("/apply"), "href leaked: {field:?}");
            assert!(
                !field.value.contains("Pay"),
                "pay affordance leaked: {field:?}"
            );
        }
    }
    assert_eq!(data.rows[1].status.as_deref(), Some("Completed"));
    assert_eq!(data.rows[1].get("Course"), Some("MOCK202 Mock Physics"));
}

#[test]
fn real_table_column_order_extra_columns_and_td_header() {
    // Header printed as <td>, columns reordered, marks columns with
    // no status at all: status stays None, numbers stay verbatim.
    let html = "<table><tr><td>New Marks</td><td>Subject</td><td>Old Marks</td>\
                <td>Remark</td></tr>\
                <tr><td>+5</td><td> MOCK201&nbsp; Mock\n  Mathematics </td>\
                <td>050</td><td>Fish &amp; Chips &gt; salad</td></tr></table>";
    let data = parse_revaluation_details(html, NOW).expect("td-header table parses");
    assert_eq!(data.rows.len(), 1);
    let row = &data.rows[0];
    assert_eq!(row.status, None);
    assert_eq!(row.get("Subject"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(row.get("Old Marks"), Some("050"));
    assert_eq!(row.get("New Marks"), Some("+5"));
    assert_eq!(row.get("Remark"), Some("Fish & Chips > salad"));
}

#[test]
fn real_recognised_empty_table_is_ok_empty() {
    for html in [
        real_table(&["Course", "Applied On", "Status"], ""),
        real_table(
            &["Course", "Applied On", "Status"],
            "<tr><td colspan=\"3\">No records found</td></tr>",
        ),
        real_table(
            &["Revaluation Type", "Subject", "Status"],
            "<tr><td colspan=\"3\">No revaluation applications</td></tr>",
        ),
    ] {
        let data = parse_revaluation_details(&html, NOW).expect("recognised empty parses");
        assert!(data.rows.is_empty());
        assert!(pagespec::REVALUATION_DETAILS.is_empty(&data));
    }
}

#[test]
fn real_unanchored_bodies_are_layout_errors_never_empty() {
    for html in [
        // Session-expiry login page shape.
        "<html><body><form><input name=\"user\"><input type=\"password\"></form></body></html>",
        // Lone columns are some other widget, not this table.
        "<table><tr><th>Status</th></tr><tr><td>Pending</td></tr></table>",
        "<table><tr><th>Course</th><th>Faculty</th></tr>\
         <tr><td>MOCK201</td><td>Prof. Mock</td></tr></table>",
        "<table><tr><th>Revaluation</th></tr><tr><td>Apply</td></tr></table>",
        "<table><tr><th>Name</th><th>City</th></tr><tr><td>Mock</td><td>Pune</td></tr></table>",
    ] {
        assert_layout(parse_revaluation_details(html, NOW));
    }
}

#[test]
fn real_write_side_columns_and_form_controls_never_stored() {
    // Select/Apply/Pay Now/Payment columns and every form control
    // (hidden, select, textarea) are the write side: none of their
    // values may surface. A printed fee amount and a payment status
    // are read-only data, carried verbatim — but the payment status
    // is never lifted as the revaluation status.
    let html = real_table(
        &[
            "Select",
            "Course",
            "Fee Amount",
            "Payment Status",
            "Status",
            "Apply",
            "Pay Now",
            "Payment",
        ],
        "<tr><td><input type=\"checkbox\" value=\"chk-9\"></td>\
         <td>MOCK201 Mock Mathematics<input type=\"hidden\" value=\"SECRET-TOKEN\">\
         <select><option selected>Chosen Subject</option></select>\
         <textarea>typed remark</textarea></td>\
         <td>1,000.50</td><td>Paid</td><td>In Process</td>\
         <td><a href=\"/apply\">Apply</a></td><td><a href=\"/pay\">Pay Now</a></td>\
         <td>500</td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("write-side columns parse");
    let row = &data.rows[0];
    assert_eq!(row.fields.len(), 4);
    assert_eq!(row.get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(row.get("Fee Amount"), Some("1,000.50"));
    assert_eq!(row.get("Payment Status"), Some("Paid"));
    assert_eq!(row.status.as_deref(), Some("In Process"));
    assert_eq!(row.get("Apply"), None);
    assert_eq!(row.get("Pay Now"), None);
    assert_eq!(row.get("Payment"), None);
    assert_eq!(row.get("Select"), None);
    for field in &row.fields {
        for leaked in ["SECRET", "chk-9", "Chosen", "typed remark", "Apply", "Pay"] {
            assert!(!field.value.contains(leaked), "{leaked} leaked: {field:?}");
        }
    }
}

#[test]
fn real_fake_tables_in_comments_and_scripts_invent_no_records() {
    let fake = "<table><tr><th>Course</th><th>Status</th></tr>\
                <tr><td>FAKE101</td><td>Approved</td></tr></table>";
    let html = format!(
        "<!-- {fake} --><script>var s = '{fake}';</script>\
         <style>/* {fake} */</style>{}",
        real_table(
            &["Course", "Status"],
            "<tr><td>MOCK201 Mock Mathematics</td><td>In Process</td></tr>",
        )
    );
    let data = parse_revaluation_details(&html, NOW).expect("real table after fakes parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn real_blank_status_none_conflicting_status_withheld() {
    let html = real_table(
        &["Course", "Status"],
        "<tr><td>MOCK201 Mock Mathematics</td><td> </td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("blank status row parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 2);

    // Two status columns disagreeing: ambiguous, never first-wins,
    // both fields stay visible.
    let html = real_table(
        &["Course", "Status", "Application Status"],
        "<tr><td>MOCK201 Mock Mathematics</td><td>In Process</td><td>Completed</td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("conflicting status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 3);

    let html = real_table(
        &["Course", "Status", "Revaluation Status"],
        "<tr><td>MOCK201 Mock Mathematics</td><td>In Process</td><td>In Process</td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("agreeing status parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn real_drifted_rows_fail_loudly_never_partially() {
    for rows in [
        // Row narrower than the header: columns cannot be guessed.
        "<tr><td>MOCK201 Mock Mathematics</td></tr>",
        // Row wider than the header.
        "<tr><td>MOCK201</td><td>01-12-2026</td><td>In Process</td><td>extra</td></tr>",
        // One good row does not rescue a drifted one after it.
        "<tr><td>MOCK201</td><td>01-12-2026</td><td>In Process</td></tr>\
         <tr><td>MOCK202</td></tr>",
        // A lone message row that is neither empty-state nor pager.
        "<tr><td colspan=\"3\">Session expired, login again</td></tr>",
    ] {
        let html = real_table(&["Course", "Applied On", "Status"], rows);
        assert_layout(parse_revaluation_details(&html, NOW));
    }

    // Every labelled value blank while the dropped Action column
    // carries text: a blank card, not a record.
    let html = real_table(
        &["Course", "Applied On", "Status", "Action"],
        "<tr><td></td><td></td><td></td><td><a href=\"/apply\">Apply</a></td></tr>",
    );
    assert_layout(parse_revaluation_details(&html, NOW));

    // A wholly blank spacer row is layout padding, skipped.
    let html = real_table(
        &["Course", "Applied On", "Status"],
        "<tr><td></td><td></td><td></td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("spacer row skipped");
    assert!(data.rows.is_empty());
}

#[test]
fn real_repeated_header_pager_and_second_grid() {
    // Paged grids re-print the header and add a pager footer; a
    // second anchored grid (e.g. theory/lab) appends its rows.
    let html = format!(
        "{}{}",
        real_table(
            &["Course", "Status"],
            "<tr><td>MOCK201 Mock Mathematics</td><td>In Process</td></tr>\
             <tr><th>Course</th><th>Status</th></tr>\
             <tr><td colspan=\"2\">1 2</td></tr>",
        ),
        real_table(
            &["Subject", "Old Marks", "New Marks"],
            "<tr><td>MOCK202 Mock Physics</td><td>40</td><td>45</td></tr>",
        )
    );
    let data = parse_revaluation_details(&html, NOW).expect("two grids parse");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(data.rows[1].get("Subject"), Some("MOCK202 Mock Physics"));
    assert_eq!(data.rows[1].status, None);
}

#[test]
fn real_other_widget_header_ends_the_table() {
    let html = "<table><tr><th>Course</th><th>Status</th></tr>\
                <tr><td>MOCK201 Mock Mathematics</td><td>In Process</td></tr>\
                <tr><th>Notice</th><th>Date</th></tr>\
                <tr><td>Holiday</td><td>25-12-2026</td></tr></table>\
                <table><tr><td>stray</td><td>row</td></tr></table>";
    let data = parse_revaluation_details(html, NOW).expect("widget boundary parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK201 Mock Mathematics"));
}

#[test]
fn real_colspan_and_uppercase_markup() {
    // A spanned course column stores its value once, under the
    // first spanned position; tag/attribute case does not matter
    // and a '>' inside a quoted attribute is not a tag end.
    let html = "<TABLE><TR><TH COLSPAN=\"2\">Course</TH><TH>Status</TH></TR>\
                <TR><TD colspan='2' title=\"marks > 40\">MOCK201 Mock Mathematics</TD>\
                <TD>In Process</TD></TR></TABLE>";
    let data = parse_revaluation_details(html, NOW).expect("colspan table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK201 Mock Mathematics"));
    assert_eq!(data.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn real_parser_caps_fail_as_layout_errors_not_panics() {
    // More rows than the page budget allows.
    let rows = "<tr><td>MOCK201 Mock Mathematics</td><td>In Process</td></tr>".repeat(10_001);
    let html = real_table(&["Course", "Status"], &rows);
    assert_layout(parse_revaluation_details(&html, NOW));

    // One oversized cell: truncated text is never stored as printed.
    let huge = "x".repeat(64 * 1024 + 1);
    let html = real_table(
        &["Course", "Status"],
        &format!("<tr><td>{huge}</td><td>In Process</td></tr>"),
    );
    assert_layout(parse_revaluation_details(&html, NOW));

    // Control characters in a cell are drift, not data.
    let html = real_table(
        &["Course", "Status"],
        "<tr><td>Mock\u{1b}[31m</td><td>In Process</td></tr>",
    );
    assert_layout(parse_revaluation_details(&html, NOW));
}

#[test]
fn real_unicode_values_survive_verbatim() {
    let html = real_table(
        &["Course", "Status"],
        "<tr><td>MOCK201 Mock गणित 📌 café</td><td>In Process</td></tr>",
    );
    let data = parse_revaluation_details(&html, NOW).expect("unicode table parses");
    assert_eq!(
        data.rows[0].get("Course"),
        Some("MOCK201 Mock गणित 📌 café")
    );
}
