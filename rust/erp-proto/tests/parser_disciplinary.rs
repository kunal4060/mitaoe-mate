//! Disciplinary parser contracts (disabled page, retained parser).
//!
//! DISABLED page: the real Student Complete Detail tabs captured
//! 22 Dec 2026 (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`, 11 tabs)
//! include no Disciplinary tab and no menu item carries it, so the
//! spec stays disabled/out of the registry (pinned below) and this
//! retained parser must never be wired to a guessed route. Its
//! generic label/value table shape is an uncaptured assumption,
//! not a verified layout; an empty list is legitimate only for
//! that retained-parser contract. These tests pin
//! the distinction that matters for the cache guard: a recognised
//! layout with no rows is `Ok(empty)`, while an unrecognised or
//! drifted body is a typed [`ErpError::UnrecognisedLayout`] naming
//! the page — never a panic, never silent empty, never invented data.
//! All values below are invented MOCK values; no real student data.
//!
//! The assumed layout is a header-anchored HTML table (generic
//! header row, whatever labels print); the mock fixture format is
//! the fallback when a marked body carries no such table. The first
//! tests pin the mock fallback, the `real_*` tests pin that assumed
//! table shape — `real_*` here means real-HTML syntax, not a
//! captured ERP page.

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
fn spec_stays_disabled_and_out_of_registry() {
    // No real tab/menu route exists (see header): enabling needs a
    // captured route and Kunal's decision, never a guessed tab.
    assert_eq!(pagespec::DISCIPLINARY.name, "disciplinary");
    let nav = pagespec::DISCIPLINARY.nav;
    assert!(nav.menu_section.is_none() && nav.menu_label.is_none());
    assert!(nav.tab_label.is_none() && nav.dashboard_widget.is_none());
    assert!(nav.popup_of.is_none());
    assert!(matches!(
        (pagespec::DISCIPLINARY.build_request)(&pagespec::Query::default()),
        Err(ErpError::ConfigurationError(_))
    ));
    assert!(
        !pagespec::names().contains(&"disciplinary"),
        "disciplinary must stay out of the sync registry"
    );
}

#[test]
fn recognised_empty_layout_is_ok_empty_not_failure() {
    // The shipped fixture is the retained parser's empty state.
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

    // Hostile bytes in a value are drift, never stored and never a
    // panic: control characters must not reach the cache.
    let html = body(&row("Remark=Mock\u{0}note\u{1b}[31m;Status=Pending"));
    assert_layout(parse_disciplinary(&html, NOW));
}

#[test]
fn parser_caps_fail_as_layout_errors_not_panics() {
    // Oversized body.
    let huge = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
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

// ---------------------------------------------------------------------------
// Real HTML table shape (generic header anchor, label/value rows)
// ---------------------------------------------------------------------------

fn real_page(table_inner: &str) -> String {
    format!(
        "<html><head><title>Student Complete Detail</title></head><body>\
         <h2>Disciplinary</h2><table class=\"grid\">{table_inner}</table></body></html>"
    )
}

#[test]
fn real_grid_rows_become_label_value_fields_with_status_lifted() {
    let html = real_page(
        "<thead><tr><th>Sr. No.</th><th>Date</th><th>Remark</th><th>Status</th></tr></thead>\
         <tbody>\
         <tr><td>1</td><td>01/11/2026</td><td>Mock late entry</td><td>Pending</td></tr>\
         <tr><td>2</td><td>15/11/2026</td><td>Mock dress-code note</td><td>Closed</td></tr>\
         </tbody>",
    );
    let data = parse_disciplinary(&html, NOW).expect("real grid parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    assert!(!pagespec::DISCIPLINARY.is_empty(&data));
    let first = &data.rows[0];
    assert_eq!(first.fields.len(), 4);
    assert_eq!(first.fields[0].label, "Sr. No.");
    assert_eq!(first.get("Sr. No."), Some("1"));
    assert_eq!(first.get("date"), Some("01/11/2026"));
    assert_eq!(first.get("Remark"), Some("Mock late entry"));
    // Status is lifted out AND stays in fields: nothing is dropped.
    assert_eq!(first.status.as_deref(), Some("Pending"));
    assert_eq!(first.get("Status"), Some("Pending"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Closed"));
}

#[test]
fn real_unverified_columns_are_carried_verbatim_not_invented() {
    // No column name is required: whatever headers print become the
    // labels, numeric-looking values stay text, and without a Status
    // header no status is invented.
    let html = real_page(
        "<tr><th>When</th><th>What Happened</th><th>Fine (Rs.)</th></tr>\
         <tr><td>2026-11-01</td><td>Mock note</td><td>0500.50</td></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("unknown columns parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("When"), Some("2026-11-01"));
    assert_eq!(data.rows[0].get("What Happened"), Some("Mock note"));
    assert_eq!(data.rows[0].get("Fine (Rs.)"), Some("0500.50"));
    assert_eq!(data.rows[0].status, None);
}

#[test]
fn real_empty_grid_and_no_records_row_are_ok_empty() {
    for inner in [
        "<thead><tr><th>Date</th><th>Remark</th><th>Status</th></tr></thead><tbody></tbody>",
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td colspan=\"2\">No records found</td></tr>",
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td>No data available</td><td></td></tr>",
    ] {
        let data = parse_disciplinary(&real_page(inner), NOW).expect("empty grid parses");
        assert!(data.rows.is_empty(), "{inner}");
        assert!(pagespec::DISCIPLINARY.is_empty(&data));
    }
}

#[test]
fn real_page_without_header_table_is_layout_error_never_empty() {
    for html in [
        // Login / error / other-tab shapes: no header anchor.
        "<html><body><h2>Disciplinary</h2><p>Please sign in again.</p></body></html>",
        "<html><body><h2>Disciplinary</h2><p>No records found</p></body></html>",
        // Data cells with no header row cannot be labelled honestly.
        "<table><tr><td>01/11/2026</td><td>Mock note</td></tr></table>",
        // A label/value detail table is not a records grid.
        "<table><tr><th>Name</th><td>Mock Student</td></tr>\
         <tr><th>Branch</th><td>Mock Branch</td></tr></table>",
        // One column is not a header anchor.
        "<table><tr><th>Remark</th></tr><tr><td>Mock note</td></tr></table>",
        // Blank header label: the column cannot be named.
        "<table><tr><th>Date</th><th> </th></tr>\
         <tr><td>01/11/2026</td><td>Mock note</td></tr></table>",
    ] {
        assert_layout(parse_disciplinary(html, NOW));
    }
}

#[test]
fn real_cell_text_is_rendered_text_entities_and_markup_resolved() {
    let html = real_page(
        "<thead><tr><td> Date </td><td>Remark:</td><td>Status:</td></tr></thead>\
         <tr><td>01/11/2026</td>\
             <td><span>Fish &amp; Chips</span><br>second&nbsp;&nbsp;line &#8212; caf&#xE9;</td>\
             <td><a href=\"/mock?a=1&amp;b=2\">Pending</a></td></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("markup cells parse");
    assert_eq!(data.rows.len(), 1);
    // thead td row is a header; trailing label colons are dropped.
    assert_eq!(data.rows[0].get("Date"), Some("01/11/2026"));
    assert_eq!(
        data.rows[0].get("Remark"),
        Some("Fish & Chips second line — café")
    );
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn real_blank_and_conflicting_status_follow_the_mock_rules() {
    let html = real_page(
        "<tr><th>Remark</th><th>Status</th><th>Status</th></tr>\
         <tr><td>Mock one</td><td>Pending</td><td>Closed</td></tr>\
         <tr><td>Mock two</td><td></td><td> </td></tr>\
         <tr><td>Mock three</td><td>Pending</td><td>Pending</td></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("status shapes parse");
    assert_eq!(data.rows.len(), 3);
    // Conflicting duplicate Status headers: withheld, fields kept.
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 3);
    // Blank status cells are absence, carried verbatim.
    assert_eq!(data.rows[1].status, None);
    assert_eq!(data.rows[1].fields[1].value, "");
    // Agreeing duplicates lift cleanly.
    assert_eq!(data.rows[2].status.as_deref(), Some("Pending"));
}

#[test]
fn real_drifted_rows_fail_loudly_never_partially() {
    for inner in [
        // Cell count does not match the header width.
        "<tr><th>Date</th><th>Remark</th><th>Status</th></tr>\
         <tr><td>01/11/2026</td><td>Mock note</td></tr>",
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td>01/11/2026</td><td>Mock note</td><td>Extra</td></tr>",
        // Spanned data cell cannot be mapped to one header.
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td colspan=\"2\">Mock note</td></tr>",
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td rowspan=\"2\">01/11/2026</td><td>Mock note</td></tr>",
        // Blank row is drift, not an empty record.
        "<tr><th>Date</th><th>Remark</th></tr><tr><td></td><td> </td></tr>",
        // "No records" alongside a real row is drift.
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td colspan=\"2\">No records found</td></tr>\
         <tr><td>01/11/2026</td><td>Mock note</td></tr>",
        // One good row does not rescue a drifted one after it.
        "<tr><th>Date</th><th>Remark</th></tr>\
         <tr><td>01/11/2026</td><td>Mock note</td></tr>\
         <tr><td>02/11/2026</td></tr>",
    ] {
        assert_layout(parse_disciplinary(&real_page(inner), NOW));
    }
}

#[test]
fn real_layout_tables_scripts_and_comments_do_not_invent_records() {
    let html = "<html><body>\
         <table><tr><td>Menu</td><td>Home</td></tr></table>\
         <!-- <table><tr><th>Remark</th><th>Status</th></tr>\
              <tr><td>Fake</td><td>Fake</td></tr></table> -->\
         <script>var s = '<table><tr><th>Remark</th><th>Status</th></tr>';</script>\
         <h2>Disciplinary</h2>\
         <table><tr><th>Remark</th><th>Status</th></tr>\
         <tr><td>Mock real row</td><td>Pending</td></tr>\
         <tfoot><tr><td colspan=\"2\">Page 1 of 1</td></tr></tfoot></table>\
         </body></html>"
        .to_string();
    let data = parse_disciplinary(&html, NOW).expect("real grid among layout parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Remark"), Some("Mock real row"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn real_anchored_grid_wins_and_ambiguous_grids_fail() {
    // Two header grids: the one anchored to the tab is the record
    // grid, the other (e.g. a summary grid) is not guessed at.
    let html = "<html><body>\
        <table><tr><th>Subject</th><th>Marks</th></tr>\
        <tr><td>Mock Subject</td><td>40</td></tr></table>\
        <table id=\"disciplinaryGrid\"><tr><th>Remark</th><th>Status</th></tr>\
        <tr><td>Mock note</td><td>Pending</td></tr></table>\
        </body></html>";
    let data = parse_disciplinary(html, NOW).expect("anchored grid parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Remark"), Some("Mock note"));

    // Caption and title-row anchors work the same way.
    for anchored in [
        "<table><caption>Disciplinary Records</caption>\
         <tr><th>Remark</th><th>Status</th></tr>\
         <tr><td>Mock note</td><td>Pending</td></tr></table>",
        "<table><tr><td colspan=\"2\">Disciplinary Records</td></tr>\
         <tr><th>Remark</th><th>Status</th></tr>\
         <tr><td>Mock note</td><td>Pending</td></tr></table>",
    ] {
        let html = format!(
            "<table><tr><th>Subject</th><th>Marks</th></tr>\
             <tr><td>Mock Subject</td><td>40</td></tr></table>{anchored}"
        );
        let data = parse_disciplinary(&html, NOW).expect("caption/title anchored parses");
        assert_eq!(data.rows[0].get("Remark"), Some("Mock note"));
    }

    // Two unanchored grids with no tab landmark: ambiguous, loud.
    let html = "<html><body>\
        <table><tr><th>Subject</th><th>Marks</th></tr>\
        <tr><td>Mock Subject</td><td>40</td></tr></table>\
        <table><tr><th>Remark</th><th>Status</th></tr>\
        <tr><td>Mock note</td><td>Pending</td></tr></table>\
        </body></html>";
    assert_layout(parse_disciplinary(html, NOW));

    // With the tab label as landmark, the first grid after it is
    // the tab content.
    let html = "<html><body>\
        <table><tr><th>Subject</th><th>Marks</th></tr>\
        <tr><td>Mock Subject</td><td>40</td></tr></table>\
        <div>Disciplinary</div>\
        <table><tr><th>Remark</th><th>Status</th></tr>\
        <tr><td>Mock note</td><td>Pending</td></tr></table>\
        </body></html>";
    let data = parse_disciplinary(html, NOW).expect("landmark grid parses");
    assert_eq!(data.rows[0].get("Remark"), Some("Mock note"));
}

#[test]
fn real_nested_layout_table_and_implicit_closes_parse() {
    // Grid nested in a layout table; td/tr left implicitly closed,
    // uppercase tags, unquoted and single-quoted attributes, and a
    // '>' inside a quoted attribute value.
    let html = "<TABLE><TR><TD>\
        <TABLE data-note='marks > 40'><TR><TH>Remark<TH>Status\
        <TR><TD>Mock note<TD>Pending\
        <TR><TD>Mock other<TD>Closed</TABLE>\
        </TD></TR></TABLE>";
    let data = parse_disciplinary(html, NOW).expect("nested grid parses");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].get("Remark"), Some("Mock note"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Closed"));
}

#[test]
fn real_truncated_body_is_drift_not_a_partial_grid() {
    for html in [
        "<table><tr><th>Remark</th><th>Status</th></tr><tr><td>Mock",
        "<table><tr><th>Remark</th><th>Status</th></tr><!-- cut off",
        "<table><tr><th>Remark</th><th>Status</th></tr><script>var x = 1;",
        "<table><tr><th>Remark</th><th>Status</th></tr><tr><td title=\"Mock>note</td></tr></table>",
    ] {
        // The first shape is implicitly closed at EOF (HTML
        // semantics) but its row is short of the header width, so
        // it is drift either way; the rest are cut mid-markup.
        assert_layout(parse_disciplinary(html, NOW));
    }
}

#[test]
fn real_caps_fail_as_layout_errors_not_panics() {
    // Oversized body without the mock marker.
    let huge = format!("<table>{}</table>", "x".repeat(16 * 1024 * 1024));
    assert_layout(parse_disciplinary(&huge, NOW));

    // More data rows than the page budget allows.
    let many = real_page(&format!(
        "<tr><th>Remark</th><th>Status</th></tr>{}",
        "<tr><td>Mock note</td><td>Pending</td></tr>".repeat(10_001)
    ));
    assert_layout(parse_disciplinary(&many, NOW));

    // More header columns than the per-row cap allows.
    let headers = (0..257)
        .map(|i| format!("<th>F{i}</th>"))
        .collect::<String>();
    let cells = "<td>v</td>".repeat(257);
    let wide = real_page(&format!("<tr>{headers}</tr><tr>{cells}</tr>"));
    assert_layout(parse_disciplinary(&wide, NOW));
}

#[test]
fn real_grid_takes_precedence_over_marker_text_in_a_remark() {
    // The mock marker appearing as page text must not blank a real
    // grid through the fixture fallback.
    let html = real_page(
        "<tr><th>Remark</th><th>Status</th></tr>\
         <tr><td>MOCK FIXTURE</td><td>Pending</td></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("real grid wins over marker text");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Remark"), Some("MOCK FIXTURE"));
}

#[test]
fn real_unicode_values_survive_verbatim_without_panic() {
    let html = real_page(
        "<tr><th>Remark</th><th>Status</th></tr>\
         <tr><td>Mock नोट 📌 café</td><td>Pending</td></tr>",
    );
    let data = parse_disciplinary(&html, NOW).expect("unicode grid parses");
    assert_eq!(data.rows[0].get("Remark"), Some("Mock नोट 📌 café"));
}
