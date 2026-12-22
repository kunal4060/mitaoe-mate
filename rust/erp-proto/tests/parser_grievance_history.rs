//! Grievance Redressal history parser tests (Administration menu, read
//! side only; filing a grievance is a write and is never parsed or
//! submitted here).
//!
//! Recon (docs/ERP-DATA-LAYER.md): form+history exist, exact columns
//! beyond status unverified, so rows are generic label/value pairs
//! with `Status` lifted out. These tests pin that contract: absent
//! status is `None` (never invented), an empty history on a
//! recognised page is legitimate, and an unrecognised layout or a
//! blank/malformed row is a loud layout error — never a silent empty,
//! never a panic. Fixture values are invented mock data.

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
    // One byte past the shared 4 MiB parser cap.
    let mut html = page(&row("Status=Pending"));
    html.push_str(&"x".repeat(4 * 1024 * 1024));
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
