//! OD records parser contract tests (Academic > Attendance
//! Management, read side only; applying for OD is a write and never
//! happens here — no submit, no payment). Real check (22 Dec 2026):
//! that menu is only the OD Apply form, so a form-only page is
//! recognised and legitimately empty, while a printed record table
//! is read header-anchored on its Status column. Columns beyond
//! status are unverified, so every typed column is optional and
//! further columns ride in `extra`. These tests pin: the real-shape
//! table and form, verbatim values, absent/blank = `None` (never
//! invented), legitimately-empty vs unrecognised-layout (an
//! almost-anchoring header is drift, never empty), blank-row drift
//! on the mock path, the mock fallback, and panic-free handling of
//! hostile/truncated bodies. All values are invented.

use erp_proto::error::ErpError;
use erp_proto::parsers::od_records::{self, parse_od_records};
use erp_proto::types::OdRecordsData;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(rows: &str) -> String {
    format!("{MARKER}<html><body><table>{rows}</table></body></html>")
}

fn assert_layout_error(html: &str) {
    match parse_od_records(html, NOW) {
        Err(ErpError::UnrecognisedLayout { page, .. }) => assert_eq!(page, "od_records"),
        other => panic!("expected od_records layout error, got {other:?}"),
    }
}

#[test]
fn fixture_records_parse_verbatim() {
    let data = parse_od_records(include_str!("../fixtures/od_records.html"), NOW)
        .expect("mock OD records parse");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.records.len(), 2);

    let first = &data.records[0];
    assert_eq!(first.id.as_deref(), Some("MOCK-OD-1"));
    assert_eq!(first.from_date.as_deref(), Some("2026-12-05"));
    assert_eq!(first.to_date.as_deref(), Some("2026-12-05"));
    assert_eq!(first.reason.as_deref(), Some("Mock event"));
    assert_eq!(first.status.as_deref(), Some("Approved"));
    assert_eq!(first.extra.len(), 1);
    assert_eq!(first.extra[0].label, "Applied On");
    assert_eq!(first.extra[0].value, "2026-12-01");

    let second = &data.records[1];
    assert_eq!(second.id.as_deref(), Some("MOCK-OD-2"));
    assert_eq!(second.from_date.as_deref(), Some("2026-12-15"));
    assert_eq!(second.to_date.as_deref(), Some("2026-12-16"));
    assert_eq!(second.reason.as_deref(), Some("Mock workshop"));
    assert_eq!(second.status.as_deref(), Some("Pending"));
    assert!(second.extra.is_empty());
}

#[test]
fn page_name_matches_pagespec_contract() {
    assert_eq!(od_records::PAGE, "od_records");
}

#[test]
fn recognised_page_with_no_rows_is_legitimately_empty() {
    // Never applied for OD: an empty record table is a real answer,
    // not a failure.
    let data = parse_od_records(&page(""), NOW).expect("empty OD page parses");
    assert!(data.records.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn unrecognised_layout_is_failure_not_empty() {
    // No mock marker: a real/drifted/login body must fail loudly,
    // never parse as "no OD records".
    for html in [
        "",
        "<html><body><form>Username Password Captcha Login</form></body></html>",
        "<html><body>Session expired. Please login again.</body></html>",
        "<tr data-mock-row=\"od-record\" data-status=\"Approved\"></tr>",
    ] {
        assert_layout_error(html);
    }
}

#[test]
fn absent_columns_are_none_never_invented() {
    // Only status is recon-verified; a status-only row is a record
    // whose other columns are absent, not defaulted.
    let data = parse_od_records(
        &page("<tr data-mock-row=\"od-record\" data-status=\"Pending\"></tr>"),
        NOW,
    )
    .expect("status-only record parses");
    assert_eq!(data.records.len(), 1);
    let record = &data.records[0];
    assert_eq!(record.id, None);
    assert_eq!(record.from_date, None);
    assert_eq!(record.to_date, None);
    assert_eq!(record.reason, None);
    assert_eq!(record.status.as_deref(), Some("Pending"));
    assert!(record.extra.is_empty());
}

#[test]
fn blank_and_padded_columns_normalise_to_none_or_trimmed() {
    let data = parse_od_records(
        &page(
            "<tr data-mock-row=\"od-record\" data-id=\"  \" data-from-date=\"\" \
             data-reason=\"  Mock fest  \" data-status=\" Approved \"></tr>",
        ),
        NOW,
    )
    .expect("padded record parses");
    let record = &data.records[0];
    assert_eq!(record.id, None);
    assert_eq!(record.from_date, None);
    assert_eq!(record.reason.as_deref(), Some("Mock fest"));
    assert_eq!(record.status.as_deref(), Some("Approved"));
}

#[test]
fn blank_row_is_drift_not_a_record() {
    for rows in [
        "<tr data-mock-row=\"od-record\"></tr>",
        "<tr data-mock-row=\"od-record\" data-status=\"  \" data-reason=\"\"></tr>",
        "<tr data-mock-row=\"od-record\" data-fields=\"Applied On=;Remarks=  \"></tr>",
        // One blank row poisons the page even beside a real record:
        // silently dropping it would hide layout drift.
        "<tr data-mock-row=\"od-record\" data-status=\"Approved\"></tr>\
         <tr data-mock-row=\"od-record\"></tr>",
    ] {
        assert_layout_error(&page(rows));
    }
}

#[test]
fn extra_only_row_is_a_record_with_typed_columns_none() {
    let data = parse_od_records(
        &page("<tr data-mock-row=\"od-record\" data-fields=\"Applied On=2026-12-01\"></tr>"),
        NOW,
    )
    .expect("extra-only record parses");
    let record = &data.records[0];
    assert_eq!(record.status, None);
    assert_eq!(record.extra.len(), 1);
    assert_eq!(record.extra[0].value, "2026-12-01");
}

#[test]
fn malformed_extra_is_drift_never_silently_dropped() {
    // A generic field without '=' is the only copy of an unverified
    // column; dropping it would lose data quietly.
    assert_layout_error(&page(
        "<tr data-mock-row=\"od-record\" data-status=\"Pending\" \
         data-fields=\"Applied On 2026-12-01\"></tr>",
    ));
    assert_layout_error(&page(
        "<tr data-mock-row=\"od-record\" data-status=\"Pending\" \
         data-fields=\"=2026-12-01\"></tr>",
    ));
}

#[test]
fn status_and_dates_stay_verbatim() {
    // Status is not coerced to an enum and a non-ISO date is kept as
    // raw ERP text (docs convention), never rejected or rewritten.
    let data = parse_od_records(
        &page(
            "<tr data-mock-row=\"od-record\" data-from-date=\"05/12/2026\" \
             data-status=\"Forwarded to HOD\" data-reason=\"Fest &amp; workshop\"></tr>",
        ),
        NOW,
    )
    .expect("verbatim record parses");
    let record = &data.records[0];
    assert_eq!(record.from_date.as_deref(), Some("05/12/2026"));
    assert_eq!(record.status.as_deref(), Some("Forwarded to HOD"));
    assert_eq!(record.reason.as_deref(), Some("Fest & workshop"));
}

#[test]
fn rows_keep_page_order_and_other_row_kinds_are_ignored() {
    let data = parse_od_records(
        &page(
            "<tr data-mock-row=\"notice\" data-status=\"Fake\"></tr>\
             <tr data-mock-row=\"od-record\" data-id=\"MOCK-OD-9\" data-status=\"Pending\"></tr>\
             <tr data-mock-row=\"od-record\" data-id=\"MOCK-OD-3\" data-status=\"Approved\"></tr>",
        ),
        NOW,
    )
    .expect("ordered records parse");
    let ids: Vec<Option<&str>> = data.records.iter().map(|r| r.id.as_deref()).collect();
    assert_eq!(ids, [Some("MOCK-OD-9"), Some("MOCK-OD-3")]);
}

#[test]
fn hostile_and_truncated_bodies_are_typed_never_a_panic() {
    for html in [
        // Unterminated tag / unterminated quoted value.
        "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" data-status=\"Pending\"",
        "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" data-status=\"Pending>",
        // Duplicate attribute: ambiguous, never first-wins.
        "<!-- MOCK FIXTURE --><tr data-mock-row=\"od-record\" \
         data-status=\"Pending\" data-status=\"Approved\"></tr>",
    ] {
        assert_layout_error(html);
    }

    // Every truncation of the fixture: Ok or typed Err, never panic.
    let fixture = include_str!("../fixtures/od_records.html");
    for end in 0..=fixture.len() {
        if fixture.is_char_boundary(end) {
            drop(parse_od_records(&fixture[..end], NOW));
        }
    }
    // Unicode/control noise around a real row still parses the row.
    let data = parse_od_records(
        &page("<tr data-mock-row=\"od-record\" data-status=\"Pending \u{202e}\"></tr>"),
        NOW,
    )
    .expect("unicode status parses");
    assert_eq!(data.records.len(), 1);
}

#[test]
fn records_round_trip_through_json() {
    let data = parse_od_records(include_str!("../fixtures/od_records.html"), NOW)
        .expect("mock OD records parse");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: OdRecordsData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}

// ---------------------------------------------------------------------------
// Real-shape pages (no mock marker): header-anchored record table and
// the form-only OD Apply page. Invented values throughout.
// ---------------------------------------------------------------------------

/// Real-shape OD page: apply form above a record table with a serial
/// column, an Applied On column (unverified: `extra`) and an Action
/// column that must be dropped unread.
const REAL_PAGE: &str = r#"<html><body>
<nav>Academic &gt; Attendance Management</nav>
<h3>OD Apply</h3>
<form method="post" action="/od/apply">
<label>From Date</label><input type="date" name="from">
<label>To Date</label><input type="date" name="to">
<label>Reason</label><textarea name="reason"></textarea>
<button type="submit">Submit</button>
</form>
<table class="table table-bordered">
<thead>
<tr><th colspan="7">OD Records</th></tr>
<tr><th>Sr. No.</th><th>From Date</th><th>To Date</th><th>Reason</th>
<th>Status</th><th>Applied On</th><th>Action</th></tr>
</thead>
<tbody>
<tr><td>1</td><td>05-12-2026</td><td>05-12-2026</td>
<td>Mock event &amp; fest</td><td>Approved</td><td>01-12-2026</td>
<td><a href="/od/view/1">View</a></td></tr>
<tr><td>2</td><td>15/12/2026</td><td>16/12/2026</td>
<td>Mock workshop</td><td>Forwarded to HOD</td><td>10/12/2026</td>
<td><button>Cancel</button></td></tr>
</tbody></table>
</body></html>"#;

/// The verified real page on its own: the OD Apply form, laid out as
/// a label/input table, with no record table printed.
const FORM_ONLY_PAGE: &str = r#"<html><body>
<nav>Academic &gt; Attendance Management</nav>
<h3>OD Apply</h3>
<form method="post" action="/od/apply">
<table>
<tr><td>From Date</td><td><input type="date" name="from"></td>
<td>To Date</td><td><input type="date" name="to"></td></tr>
<tr><td>Reason</td><td colspan="3"><textarea name="reason"></textarea></td></tr>
</table>
<button type="submit">Submit</button>
</form>
</body></html>"#;

#[test]
fn real_table_parses_by_header_anchor() {
    let data = parse_od_records(REAL_PAGE, NOW).expect("real-shape OD table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.records.len(), 2);

    let first = &data.records[0];
    assert_eq!(
        first.id, None,
        "no id column printed: absent, not the serial"
    );
    assert_eq!(first.from_date.as_deref(), Some("2026-12-05"));
    assert_eq!(first.to_date.as_deref(), Some("2026-12-05"));
    assert_eq!(first.reason.as_deref(), Some("Mock event & fest"));
    assert_eq!(first.status.as_deref(), Some("Approved"));
    assert_eq!(
        first.extra.len(),
        1,
        "serial/action dropped, Applied On kept"
    );
    assert_eq!(first.extra[0].label, "Applied On");
    assert_eq!(first.extra[0].value, "01-12-2026", "extra stays verbatim");

    let second = &data.records[1];
    assert_eq!(second.from_date.as_deref(), Some("2026-12-15"));
    assert_eq!(second.to_date.as_deref(), Some("2026-12-16"));
    assert_eq!(second.status.as_deref(), Some("Forwarded to HOD"));

    // Read-only surface: no action link/button text is ever stored,
    // and the cache JSON carries exactly the record fields.
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(!json.contains("/od/view"), "action link leaked: {json}");
    assert!(!json.contains("Cancel"), "action button leaked: {json}");
    let value: serde_json::Value = serde_json::from_str(&json).expect("json");
    let mut keys: Vec<&str> = value["records"][0]
        .as_object()
        .expect("record object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        ["extra", "from_date", "id", "reason", "status", "to_date"]
    );
}

#[test]
fn column_order_and_extra_columns_do_not_matter() {
    // Shuffled columns, synonym headers, an unverified Department
    // column, blank/dash cells: header names fix the mapping and
    // absent values stay `None`, never invented.
    let page = r#"<table><tr>
      <th>Approval Status</th><th>Department</th><th>Remarks</th>
      <th>Application No</th><th>To Date</th><th>From Date</th></tr>
      <tr><td>Pending</td><td>Mock Dept</td><td>-</td>
      <td>OD-100</td><td></td><td>2026-12-20</td></tr>
      </table>"#;
    let data = parse_od_records(page, NOW).expect("shuffled columns parse");
    assert_eq!(data.records.len(), 1);
    let record = &data.records[0];
    assert_eq!(record.id.as_deref(), Some("OD-100"));
    assert_eq!(record.from_date.as_deref(), Some("2026-12-20"));
    assert_eq!(record.to_date, None, "blank cell is absent");
    assert_eq!(record.reason, None, "dash cell is absent");
    assert_eq!(record.status.as_deref(), Some("Pending"));
    assert_eq!(record.extra.len(), 1);
    assert_eq!(record.extra[0].label, "Department");
    assert_eq!(record.extra[0].value, "Mock Dept");
}

#[test]
fn form_only_page_is_legitimately_empty() {
    // Academic > Attendance Management is only the OD Apply form:
    // recognised, no records printed, never submitted from here.
    let data = parse_od_records(FORM_ONLY_PAGE, NOW).expect("form-only page parses");
    assert!(data.records.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);

    // Start/End/Purpose label synonyms are the same form.
    let variant = r#"<html><body><h3>On Duty Apply</h3>
      <form><label>Start Date</label><input type="date">
      <label>End Date</label><input type="date">
      <label>Purpose</label><input type="text">
      <button type="submit">Apply</button></form></body></html>"#;
    let data = parse_od_records(variant, NOW).expect("synonym form parses");
    assert!(data.records.is_empty());
}

#[test]
fn header_only_table_and_no_records_row_are_empty() {
    let page = r#"<table>
      <tr><th>Sr. No.</th><th>From Date</th><th>To Date</th>
      <th>Reason</th><th>Status</th></tr>
      <tr><td colspan="5">No records found</td></tr>
      <tr><td></td><td></td><td></td><td></td><td></td></tr>
      </table>"#;
    let data = parse_od_records(page, NOW).expect("empty record table parses");
    assert!(data.records.is_empty());
}

#[test]
fn unanchored_header_is_drift_never_empty_via_the_form() {
    // A header-like grid that almost anchors may be printing records
    // under a drifted header; the form signature must not read the
    // page as "no records" and silently lose them.
    for grid in [
        // Status with no OD-context column.
        "<table><tr><th>Sr. No.</th><th>Status</th></tr>\
         <tr><td>1</td><td>Approved</td></tr></table>",
        // From/To/Reason with no Status column.
        "<table><tr><th>From Date</th><th>To Date</th><th>Reason</th></tr>\
         <tr><td>05-12-2026</td><td>05-12-2026</td><td>Mock</td></tr></table>",
    ] {
        assert_layout_error(&format!("{FORM_ONLY_PAGE}{grid}"));
        assert_layout_error(grid);
    }
}

#[test]
fn no_anchor_and_no_form_signature_is_drift() {
    for html in [
        // Another page that merely links to OD Apply in the menu,
        // with an unrelated search form: not the OD page.
        "<html><body><nav>Academic OD Apply</nav>\
         <form><label>Search</label><input type=\"text\"></form></body></html>",
        // OD-titled form missing the Reason field: not recognised.
        "<html><body><h3>OD Apply</h3><form>\
         <label>From Date</label><input type=\"date\">\
         <label>To Date</label><input type=\"date\">\
         <button type=\"submit\">Submit</button></form></body></html>",
        // Login page wearing OD words: password/captcha never match.
        "<html><body><h3>OD Apply</h3><form>\
         <label>From Date To Date Reason</label>\
         <input type=\"password\"><label>Captcha</label></form></body></html>",
        "<html><body>Session expired. Please login again.</body></html>",
    ] {
        assert_layout_error(html);
    }
}

#[test]
fn unrelated_tables_and_furniture_rows_are_not_records() {
    let page = format!(
        r#"<table><tr><th>Notice</th><th>Date</th></tr>
           <tr><td>Mock notice</td><td>01-12-2026</td></tr></table>
           {REAL_PAGE}
           <table><tr><td>1</td><td>05-12-2026</td><td>05-12-2026</td>
           <td>Not a record</td><td>Approved</td><td>01-12-2026</td>
           <td>View</td></tr></table>"#
    );
    let data = parse_od_records(&page, NOW).expect("page parses");
    assert_eq!(data.records.len(), 2, "only the anchored table's rows");

    // Serial/action-only and blank rows inside the anchored table
    // are furniture; a repeated header re-anchors, not a record.
    let page = r#"<table>
      <tr><th>Sr. No.</th><th>Reason</th><th>Status</th><th>Action</th></tr>
      <tr><td>1</td><td></td><td></td><td>View</td></tr>
      <tr><th>Sr. No.</th><th>Reason</th><th>Status</th><th>Action</th></tr>
      <tr><td>2</td><td>Mock fest</td><td>Pending</td><td>View</td></tr>
      </table>"#;
    let data = parse_od_records(page, NOW).expect("furniture rows parse");
    assert_eq!(data.records.len(), 1);
    assert_eq!(data.records[0].reason.as_deref(), Some("Mock fest"));
    assert_eq!(data.records[0].status.as_deref(), Some("Pending"));
}

#[test]
fn short_or_surplus_real_row_is_drift() {
    // Column drift must fail loudly, never shift a value into the
    // wrong typed column or drop a printed cell silently.
    for row in [
        "<tr><td>1</td><td>05-12-2026</td><td>Approved</td></tr>",
        "<tr><td>1</td><td>05-12-2026</td><td>05-12-2026</td>\
         <td>Mock</td><td>Approved</td><td>Surplus</td></tr>",
    ] {
        let page = format!(
            "<table><tr><th>Sr. No.</th><th>From Date</th><th>To Date</th>\
             <th>Reason</th><th>Status</th></tr>{row}</table>"
        );
        assert_layout_error(&page);
    }
}

#[test]
fn real_dates_normalise_and_unparseable_stays_verbatim() {
    let page = r#"<table>
      <tr><th>From Date</th><th>To Date</th><th>Status</th></tr>
      <tr><td>5/12/2026</td><td>2026-12-06</td><td>Approved</td></tr>
      <tr><td>Dec 5</td><td>-</td><td>Pending</td></tr>
      </table>"#;
    let data = parse_od_records(page, NOW).expect("dates parse");
    assert_eq!(data.records.len(), 2);
    assert_eq!(data.records[0].from_date.as_deref(), Some("2026-12-05"));
    assert_eq!(data.records[0].to_date.as_deref(), Some("2026-12-06"));
    assert_eq!(
        data.records[1].from_date.as_deref(),
        Some("Dec 5"),
        "unparseable date is raw ERP text, never rejected or rewritten"
    );
    assert_eq!(data.records[1].to_date, None);
}

#[test]
fn hostile_real_bodies_are_typed_never_a_panic() {
    // Every truncation of the real-shape page: Ok or typed Err.
    for end in 0..=REAL_PAGE.len() {
        if REAL_PAGE.is_char_boundary(end) {
            drop(parse_od_records(&REAL_PAGE[..end], NOW));
        }
    }
    // A fake record table inside a script is not page content: the
    // form-only page still reads empty, the script row never lands.
    let page = format!(
        "{FORM_ONLY_PAGE}<script>var x = '<table><tr><th>Reason</th>\
         <th>Status</th></tr><tr><td>Fake</td><td>Approved</td></tr></table>';</script>"
    );
    let data = parse_od_records(&page, NOW).expect("script table ignored");
    assert!(data.records.is_empty());
    // Row flood is refused, not materialised.
    let mut flood = String::from("<table><tr><th>Reason</th><th>Status</th></tr>");
    for _ in 0..10_001 {
        flood.push_str("<tr><td>Mock</td><td>Pending</td></tr>");
    }
    flood.push_str("</table>");
    assert_layout_error(&flood);
}
