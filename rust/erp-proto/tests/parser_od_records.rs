//! OD records parser contract tests (Academic → OD Apply, read side
//! only; applying for OD is a write and never happens here). Recon
//! verified an application form plus a record table with status;
//! columns beyond status are unverified, so every typed column is
//! optional and further columns ride in `extra`. These tests pin:
//! verbatim values, absent/blank = `None` (never invented),
//! legitimately-empty vs unrecognised-layout, blank-row drift, and
//! panic-free handling of hostile/truncated bodies.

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
