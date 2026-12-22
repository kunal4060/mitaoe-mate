//! Hostel fees parser contracts: read-only display only, payment
//! never. The `HOSTEL_FEES` page spec is disabled (its only
//! recon-verified source was the excluded Online Payment Hostel menu
//! item; Kunal's no-payment-in-app decision, docs/ERP-DATA-LAYER.md)
//! — these tests pin the retained parser's behaviour and that
//! disabled state, they do not enable anything. Re-enabling needs a
//! verified non-payment read source and Kunal's decision.
//!
//! Fixtures are MOCK (invented values). Amounts are integer paise.

use erp_proto::error::ErpError;
use erp_proto::pagespec::{self, HOSTEL_FEES, Query, Visit};
use erp_proto::parsers::{fees, hostel_fees};
use erp_proto::types::FeeKind;
use serde::Serialize;
use serde::de::DeserializeOwned;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn row(extra: &str) -> String {
    format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Hostel Fee\" data-total-paise=\"6000000\" \
         data-paid-paise=\"4000000\" data-balance-paise=\"2000000\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"2000000\" {extra}></tr>"
    )
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            // Drift in the hostel ledger names hostel_fees, never the
            // academic fees page it shares extraction with.
            assert_eq!(page, "hostel_fees");
            assert!(!detail.is_empty());
        }
        other => panic!("expected UnrecognisedLayout for hostel_fees, got {other:?}"),
    }
}

#[test]
fn parses_as_hostel_ledger_not_academic() {
    let html = row("data-semester=\"Sem 5\"");
    let data = hostel_fees::parse_hostel_fees(&html, NOW).expect("mock hostel row parses");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].category, "Mock Hostel Fee");
    assert_eq!(data.rows[0].semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.balance_paise(), 2_000_000);
    assert!(!data.is_cleared());
    // Same body through the academic parser is a different ledger:
    // the kind stamp is the only difference, and it must differ.
    let academic = fees::parse_fees(&html, NOW).expect("mock academic row parses");
    assert_eq!(academic.kind, FeeKind::Academic);
    assert_eq!(academic.rows, data.rows);
}

#[test]
fn payment_fields_are_never_stored() {
    // Payment-shaped attributes on the row, the instalment and the
    // page: none may reach the payload, its Debug form or its cache
    // JSON. Read-only display only — no gateway, no pay action, no
    // transaction reference, ever.
    let html = format!(
        "{MARKER}<body data-gateway=\"SENTINEL-GATEWAY\" \
         data-pay-now-url=\"https://sentinel.invalid/pay\">\
         <tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Hostel Fee\" data-total-paise=\"100\" \
         data-paid-paise=\"100\" data-balance-paise=\"0\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"0\" data-gateway=\"SENTINEL-GATEWAY\" \
         data-pay-url=\"https://sentinel.invalid/pay\" \
         data-transaction-id=\"SENTINEL-TXN\" data-upi-id=\"sentinel@upi\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\" \
         data-due-date=\"2026-08-01\" data-fine-paise=\"0\" \
         data-payable-paise=\"0\" data-pay-now=\"SENTINEL-PAY-NOW\" \
         data-checkout-token=\"SENTINEL-TOKEN\"></tr></body>"
    );
    let data = hostel_fees::parse_hostel_fees(&html, NOW).expect("row parses, payment dropped");
    assert!(data.is_cleared());
    let json = serde_json::to_string(&data).expect("serializes");
    let debug = format!("{data:?}");
    for sentinel in [
        "SENTINEL",
        "sentinel",
        "gateway",
        "pay_url",
        "pay-now",
        "transaction",
        "upi",
        "checkout",
    ] {
        assert!(
            !json.contains(sentinel),
            "cache JSON leaked {sentinel}: {json}"
        );
        assert!(
            !debug.contains(sentinel),
            "Debug leaked {sentinel}: {debug}"
        );
    }
    // The cache shape is exactly the read-only display fields.
    let value: serde_json::Value = serde_json::from_str(&json).expect("json parses");
    let keys: Vec<&str> = value
        .as_object()
        .expect("object")
        .keys()
        .map(String::as_str)
        .collect();
    // serde_json's default map sorts keys; the set is what matters.
    assert_eq!(keys, ["fetched_at_unix", "installments", "kind", "rows"]);
}

#[test]
fn absent_optional_fields_are_none_never_zero() {
    // No semester on the row; instalment with only a due date.
    let html = format!(
        "{}{MARKER}<tr data-mock-row=\"fee-installment\" \
         data-due-date=\"2027-01-15\"></tr>",
        row("")
    );
    let data = hostel_fees::parse_hostel_fees(&html, NOW).expect("parses");
    assert_eq!(data.rows[0].semester, None);
    let inst = &data.installments[0];
    assert_eq!(inst.label, None);
    assert_eq!(inst.fine_paise, None);
    assert_eq!(inst.payable_paise, None);
    // Unknown payable is not zero: it blocks "cleared" and counts as
    // the next due date, even beside a settled-looking row.
    let settled = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Hostel Fee\" data-total-paise=\"100\" \
         data-paid-paise=\"100\" data-balance-paise=\"0\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"0\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-due-date=\"2027-01-15\"></tr>"
    );
    let data = hostel_fees::parse_hostel_fees(&settled, NOW).expect("parses");
    assert!(!data.is_cleared(), "absent payable must not read cleared");
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
    // Blank is absent too, not an empty-string value.
    let data = hostel_fees::parse_hostel_fees(&row("data-semester=\"  \""), NOW).expect("parses");
    assert_eq!(data.rows[0].semester, None);
}

#[test]
fn empty_payload_is_not_cleared() {
    // Marker-only body: a legitimately empty payload (the cache
    // guard's ExpectedNonEmpty policy refuses to store it over good
    // data), but empty must never read as "fees cleared".
    let data = hostel_fees::parse_hostel_fees(MARKER, NOW).expect("empty parses");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert!(data.rows.is_empty() && data.installments.is_empty());
    assert_eq!(data.balance_paise(), 0);
    assert!(!data.is_cleared(), "empty ledger is unknown, not cleared");
    assert!(HOSTEL_FEES.is_empty(&data));
    // A real zero-balance row is the opposite: cleared, and not
    // empty — the two states must stay distinguishable.
    let zero = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Hostel Fee\" data-total-paise=\"0\" \
         data-paid-paise=\"0\" data-balance-paise=\"0\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"0\"></tr>"
    );
    let data = hostel_fees::parse_hostel_fees(&zero, NOW).expect("zero row parses");
    assert!(data.is_cleared());
    assert!(!HOSTEL_FEES.is_empty(&data));
}

#[test]
fn drift_is_typed_error_never_panic() {
    // No mock marker: not a recognised body at all.
    assert_layout(hostel_fees::parse_hostel_fees("<html></html>", NOW));
    assert_layout(hostel_fees::parse_hostel_fees("", NOW));
    // Required columns missing / blank / non-integer / overflowing.
    for html in [
        format!("{MARKER}<tr data-mock-row=\"fee-row\" data-category=\"Mock Hostel Fee\"></tr>"),
        row("").replace("data-year=\"2026-27\"", "data-year=\"\""),
        row("").replace(
            "data-total-paise=\"6000000\"",
            "data-total-paise=\"60,000\"",
        ),
        row("").replace(
            "data-total-paise=\"6000000\"",
            "data-total-paise=\"99999999999999999999999\"",
        ),
        row("").replace("data-paid-paise=\"4000000\"", "data-paid-paise=\"four\""),
    ] {
        assert_layout(hostel_fees::parse_hostel_fees(&html, NOW));
    }
    // Garbage around a valid marker does not panic.
    for html in [
        format!("{MARKER}\u{0}\u{fffd}<tr data-mock-row="),
        format!("{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\""),
        format!("{MARKER}<<<<>>>>\"\"\""),
    ] {
        drop(hostel_fees::parse_hostel_fees(&html, NOW)); // Ok(empty) or Err, never panic
    }
}

#[test]
fn negative_magnitudes_are_drift_credit_balance_is_not() {
    for (field, value) in [
        ("data-total-paise=\"6000000\"", "data-total-paise=\"-1\""),
        ("data-paid-paise=\"4000000\"", "data-paid-paise=\"-1\""),
        (
            "data-concession-paise=\"0\"",
            "data-concession-paise=\"-1\"",
        ),
        ("data-refund-paise=\"0\"", "data-refund-paise=\"-1\""),
    ] {
        assert_layout(hostel_fees::parse_hostel_fees(
            &row("").replace(field, value),
            NOW,
        ));
    }
    // Negative fine beside zero payable must not read cleared.
    let html = format!(
        "{}{MARKER}<tr data-mock-row=\"fee-installment\" \
         data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
         data-fine-paise=\"-500\" data-payable-paise=\"0\"></tr>",
        row("")
    );
    assert_layout(hostel_fees::parse_hostel_fees(&html, NOW));
    // Blank instalment row is drift, not a schedule line.
    let html = format!(
        "{}{MARKER}<tr data-mock-row=\"fee-installment\"></tr>",
        row("")
    );
    assert_layout(hostel_fees::parse_hostel_fees(&html, NOW));
    // Negative balance/total-due is a credit balance: parses, settled.
    let credit = row("")
        .replace(
            "data-balance-paise=\"2000000\"",
            "data-balance-paise=\"-50\"",
        )
        .replace(
            "data-total-due-paise=\"2000000\"",
            "data-total-due-paise=\"-50\"",
        );
    let data = hostel_fees::parse_hostel_fees(&credit, NOW).expect("credit parses");
    assert!(data.is_cleared());
}

#[test]
fn spec_stays_disabled_and_out_of_registry() {
    // Decision pin (flag-only): no route, no registry entry, builder
    // refuses. Enabling needs a verified non-payment source and
    // Kunal's word — if this test starts failing, that decision was
    // taken somewhere it should not have been.
    assert_eq!(HOSTEL_FEES.name, "hostel_fees");
    let nav = HOSTEL_FEES.nav;
    assert!(nav.menu_section.is_none() && nav.menu_label.is_none());
    assert!(nav.tab_label.is_none() && nav.dashboard_widget.is_none());
    assert!(nav.popup_of.is_none());
    assert!(matches!(
        (HOSTEL_FEES.build_request)(&Query::default()),
        Err(ErpError::ConfigurationError(_))
    ));
    struct Names(Vec<&'static str>);
    impl Visit for Names {
        fn page<T: Serialize + DeserializeOwned + Send + 'static>(
            &mut self,
            spec: &'static pagespec::PageSpec<T>,
        ) {
            self.0.push(spec.name);
        }
    }
    let mut names = Names(Vec::new());
    pagespec::each(&mut names);
    assert!(
        !names.0.contains(&"hostel_fees"),
        "hostel_fees must stay out of the sync registry: {:?}",
        names.0
    );
}
