//! Revaluation Details tab parser contracts.
//!
//! Recon (21 Dec 2026, `docs/ERP-DATA-LAYER.md`) verified the tab
//! exists under Student Complete Detail; the Examination →
//! Revaluation Form menu item is the write side and is never parsed,
//! applied or submitted here. Columns are unverified, so rows are
//! generic label/value pairs with `Status` lifted only when present
//! and unambiguous, and an empty list (nothing applied for) is
//! legitimate. These tests pin the distinction that matters for the
//! cache guard: a recognised layout with no rows is `Ok(empty)`,
//! while an unrecognised or drifted body is a typed
//! [`ErpError::UnrecognisedLayout`] naming the page — never a panic,
//! never silent empty, never invented data, and never a payment or
//! apply field. All values below are invented MOCK values; no real
//! student data.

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

    // Hostile bytes in a value must never panic the parser.
    let html = body(&row("Course=Mock\u{0}note\u{1b}[31m;Status=In Process"));
    drop(parse_revaluation_details(&html, NOW));
}

#[test]
fn parser_caps_fail_as_layout_errors_not_panics() {
    // Oversized body.
    let huge = format!("{MARKER}{}", "x".repeat(4 * 1024 * 1024));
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
