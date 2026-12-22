//! Disciplinary tab parser contracts.
//!
//! Recon (21 Dec 2026, `docs/ERP-DATA-LAYER.md`) verified the tab
//! exists; its columns are unverified, so rows are generic
//! label/value pairs and an empty list is legitimate. These tests pin
//! the distinction that matters for the cache guard: a recognised
//! layout with no rows is `Ok(empty)`, while an unrecognised or
//! drifted body is a typed [`ErpError::UnrecognisedLayout`] naming
//! the page — never a panic, never silent empty, never invented data.
//! All values below are invented MOCK values; no real student data.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::disciplinary::{self, parse_disciplinary};
use erp_proto::types::DisciplinaryData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn body(rows: &str) -> String {
    format!("{MARKER}<html><body><table>{rows}</table></body></html>")
}

fn row(fields: &str) -> String {
    format!(r#"<tr data-mock-row="disciplinary-row" data-fields="{fields}"></tr>"#)
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "disciplinary", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for disciplinary, got {other:?}"),
    }
}

#[test]
fn page_name_and_fetched_at_pass_through_verbatim() {
    assert_eq!(disciplinary::PAGE, "disciplinary");
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_disciplinary(MARKER, stamp).expect("marker-only body parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

#[test]
fn recognised_empty_layout_is_ok_empty_not_failure() {
    // The shipped fixture is the empty state: tab exists, no records.
    let data = parse_disciplinary(include_str!("../fixtures/disciplinary.html"), NOW)
        .expect("empty disciplinary fixture parses");
    assert!(data.rows.is_empty());
    assert!(pagespec::DISCIPLINARY.is_empty(&data));

    // Marker with an empty table, and marker alone, are the same
    // legitimate empty — the cache guard decides whether storing it
    // over good data is allowed, the parser must not error.
    for html in [MARKER.to_string(), body("")] {
        let data = parse_disciplinary(&html, NOW).expect("recognised empty parses");
        assert!(data.rows.is_empty());
        assert_eq!(data.fetched_at_unix, NOW);
    }
}

#[test]
fn unrecognised_layout_is_typed_error_never_empty() {
    // Empty-vs-failure: without the recognised marker every body —
    // including an empty one and one carrying row-shaped markup —
    // is drift, not a clean disciplinary record.
    for html in [
        "",
        "   \n\t ",
        "<html><body>real ERP page?</body></html>",
        "<!-- mock fixture --><table></table>", // marker is case-sensitive
        r#"<tr data-mock-row="disciplinary-row" data-fields="Status=Pending"></tr>"#,
    ] {
        assert_layout(parse_disciplinary(html, NOW));
    }
}

#[test]
fn rows_keep_order_fields_and_lifted_status() {
    let html = body(&format!(
        "{}{}",
        row("Date=2026-11-01;Remark=Mock late entry;Status=Pending"),
        row("Date=2026-11-15;Remark=Mock dress-code note;Status=Closed"),
    ));
    let data = parse_disciplinary(&html, NOW).expect("two rows parse");
    assert_eq!(data.rows.len(), 2);
    assert!(!pagespec::DISCIPLINARY.is_empty(&data));

    let first = &data.rows[0];
    assert_eq!(first.status.as_deref(), Some("Pending"));
    // Status is lifted out AND stays in fields: nothing is dropped.
    assert_eq!(first.fields.len(), 3);
    assert_eq!(first.get("date"), Some("2026-11-01"));
    assert_eq!(first.get("REMARK"), Some("Mock late entry"));
    assert_eq!(first.get("Status"), Some("Pending"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Closed"));
    assert_eq!(data.rows[1].get("Remark"), Some("Mock dress-code note"));
}

#[test]
fn absent_or_blank_status_is_none_never_invented() {
    // No Status field at all.
    let data = parse_disciplinary(&body(&row("Remark=Mock note only")), NOW)
        .expect("row without status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);

    // Blank Status beside a real field: the blank pair is carried
    // verbatim, but it is absence, not a status value.
    let data = parse_disciplinary(&body(&row("Status= ;Remark=Mock note")), NOW)
        .expect("row with blank status parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(data.rows[0].fields[0].value, "");

    // A stray data-status attribute is not a column: columns are
    // unverified, so only data-fields may supply a status.
    let html = body(
        r#"<tr data-mock-row="disciplinary-row" data-status="Approved" data-fine="500" data-fields="Remark=Mock note"></tr>"#,
    );
    let data = parse_disciplinary(&html, NOW).expect("row with stray attrs parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 1);
    assert_eq!(data.rows[0].get("Fine"), None);
}

#[test]
fn conflicting_status_is_withheld_agreeing_status_is_lifted() {
    // Conflicting duplicates are ambiguous: never first-wins, both
    // fields stay visible in the row.
    let data = parse_disciplinary(
        &body(&row("Status=Pending;Remark=Mock note;status=Closed")),
        NOW,
    )
    .expect("conflicting status row parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Status"), None);
    assert_eq!(data.rows[0].fields.len(), 3);

    // Agreeing duplicates (label case / padding aside) lift cleanly.
    let data = parse_disciplinary(&body(&row("Status= Pending ;STATUS=Pending")), NOW)
        .expect("agreeing status row parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
    assert_eq!(data.rows[0].get("status"), Some("Pending"));
}

#[test]
fn blank_or_missing_field_rows_are_drift_not_empty_records() {
    // A row tag with no data is a drifted layout, distinct from a
    // page with no rows: it must fail loudly, not render a blank
    // card or count as a non-empty parse.
    for html in [
        body(r#"<tr data-mock-row="disciplinary-row"></tr>"#),
        body(r#"<tr data-mock-row="disciplinary-row" data-fields></tr>"#),
        body(&row("")),
        body(&row("   ")),
        body(&row(";;;")),
        body(&row("Status=;Remark=  ")),
        // One good row does not rescue a blank one after it.
        body(&format!(
            "{}{}",
            row("Remark=Mock note"),
            row("Status=;Remark=")
        )),
    ] {
        assert_layout(parse_disciplinary(&html, NOW));
    }
}

#[test]
fn malformed_generic_fields_fail_loudly_never_partially() {
    for fields in [
        "Remark without equals",
        "=orphan value",
        "Remark=Mock note;trailing junk",
        // A ';' inside a value cannot be represented in the mock
        // encoding; that is loud drift, never silent truncation.
        "Remark=late; again",
    ] {
        assert_layout(parse_disciplinary(&body(&row(fields)), NOW));
    }

    // '=' inside a value is data, kept whole (split on first '=').
    let data = parse_disciplinary(&body(&row("Remark=grade=a;Status=Pending")), NOW)
        .expect("value containing '=' parses");
    assert_eq!(data.rows[0].get("Remark"), Some("grade=a"));
}

#[test]
fn numeric_looking_values_stay_verbatim_no_coercion() {
    // Columns are unverified: the parser must not parse, normalise
    // or invent numbers (no paise conversion, no float rounding).
    // Strict-number rules apply to typed columns; here verbatim
    // text is the only honest output.
    let data = parse_disciplinary(
        &body(&row(
            "Fine=0500;Count=+5;Ratio=1e3;Amount=1,000.50;Delta=-0;Percent=85%",
        )),
        NOW,
    )
    .expect("numeric-looking fields parse");
    let row = &data.rows[0];
    assert_eq!(row.get("Fine"), Some("0500"));
    assert_eq!(row.get("Count"), Some("+5"));
    assert_eq!(row.get("Ratio"), Some("1e3"));
    assert_eq!(row.get("Amount"), Some("1,000.50"));
    assert_eq!(row.get("Delta"), Some("-0"));
    assert_eq!(row.get("Percent"), Some("85%"));
    assert_eq!(row.status, None);
}

#[test]
fn labels_and_values_are_trimmed_internal_spacing_kept() {
    let data = parse_disciplinary(
        &body(&row(
            "  Remark  =  Mock  double  space  ; Status = Pending ",
        )),
        NOW,
    )
    .expect("padded fields parse");
    assert_eq!(data.rows[0].fields[0].label, "Remark");
    assert_eq!(data.rows[0].get("Remark"), Some("Mock  double  space"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn other_row_kinds_and_fake_rows_do_not_invent_records() {
    // Rows of other pages' kinds are not disciplinary records.
    let html = body(
        r#"<tr data-mock-row="feedback-row" data-fields="Status=Submitted"></tr>
           <tr data-mock-row="Disciplinary-Row" data-fields="Status=Pending"></tr>"#,
    );
    let data = parse_disciplinary(&html, NOW).expect("foreign rows parse as empty");
    assert!(data.rows.is_empty());

    // Row-shaped text in comments, scripts and plain text is text.
    let html = format!(
        "{MARKER}<!-- <tr data-mock-row=\"disciplinary-row\" data-fields=\"Status=Fake\"> -->\
         <script>var s = '<tr data-mock-row=\"disciplinary-row\" data-fields=\"Status=Fake\">';</script>\
         <p>data-mock-row=\"disciplinary-row\"</p>{}",
        row("Remark=Mock real row;Status=Pending")
    );
    let data = parse_disciplinary(&html, NOW).expect("fake rows ignored");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Remark"), Some("Mock real row"));
}

#[test]
fn attribute_names_case_insensitive_and_entities_decoded() {
    // HTML attribute names are case-insensitive; the row kind value
    // is case-sensitive data (covered above).
    let html = body(
        r#"<tr DATA-MOCK-ROW="disciplinary-row" DATA-FIELDS="Remark=Fish &amp; Chips;Status=Pending"></tr>"#,
    );
    let data = parse_disciplinary(&html, NOW).expect("uppercase attrs parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Remark"), Some("Fish & Chips"));

    // Single-quoted values and a '>' inside a quoted value.
    let html = body(
        "<tr data-mock-row=\"disciplinary-row\" data-fields='Remark=marks > 40;Status=Pending'></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("single-quoted fields parse");
    assert_eq!(data.rows[0].get("Remark"), Some("marks > 40"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn duplicate_attributes_and_unterminated_tags_are_drift() {
    for html in [
        // Duplicate data-fields: ambiguous, never first-wins.
        body(
            r#"<tr data-mock-row="disciplinary-row" data-fields="Remark=One" data-fields="Remark=Two"></tr>"#,
        ),
        body(
            r#"<tr data-mock-row="disciplinary-row" data-fields="Remark=One" DATA-FIELDS="Remark=Two"></tr>"#,
        ),
        // Unterminated tag / quote: truncated body, not a partial row.
        format!("{MARKER}<tr data-mock-row=\"disciplinary-row\" data-fields=\"Remark=Mock\""),
        format!("{MARKER}<tr data-mock-row=\"disciplinary-row\" data-fields=\"Remark=Mock>"),
    ] {
        assert_layout(parse_disciplinary(&html, NOW));
    }
}

#[test]
fn unicode_values_survive_verbatim_without_panic() {
    let data = parse_disciplinary(&body(&row("Remark=Mock नोट 📌 café;Status=Pending")), NOW)
        .expect("unicode fields parse");
    assert_eq!(data.rows[0].get("Remark"), Some("Mock नोट 📌 café"));

    // Hostile bytes in a value must never panic the parser.
    let html = body(&row("Remark=Mock\u{0}note\u{1b}[31m;Status=Pending"));
    drop(parse_disciplinary(&html, NOW));
}

#[test]
fn parser_caps_fail_as_layout_errors_not_panics() {
    // Oversized body.
    let huge = format!("{MARKER}{}", "x".repeat(4 * 1024 * 1024));
    assert_layout(parse_disciplinary(&huge, NOW));

    // More rows than the page budget allows.
    let many = body(&row("Remark=Mock note").repeat(10_001));
    assert_layout(parse_disciplinary(&many, NOW));

    // More generic fields in one row than the per-row cap allows.
    let fields = (0..257)
        .map(|i| format!("F{i}=v"))
        .collect::<Vec<_>>()
        .join(";");
    assert_layout(parse_disciplinary(&body(&row(&fields)), NOW));
}

#[test]
fn parsed_payload_round_trips_and_status_is_recomputed() {
    let data = parse_disciplinary(&body(&row("Remark=Mock note;Status=Pending")), NOW)
        .expect("row parses");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: DisciplinaryData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);

    // A hand-edited cache claiming a different status is corrected
    // from the row's own fields on the way back in.
    let forged = r#"{"rows":[{"fields":[
        {"label":"Remark","value":"Mock note"},
        {"label":"Status","value":"Pending"}],
        "status":"Approved"}],"fetched_at_unix":1}"#;
    let back: DisciplinaryData = serde_json::from_str(forged).expect("forged cache reads");
    assert_eq!(back.rows[0].status.as_deref(), Some("Pending"));
}
