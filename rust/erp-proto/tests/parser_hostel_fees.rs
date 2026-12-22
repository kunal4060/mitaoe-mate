//! Hostel fees parser contracts: read-only display only, payment
//! never. The `HOSTEL_FEES` page spec is disabled (its only
//! recon-verified source was the excluded Online Payment Hostel menu
//! item; Kunal's no-payment-in-app decision, docs/ERP-DATA-LAYER.md)
//! — these tests pin the retained parser's behaviour and that
//! disabled state, they do not enable anything. Re-enabling needs a
//! verified non-payment read source and Kunal's decision.
//!
//! Real-shape tests use the header-anchored table shape verified for
//! the academic Fees Details tab (Applied / Paid / Excess /
//! Outstanding Amount) with invented hostel values — no non-payment
//! hostel source is verified, so the shape stays an assumption (see
//! the parser docs). The mock fixture format remains a fallback and
//! is pinned below too. Amounts are integer paise; no real student
//! data anywhere here.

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
         data-category=\"Mock Hostel Fee\" data-applied-paise=\"6000000\" \
         data-paid-paise=\"4000000\" data-outstanding-paise=\"2000000\" \
         data-excess-paise=\"0\" {extra}></tr>"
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
    assert_eq!(data.outstanding_paise(), 2_000_000);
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
         data-category=\"Mock Hostel Fee\" data-applied-paise=\"100\" \
         data-paid-paise=\"100\" data-outstanding-paise=\"0\" \
         data-excess-paise=\"0\" data-gateway=\"SENTINEL-GATEWAY\" \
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
         data-category=\"Mock Hostel Fee\" data-applied-paise=\"100\" \
         data-paid-paise=\"100\" data-outstanding-paise=\"0\" \
         data-excess-paise=\"0\"></tr>\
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
    assert_eq!(data.outstanding_paise(), 0);
    assert!(!data.is_cleared(), "empty ledger is unknown, not cleared");
    assert!(HOSTEL_FEES.is_empty(&data));
    // A real zero-balance row is the opposite: cleared, and not
    // empty — the two states must stay distinguishable.
    let zero = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Hostel Fee\" data-applied-paise=\"0\" \
         data-paid-paise=\"0\" data-outstanding-paise=\"0\" \
         data-excess-paise=\"0\"></tr>"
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
            "data-applied-paise=\"6000000\"",
            "data-applied-paise=\"60,000\"",
        ),
        row("").replace(
            "data-applied-paise=\"6000000\"",
            "data-applied-paise=\"99999999999999999999999\"",
        ),
        row("").replace("data-paid-paise=\"4000000\"", "data-paid-paise=\"four\""),
    ] {
        assert_layout(hostel_fees::parse_hostel_fees(&html, NOW));
    }
    // Garbage around a valid marker does not panic, and each shape's
    // verdict is pinned: stray text/symbols are the recognised empty
    // payload, but an unterminated fee-row tag is drift — accepting
    // it as empty would silently drop a printed ledger row.
    for html in [
        format!("{MARKER}\u{0}\u{fffd}<tr data-mock-row="),
        format!("{MARKER}<<<<>>>>\"\"\""),
    ] {
        let data = hostel_fees::parse_hostel_fees(&html, NOW).expect("garbage parses empty");
        assert!(data.rows.is_empty() && data.installments.is_empty());
        assert!(!data.is_cleared());
    }
    assert_layout(hostel_fees::parse_hostel_fees(
        &format!("{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\""),
        NOW,
    ));
}

#[test]
fn negative_amount_columns_are_drift_excess_is_the_credit_column() {
    for (field, value) in [
        (
            "data-applied-paise=\"6000000\"",
            "data-applied-paise=\"-1\"",
        ),
        ("data-paid-paise=\"4000000\"", "data-paid-paise=\"-1\""),
        ("data-excess-paise=\"0\"", "data-excess-paise=\"-1\""),
        (
            "data-outstanding-paise=\"2000000\"",
            "data-outstanding-paise=\"-50\"",
        ),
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
    // Overpayment prints in Excess with Outstanding 0: parses, settled.
    let credit = row("")
        .replace(
            "data-outstanding-paise=\"2000000\"",
            "data-outstanding-paise=\"0\"",
        )
        .replace("data-excess-paise=\"0\"", "data-excess-paise=\"50\"");
    let data = hostel_fees::parse_hostel_fees(&credit, NOW).expect("excess parses");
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

// ---------------------------------------------------------------------------
// Real-table shape (header-anchored; mock above is fallback only).
// ---------------------------------------------------------------------------

/// Real-shape hostel ledger table: title row, Sr. No. column, the
/// four amount columns, a Pay column that must be dropped unread.
/// Invented values; no mock marker, so only the header anchor can
/// parse this.
const REAL_PAGE: &str = r#"<html><body>
<div class="tab-pane" id="hostel-fees"><h4>Hostel Fees Details</h4>
<table class="table table-bordered">
<thead>
<tr><th colspan="9">Hostel Fees Details</th></tr>
<tr><th>Sr. No.</th><th>Academic Year</th><th>Semester</th><th>Fee Category</th>
<th>Applied Amount</th><th>Paid Amount</th><th>Excess Amount</th>
<th>Outstanding Amount</th><th>Pay Now</th></tr>
</thead>
<tbody>
<tr><td>1</td><td>2026-27</td><td>Sem 5</td><td>Hostel Fee</td>
<td>60,000.00</td><td>40,000.00</td><td>0.00</td><td>20,000.00</td>
<td><a href="https://sentinel.invalid/pay">Pay</a></td></tr>
<tr><td>2</td><td>2026-27</td><td>Sem 5</td><td>Hostel Deposit</td>
<td>5,000.50</td><td>6,000.50</td><td>1,000.00</td><td>0</td><td></td></tr>
</tbody></table></div>
</body></html>"#;

#[test]
fn real_table_parses_by_header_anchor_as_hostel_in_exact_paise() {
    let data = hostel_fees::parse_hostel_fees(REAL_PAGE, NOW).expect("real-shape table parses");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    let row = &data.rows[0];
    assert_eq!(row.year, "2026-27");
    assert_eq!(row.semester.as_deref(), Some("Sem 5"));
    assert_eq!(row.category, "Hostel Fee");
    assert_eq!(row.applied_paise, 6_000_000);
    assert_eq!(row.paid_paise, 4_000_000);
    assert_eq!(row.excess_paise, 0);
    assert_eq!(row.outstanding_paise, 2_000_000);
    // Overpayment sits in Excess; Outstanding stays 0, never negative.
    assert_eq!(data.rows[1].applied_paise, 500_050);
    assert_eq!(data.rows[1].excess_paise, 100_000);
    assert_eq!(data.rows[1].outstanding_paise, 0);
    assert_eq!(data.outstanding_paise(), 2_000_000);
    assert!(!data.is_cleared());
    assert!(data.installments.is_empty());
    // The Pay column is dropped unread: no sentinel in cache or Debug.
    let json = serde_json::to_string(&data).expect("cache JSON");
    assert!(!json.contains("sentinel"), "payment link leaked: {json}");
    assert!(!format!("{data:?}").contains("sentinel"));
    // Same real body through the academic parser is the other ledger:
    // identical rows, different kind stamp.
    let academic = fees::parse_fees(REAL_PAGE, NOW).expect("academic parse of same table");
    assert_eq!(academic.kind, FeeKind::Academic);
    assert_eq!(academic.rows, data.rows);
}

#[test]
fn real_column_order_and_extra_columns_do_not_matter() {
    // Amount columns shuffled, `&nbsp;` in a header, rupee prints and
    // the ERP's zero spellings: header names fix the mapping.
    let page = r#"<table><tr>
      <th>Outstanding&nbsp;Amount</th><th>Particulars</th><th>Excess Amount</th>
      <th>Paid Amount</th><th>Applied Amount</th><th>Pay Now</th></tr>
      <tr><td>20,000.25</td><td>Hostel Fee</td><td>Nil</td><td>₹39,999.75</td>
      <td>Rs. 60,000</td>
      <td><a href="https://sentinel.invalid/checkout">Pay</a></td></tr>
      </table>"#;
    let data = hostel_fees::parse_hostel_fees(page, NOW).expect("shuffled columns parse");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert_eq!(data.rows.len(), 1);
    let row = &data.rows[0];
    assert_eq!(row.category, "Hostel Fee");
    assert_eq!(row.applied_paise, 6_000_000);
    assert_eq!(row.paid_paise, 3_999_975);
    assert_eq!(row.excess_paise, 0, "Nil is the ERP's zero");
    assert_eq!(row.outstanding_paise, 2_000_025);
    assert_eq!(row.year, "", "no year column/cell: empty, not invented");
    assert_eq!(row.semester, None);
    assert!(!data.is_cleared());
    let json = serde_json::to_string(&data).expect("cache JSON");
    assert!(!json.contains("sentinel"), "payment link leaked: {json}");
}

#[test]
fn real_instalment_table_is_read_only_schedule() {
    // Settled ledger beside a schedule still owed: the amount due —
    // not any pay action — is what blocks "cleared".
    let page = r#"<table>
      <tr><th>Fee Category</th><th>Applied Amount</th><th>Paid Amount</th>
      <th>Excess Amount</th><th>Outstanding Amount</th></tr>
      <tr><td>Hostel Fee</td><td>60,000.00</td><td>60,000.00</td>
      <td>0.00</td><td>0.00</td></tr></table>
      <table>
      <tr><th>Installment</th><th>Due Date</th><th>Fine</th>
      <th>Amount Due</th><th>Action</th></tr>
      <tr><td>Installment 2</td><td>15-01-2027</td><td>0.00</td>
      <td>20,000.00</td>
      <td><a href="https://sentinel.invalid/pay">Pay Now</a></td></tr>
      <tr><td>Installment 3</td><td>15/03/2027</td><td></td>
      <td>19,500.00</td><td></td></tr></table>"#;
    let data = hostel_fees::parse_hostel_fees(page, NOW).expect("instalment table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.installments.len(), 2);
    assert_eq!(data.installments[0].label.as_deref(), Some("Installment 2"));
    assert_eq!(data.installments[0].due_date.as_deref(), Some("2027-01-15"));
    assert_eq!(data.installments[0].fine_paise, Some(0));
    assert_eq!(data.installments[0].payable_paise, Some(2_000_000));
    // Blank fine is absent, never zero.
    assert_eq!(data.installments[1].due_date.as_deref(), Some("2027-03-15"));
    assert_eq!(data.installments[1].fine_paise, None);
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
    assert!(!data.is_cleared(), "amount due blocks cleared");
    let json = serde_json::to_string(&data).expect("cache JSON");
    assert!(!json.contains("sentinel"), "payment link leaked: {json}");
}

#[test]
fn real_no_four_column_header_is_drift_never_empty_or_cleared() {
    for body in [
        "<html><body>Hostel Fees Details</body></html>",
        // The summary shape the real fees page does NOT print.
        "<table><tr><th>Total</th><th>Paid</th><th>Balance</th></tr>\
         <tr><td>100</td><td>100</td><td>0</td></tr></table>",
        // One amount column missing: no anchor, loud drift.
        "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
         <th>Outstanding Amount</th></tr>\
         <tr><td>100</td><td>100</td><td>0</td></tr></table>",
        // Payment-only page: nothing read-only to display, and it is
        // never parsed as a hostel ledger.
        "<table><tr><th>Pay Now</th><th>Gateway</th></tr>\
         <tr><td>Pay</td><td>mockpay</td></tr></table>",
    ] {
        assert_layout(hostel_fees::parse_hostel_fees(body, NOW));
    }
}

#[test]
fn real_malformed_or_negative_amounts_are_drift_never_rounded() {
    let page = |applied: &str, outstanding: &str| {
        format!(
            "<table><tr><th>Fee Category</th><th>Applied Amount</th>\
             <th>Paid Amount</th><th>Excess Amount</th>\
             <th>Outstanding Amount</th></tr>\
             <tr><td>Hostel Fee</td><td>{applied}</td><td>0</td>\
             <td>0</td><td>{outstanding}</td></tr></table>"
        )
    };
    for bad in ["100.505", "1e5", "+100", "", "abc", "99999999999999999999"] {
        assert_layout(hostel_fees::parse_hostel_fees(&page(bad, "0"), NOW));
        assert_layout(hostel_fees::parse_hostel_fees(&page("100", bad), NOW));
    }
    // Negative in any amount column is sign drift; Excess is the
    // credit column, Outstanding never prints negative.
    assert_layout(hostel_fees::parse_hostel_fees(&page("-100", "0"), NOW));
    assert_layout(hostel_fees::parse_hostel_fees(&page("100", "-50.00"), NOW));
    // Short row under the header: drift, not a partial row.
    let short = "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
                 <th>Excess Amount</th><th>Outstanding Amount</th></tr>\
                 <tr><td>100</td><td>0</td></tr></table>";
    assert_layout(hostel_fees::parse_hostel_fees(short, NOW));
    // Negative fine in the schedule beside zero amount due must not
    // read cleared.
    let page = format!(
        "{}<table><tr><th>Installment</th><th>Due Date</th><th>Fine</th>\
         <th>Amount Due</th></tr>\
         <tr><td>Installment 1</td><td>01-08-2026</td><td>-5.00</td>\
         <td>0.00</td></tr></table>",
        page("100", "0")
    );
    assert_layout(hostel_fees::parse_hostel_fees(&page, NOW));
}

#[test]
fn real_header_only_total_and_unrelated_tables_are_not_fee_rows() {
    // Anchored but row-less: unknown, never cleared, and empty for
    // the cache guard — distinct from a settled zero-balance row.
    let page = "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
                <th>Excess Amount</th><th>Outstanding Amount</th></tr></table>";
    let data = hostel_fees::parse_hostel_fees(page, NOW).expect("anchored empty table parses");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert!(data.rows.is_empty());
    assert!(!data.is_cleared(), "no fee rows is unknown, never cleared");
    assert!(HOSTEL_FEES.is_empty(&data));

    // A Total summary row and an unrelated table add no fee rows.
    let with_total = REAL_PAGE.replace(
        "</tbody>",
        "<tr><td></td><td></td><td></td><td>Total</td>\
         <td>65,000.50</td><td>46,000.50</td><td>1,000.00</td>\
         <td>20,000.00</td><td></td></tr></tbody>",
    );
    let page = format!(
        "{with_total}\n<table><tr><th>Subject</th><th>Marks</th></tr>\
         <tr><td>Mock Subject</td><td>90</td></tr></table>"
    );
    let data = hostel_fees::parse_hostel_fees(&page, NOW).expect("page parses");
    assert_eq!(data.rows.len(), 2, "total/unrelated rows are not fee rows");
    assert_eq!(data.outstanding_paise(), 2_000_000);
}
