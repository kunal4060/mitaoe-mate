//! Grievance Redressal history parser tests (Administration menu, read
//! side only; filing a grievance is a write and is never parsed or
//! submitted here).
//!
//! The Administration > Grievance Redressal > Transaction menu
//! exists (22 Dec 2026 capture) but no history table shape was
//! captured: the generic header anchor below is an assumption,
//! exact columns beyond status unverified, so rows are generic
//! label/value pairs
//! with `Status` lifted out. These tests pin that contract on both
//! extraction paths: the real HTML table anchored on its header text
//! (status column + a grievance-ish companion; every printed column
//! kept verbatim, in printed order) and the MOCK fixture fallback
//! when no anchored header exists. Absent/blank/conflicting status
//! is `None` (never invented), an empty history on a recognised page
//! is legitimate, and an unrecognised layout or a blank/malformed
//! row is a loud layout error — never a silent empty, never a panic.
//! Fixture values are invented data.

use erp_proto::error::ErpError;
use erp_proto::parsers::grievance_history::{self, parse_grievance_history};
use erp_proto::types::GrievanceData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

fn page(rows: &str) -> String {
    format!("<!-- MOCK FIXTURE --><html><body><table>{rows}</table></body></html>")
}

fn row(fields: &str) -> String {
    format!("<tr data-mock-row=\"grievance-row\" data-fields=\"{fields}\"></tr>")
}

fn layout_page(html: &str) -> String {
    match parse_grievance_history(html, NOW) {
        Err(ErpError::UnrecognisedLayout { page, .. }) => page,
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }
}

#[test]
fn fixture_parses_generic_rows_with_status_lifted() {
    assert_eq!(grievance_history::PAGE, "grievance_history");
    let data = parse_grievance_history(include_str!("../fixtures/grievance_history.html"), NOW)
        .expect("mock grievance history parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.history.len(), 1);
    let first = &data.history[0];
    assert_eq!(first.status.as_deref(), Some("Resolved"));
    // Every field stays verbatim, status included; nothing invented,
    // nothing dropped.
    assert_eq!(first.fields.len(), 3);
    assert_eq!(first.get("Subject"), Some("Mock grievance"));
    assert_eq!(first.get("Submitted On"), Some("2026-11-01"));
    assert_eq!(first.get("Status"), Some("Resolved"));
    assert!(!first.is_empty());
}

#[test]
fn multiple_rows_keep_order_and_unknown_fields() {
    let html = page(&format!(
        "{}{}",
        row("Subject=First;Status=Pending;Category=Hostel;Ref No=G-1"),
        row("Subject=Second;Status=Resolved;Remarks=Done = closed"),
    ));
    let data = parse_grievance_history(&html, NOW).expect("two rows parse");
    assert_eq!(data.history.len(), 2);
    assert_eq!(data.history[0].get("Subject"), Some("First"));
    assert_eq!(data.history[0].status.as_deref(), Some("Pending"));
    // Columns recon never verified ride along verbatim.
    assert_eq!(data.history[0].get("Category"), Some("Hostel"));
    assert_eq!(data.history[0].get("Ref No"), Some("G-1"));
    assert_eq!(data.history[1].get("Subject"), Some("Second"));
    assert_eq!(data.history[1].status.as_deref(), Some("Resolved"));
    // A value may itself contain '='; only the first one splits.
    assert_eq!(data.history[1].get("Remarks"), Some("Done = closed"));
}

#[test]
fn absent_or_blank_status_is_none_never_invented() {
    let html = page(&format!(
        "{}{}",
        row("Subject=No status column"),
        row("Subject=Blank status;Status=  "),
    ));
    let data = parse_grievance_history(&html, NOW).expect("rows without status parse");
    assert_eq!(data.history.len(), 2);
    assert_eq!(data.history[0].status, None);
    assert_eq!(data.history[0].get("Subject"), Some("No status column"));
    assert_eq!(data.history[1].status, None);
    assert_eq!(data.history[1].get("Subject"), Some("Blank status"));
}

#[test]
fn duplicate_status_agreeing_lifts_conflicting_withholds() {
    let html = page(&format!(
        "{}{}",
        row("Subject=A;Status=Pending;Status= Pending "),
        row("Subject=B;Status=Pending;Status=Resolved"),
    ));
    let data = parse_grievance_history(&html, NOW).expect("duplicate-status rows parse");
    assert_eq!(data.history[0].status.as_deref(), Some("Pending"));
    // Conflicting duplicates are ambiguous: withhold, never first-wins,
    // but keep both fields verbatim.
    assert_eq!(data.history[1].status, None);
    assert_eq!(data.history[1].fields.len(), 3);
    assert_eq!(data.history[1].get("Subject"), Some("B"));
}

#[test]
fn status_label_match_is_case_and_padding_insensitive() {
    let html = page(&row(" Subject = Padded ; status = In Process "));
    let data = parse_grievance_history(&html, NOW).expect("padded row parses");
    assert_eq!(data.history[0].status.as_deref(), Some("In Process"));
    assert_eq!(data.history[0].get("subject"), Some("Padded"));
}

#[test]
fn empty_history_on_recognised_page_is_legitimate() {
    // Form only, nothing filed yet: empty list, not an error, and the
    // fetch stamp still rides along.
    for html in [page(""), page("<form><input name=\"subject\"></form>")] {
        let data = parse_grievance_history(&html, NOW).expect("empty history parses");
        assert!(data.history.is_empty());
        assert_eq!(data.fetched_at_unix, NOW);
    }
}

#[test]
fn unrecognised_layout_is_error_never_empty() {
    // No mock marker: a real/drifted ERP page must fail loudly, even
    // when it carries row-shaped markup, and name this page.
    for html in [
        "",
        "<html><body>Grievance Redressal</body></html>",
        "<tr data-mock-row=\"grievance-row\" data-fields=\"Status=Resolved\"></tr>",
    ] {
        assert_eq!(layout_page(html), "grievance_history", "html: {html}");
    }
}

#[test]
fn fieldless_or_blank_row_is_drift_not_an_empty_record() {
    for rows in [
        "<tr data-mock-row=\"grievance-row\"></tr>".to_string(),
        row(""),
        row("Subject=;Status=  "),
        row(" ; ; "),
    ] {
        assert_eq!(
            layout_page(&page(&rows)),
            "grievance_history",
            "rows: {rows}"
        );
    }
    // One real value among blanks is a record; blanks ride along.
    let data = parse_grievance_history(&page(&row("Subject=Real;Status=")), NOW)
        .expect("row with one real field parses");
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].status, None);
}

#[test]
fn malformed_generic_field_is_drift() {
    for fields in ["Subject", "Subject=Ok;Status", "=Resolved", "Subject=Ok;=x"] {
        assert_eq!(
            layout_page(&page(&row(fields))),
            "grievance_history",
            "fields: {fields}"
        );
    }
}

#[test]
fn only_grievance_rows_are_history() {
    // Other pages' row kinds on the same body must not leak in.
    let html = page(&format!(
        "<tr data-mock-row=\"feedback-row\" data-fields=\"Status=Submitted\"></tr>{}\
         <tr data-mock-row=\"disciplinary-row\" data-fields=\"Status=Open\"></tr>",
        row("Subject=Mine;Status=Pending"),
    ));
    let data = parse_grievance_history(&html, NOW).expect("mixed-kind page parses");
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].get("Subject"), Some("Mine"));

    // A page with only other kinds is an empty history, not an error.
    let html = page("<tr data-mock-row=\"feedback-row\" data-fields=\"Status=Submitted\"></tr>");
    let data = parse_grievance_history(&html, NOW).expect("no grievance rows parses empty");
    assert!(data.history.is_empty());
}

#[test]
fn rows_in_comments_or_scripts_are_not_invented() {
    let html = page(
        "<!-- <tr data-mock-row=\"grievance-row\" data-fields=\"Status=Fake\"> -->\
         <script>var r = '<tr data-mock-row=\"grievance-row\" data-fields=\"Status=Fake\">';</script>",
    );
    let data = parse_grievance_history(&html, NOW).expect("comment/script page parses");
    assert!(data.history.is_empty());
}

#[test]
fn entities_in_field_values_are_decoded_once() {
    let html = page(&row(
        "Subject=Fees &amp; hostel &lt;urgent&gt;;Status=Pending",
    ));
    let data = parse_grievance_history(&html, NOW).expect("entity row parses");
    assert_eq!(
        data.history[0].get("Subject"),
        Some("Fees & hostel <urgent>")
    );
    assert_eq!(data.history[0].status.as_deref(), Some("Pending"));
}

#[test]
fn duplicate_or_unterminated_row_markup_is_drift() {
    for rows in [
        // Same attribute twice: ambiguous, never first-wins.
        "<tr data-mock-row=\"grievance-row\" data-fields=\"Status=A\" data-fields=\"Status=B\"></tr>",
        // Truncated tag / unterminated quoted value: no partial row.
        // (Raw bodies, no wrapper: a following `</table>` would close
        // the truncated tag and make it well-formed again.)
        "<tr data-mock-row=\"grievance-row\" data-fields=\"Status=Pending\"",
        "<tr data-mock-row=\"grievance-row\" data-fields=\"Status=Pending>",
    ] {
        let html = format!("<!-- MOCK FIXTURE -->{rows}");
        assert_eq!(layout_page(&html), "grievance_history", "rows: {rows}");
    }
}

#[test]
fn fetched_at_is_passed_through_verbatim() {
    let html = page(&row("Status=Pending"));
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_grievance_history(&html, stamp).expect("row parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

#[test]
fn oversized_body_is_layout_error_not_a_panic() {
    // Past the shared 16 MiB parser cap (= transport page cap).
    let mut html = page(&row("Status=Pending"));
    html.push_str(&"x".repeat(16 * 1024 * 1024));
    assert_eq!(layout_page(&html), "grievance_history");
}

#[test]
fn cache_round_trip_recomputes_status_from_fields() {
    let data =
        parse_grievance_history(&page(&row("Subject=A;Status=Pending")), NOW).expect("row parses");
    let json = serde_json::to_string(&data).expect("serialises");
    let back: GrievanceData = serde_json::from_str(&json).expect("deserialises");
    assert_eq!(back, data);

    // A hand-edited cache claiming a different lifted status must not
    // win over the row's own fields.
    let tampered = json.replace("\"status\":\"Pending\"", "\"status\":\"Resolved\"");
    assert_ne!(tampered, json, "tamper actually changed the JSON");
    let back: GrievanceData = serde_json::from_str(&tampered).expect("tampered deserialises");
    assert_eq!(back.history[0].status.as_deref(), Some("Pending"));
}

// ---- Real HTML table (generic header anchor) ----

fn real_page(table_inner: &str) -> String {
    format!("<html><body><h2>Grievance Redressal</h2><table>{table_inner}</table></body></html>")
}

#[test]
fn real_table_parses_generic_rows_with_status_lifted() {
    let html = real_page(
        "<thead><tr><th>Sr. No.</th><th>Subject</th><th>Category</th>\
         <th>Submitted On</th><th>Status</th><th>Remarks</th></tr></thead><tbody>\
         <tr><td>1</td><td>Hostel water</td><td>Hostel</td><td>01-Nov-2026</td>\
         <td>Resolved</td><td>Fixed</td></tr>\
         <tr><td>2</td><td>Lab PC</td><td>Academics</td><td>05-Nov-2026</td>\
         <td>Pending</td><td></td></tr></tbody>",
    );
    let data = parse_grievance_history(&html, NOW).expect("real table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.history.len(), 2);
    let first = &data.history[0];
    assert_eq!(first.status.as_deref(), Some("Resolved"));
    // Every printed column stays verbatim, in printed order, status
    // included; nothing invented, nothing dropped.
    assert_eq!(first.fields.len(), 6);
    assert_eq!(first.fields[0].label, "Sr. No.");
    assert_eq!(first.get("Sr. No."), Some("1"));
    assert_eq!(first.get("Subject"), Some("Hostel water"));
    assert_eq!(first.get("Category"), Some("Hostel"));
    assert_eq!(first.get("Submitted On"), Some("01-Nov-2026"));
    assert_eq!(first.get("Status"), Some("Resolved"));
    assert_eq!(first.get("Remarks"), Some("Fixed"));
    assert_eq!(data.history[1].status.as_deref(), Some("Pending"));
    assert_eq!(data.history[1].get("Remarks"), None);
    assert!(!data.history[1].is_empty());
}

#[test]
fn real_table_anchors_on_header_text_not_layout_or_order() {
    // Shuffled columns, a <td> header row (no <th>), an unverified
    // extra column, the "Grievance Status" spelling, nested markup,
    // entities and padding: the anchor is header text alone.
    let html = "<div class=\"grid\"><table class=\"table\">\
        <tr><td> Action </td><td>Grievance Status</td><td>Subject</td><td>Ward No</td></tr>\
        <tr><td><a href=\"#\">View</a></td><td><span>In&nbsp;Process</span></td>\
        <td>Fees &amp; hostel<br>block &lt;B&gt;</td><td> 7 </td></tr></table></div>";
    let data = parse_grievance_history(html, NOW).expect("shuffled real table parses");
    assert_eq!(data.history.len(), 1);
    let first = &data.history[0];
    // Status label canonicalised so the lift sees any spelling.
    assert_eq!(first.status.as_deref(), Some("In Process"));
    assert_eq!(first.get("Status"), Some("In Process"));
    assert_eq!(first.get("Subject"), Some("Fees & hostel block <B>"));
    assert_eq!(first.get("Action"), Some("View"));
    assert_eq!(first.get("Ward No"), Some("7"));
    assert_eq!(first.fields.len(), 4);
}

#[test]
fn real_table_tags_and_headers_are_case_insensitive() {
    let html = "<TABLE><TR><TH>SUBJECT</TH><TH>status</TH></TR>\
                <TR><TD>Mess food</TD><TD>Open</TD></TR></TABLE>";
    let data = parse_grievance_history(html, NOW).expect("uppercase table parses");
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].get("subject"), Some("Mess food"));
    assert_eq!(data.history[0].status.as_deref(), Some("Open"));
}

#[test]
fn real_empty_history_is_legitimate() {
    // Header only, and header + the spanning empty-grid row: form
    // only, nothing filed yet — empty list, not an error.
    for inner in [
        "<tr><th>Subject</th><th>Status</th></tr>",
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td colspan=\"2\">No records found</td></tr>",
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td colspan=\"2\">No grievance history available</td></tr>",
    ] {
        let data =
            parse_grievance_history(&real_page(inner), NOW).expect("empty real history parses");
        assert!(data.history.is_empty(), "inner: {inner}");
        assert_eq!(data.fetched_at_unix, NOW);
    }
}

#[test]
fn real_table_without_anchor_is_error_never_empty() {
    // No status column, a status column with no grievance-ish
    // companion, and a form-only page: none anchors the history
    // table, and without the mock marker each fails loudly.
    for html in [
        real_page(
            "<tr><th>Subject</th><th>Submitted On</th></tr>\
             <tr><td>A</td><td>01-Nov-2026</td></tr>",
        ),
        real_page(
            "<tr><th>Status</th><th>Count</th></tr>\
             <tr><td>Pending</td><td>3</td></tr>",
        ),
        "<html><body><form><input name=\"subject\">\
         <select name=\"category\"><option>Hostel</option></select></form></body></html>"
            .to_string(),
    ] {
        assert_eq!(layout_page(&html), "grievance_history", "html: {html}");
    }
}

#[test]
fn real_blank_or_conflicting_status_is_none_never_invented() {
    let html = real_page(
        "<tr><th>Subject</th><th>Status</th><th>Status</th></tr>\
         <tr><td>Blank</td><td></td><td>  </td></tr>\
         <tr><td>Conflict</td><td>Pending</td><td>Resolved</td></tr>\
         <tr><td>Agree</td><td>Pending</td><td>Pending</td></tr>",
    );
    let data = parse_grievance_history(&html, NOW).expect("status variants parse");
    assert_eq!(data.history.len(), 3);
    assert_eq!(data.history[0].status, None);
    assert_eq!(data.history[0].get("Subject"), Some("Blank"));
    // Conflicting duplicate status columns: withheld, never
    // first-wins, both fields kept verbatim.
    assert_eq!(data.history[1].status, None);
    assert_eq!(data.history[1].fields.len(), 3);
    assert_eq!(data.history[2].status.as_deref(), Some("Pending"));
}

#[test]
fn real_malformed_rows_are_drift_not_partial_history() {
    for inner in [
        // Every value blank: a blank card, not a record.
        "<tr><th>Subject</th><th>Status</th></tr><tr><td></td><td> </td></tr>",
        // A non-blank cell past the header's width has no label.
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>A</td><td>Pending</td><td>orphan</td></tr>",
        // A spanning message that is not the empty-grid row.
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td colspan=\"2\">Session expired, login again</td></tr>",
        // One good row does not rescue a blank one after it.
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>A</td><td>Pending</td></tr><tr><td></td><td></td></tr>",
    ] {
        assert_eq!(
            layout_page(&real_page(inner)),
            "grievance_history",
            "inner: {inner}"
        );
    }
    // An oversized cell is refused, never stored truncated.
    let big = "x".repeat(64 * 1024 + 1);
    let html = real_page(&format!(
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>{big}</td><td>Pending</td></tr>"
    ));
    assert_eq!(layout_page(&html), "grievance_history");
}

#[test]
fn real_short_row_pads_and_blank_header_column_is_skipped() {
    // Trailing columns printed nothing (row shorter than header)
    // pad blank; a blank header cell keeps its position but
    // contributes no field, so later columns stay aligned.
    let html = real_page(
        "<tr><th>Subject</th><th></th><th>Status</th><th>Remarks</th></tr>\
         <tr><td>A</td><td>View</td><td>Pending</td></tr>",
    );
    let data = parse_grievance_history(&html, NOW).expect("short row parses");
    assert_eq!(data.history.len(), 1);
    let first = &data.history[0];
    assert_eq!(first.fields.len(), 3);
    assert_eq!(first.get("Subject"), Some("A"));
    assert_eq!(first.status.as_deref(), Some("Pending"));
    assert_eq!(first.get("Remarks"), None);
}

#[test]
fn real_table_wins_over_mock_and_drift_never_falls_back() {
    // Both shapes on one body: the anchored real table is the
    // history; mock rows do not leak in beside it.
    let html = format!(
        "<!-- MOCK FIXTURE -->{}{}",
        row("Subject=Mock;Status=Resolved"),
        real_page(
            "<tr><th>Subject</th><th>Status</th></tr>\
             <tr><td>Real</td><td>Pending</td></tr>"
        )
    );
    let data = parse_grievance_history(&html, NOW).expect("real+mock page parses");
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].get("Subject"), Some("Real"));

    // A malformed anchored table fails loudly instead of silently
    // falling back to the mock rows on the same body.
    let html = format!(
        "<!-- MOCK FIXTURE -->{}{}",
        row("Subject=Mock;Status=Resolved"),
        real_page(
            "<tr><th>Subject</th><th>Status</th></tr>\
             <tr><td></td><td></td></tr>"
        )
    );
    assert_eq!(layout_page(&html), "grievance_history");
}

#[test]
fn real_other_tables_and_fake_markup_do_not_leak() {
    // A form-layout table before, a second anchored table after the
    // history table ends, and commented/scripted fake tables: only
    // the first anchored table's rows are history.
    let html = format!(
        "<table><tr><td>Subject</td><td><input name=\"subject\"></td></tr></table>\
         <!-- <table><tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>Fake</td><td>Resolved</td></tr></table> -->\
         <script>var t = '<table><tr><th>Subject</th><th>Status</th></tr>';</script>{}\
         <table><tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>Later widget</td><td>Open</td></tr></table>",
        real_page(
            "<tr><th>Subject</th><th>Status</th></tr>\
             <tr><td>Mine</td><td>Pending</td></tr>"
        )
    );
    let data = parse_grievance_history(&html, NOW).expect("mixed page parses");
    assert_eq!(data.history.len(), 1);
    assert_eq!(data.history[0].get("Subject"), Some("Mine"));
}

#[test]
fn real_repeated_header_skipped_and_other_header_ends_table() {
    let html = real_page(
        "<tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>A</td><td>Pending</td></tr>\
         <tr><th>Subject</th><th>Status</th></tr>\
         <tr><td>B</td><td>Resolved</td></tr>\
         <tr><th>Notice</th><th>Date</th></tr>\
         <tr><td>Not history</td><td>01-Nov-2026</td></tr>",
    );
    let data = parse_grievance_history(&html, NOW).expect("repeated-header table parses");
    assert_eq!(data.history.len(), 2);
    assert_eq!(data.history[0].get("Subject"), Some("A"));
    assert_eq!(data.history[1].get("Subject"), Some("B"));
    assert_eq!(data.history[1].status.as_deref(), Some("Resolved"));
}
