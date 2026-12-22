//! Fees parser contract (`parsers::fees`, Fees Details tab).
//!
//! Recon-verified columns (docs/ERP-DATA-LAYER.md): Year, Semester,
//! Category, Total, Paid, Balance, Concession, Refund, Total Due, plus
//! read-only instalment due date / fine / amount due. Amounts are
//! integer paise, stored exactly as printed.
//!
//! Kunal's decision (21 Dec 2026): fees are READ-ONLY DISPLAY. No
//! payment/gateway/pay-now field is ever parsed or stored — pinned
//! below by exact cache-JSON key sets and by payment-only rows failing
//! as drift. Fixtures are MOCK (invented values, no real student data).

use erp_proto::error::ErpError;
use erp_proto::parsers::fees;
use erp_proto::types::FeeKind;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "fees", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for fees, got {other:?}"),
    }
}

/// One fee-row with every verified column; amounts as raw strings so
/// malformed shapes can be injected per column.
fn row_page(
    total: &str,
    paid: &str,
    balance: &str,
    concession: &str,
    refund: &str,
    due: &str,
) -> String {
    format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-semester=\"Sem 5\" data-category=\"Mock Tuition Fee\" \
         data-total-paise=\"{total}\" data-paid-paise=\"{paid}\" \
         data-balance-paise=\"{balance}\" data-concession-paise=\"{concession}\" \
         data-refund-paise=\"{refund}\" data-total-due-paise=\"{due}\"></tr>"
    )
}

#[test]
fn verified_columns_parse_exactly_in_paise() {
    // Odd paise survive untouched: no rupee rounding, no float path.
    let data = fees::parse_fees(
        &row_page(
            "123456789",
            "23456789",
            "100000000",
            "111",
            "222",
            "99999888",
        ),
        NOW,
    )
    .expect("verified columns parse");
    assert_eq!(data.kind, FeeKind::Academic);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 1);
    let row = &data.rows[0];
    assert_eq!(row.year, "2026-27");
    assert_eq!(row.semester.as_deref(), Some("Sem 5"));
    assert_eq!(row.category, "Mock Tuition Fee");
    assert_eq!(row.total_paise, 123_456_789);
    assert_eq!(row.paid_paise, 23_456_789);
    assert_eq!(row.balance_paise, 100_000_000);
    assert_eq!(row.concession_paise, 111);
    assert_eq!(row.refund_paise, 222);
    assert_eq!(row.total_due_paise, 99_999_888);
    assert!(!data.is_cleared());

    // Printed Balance/Total Due win over any recomputation: the ERP's
    // concession/refund semantics are unverified, so an arithmetically
    // inconsistent print is stored verbatim, never "corrected".
    let data = fees::parse_fees(&row_page("10000", "10000", "500", "0", "0", "700"), NOW)
        .expect("printed figures parse verbatim");
    assert_eq!(data.rows[0].balance_paise, 500);
    assert_eq!(data.rows[0].total_due_paise, 700);
    assert!(!data.is_cleared(), "printed due blocks cleared");

    // One paise due is still due; a genuine all-zero row is cleared.
    let data = fees::parse_fees(&row_page("100", "99", "1", "0", "0", "1"), NOW)
        .expect("one paise parses");
    assert!(!data.is_cleared());
    let data =
        fees::parse_fees(&row_page("0", "0", "0", "0", "0", "0"), NOW).expect("zero row parses");
    assert!(data.is_cleared());
}

#[test]
fn empty_fees_is_unknown_never_cleared() {
    // Marker-only body: legitimately empty payload for the cache
    // guard to refuse over good data — but never "cleared".
    let data = fees::parse_fees(MARKER, NOW).expect("empty fees parse");
    assert!(data.rows.is_empty() && data.installments.is_empty());
    assert!(!data.is_cleared(), "empty fees != cleared");
    assert_eq!(data.balance_paise(), 0);
    assert_eq!(data.next_due_date(), None);

    // Instalments alone (fee rows vanished) are not cleared either,
    // even when the instalment itself is settled.
    let page = format!(
        "{MARKER}<tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\" \
         data-due-date=\"2026-08-01\" data-fine-paise=\"0\" data-payable-paise=\"0\"></tr>"
    );
    let data = fees::parse_fees(&page, NOW).expect("instalment-only parses");
    assert!(data.rows.is_empty());
    assert!(!data.is_cleared(), "no fee rows is unknown, never cleared");
}

#[test]
fn unrecognised_bodies_fail_as_layout_drift_not_empty() {
    for body in [
        "",
        "not a fees page at all",
        "<html><body>Fees Details</body></html>", // no mock marker
        "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-row\"", // truncated
    ] {
        assert_layout(fees::parse_fees(body, NOW));
    }
}

#[test]
fn every_required_column_missing_or_blank_is_drift() {
    let full = row_page("100", "0", "100", "0", "0", "100");
    for attr in [
        "data-year=\"2026-27\"",
        "data-category=\"Mock Tuition Fee\"",
        "data-total-paise=\"100\"",
        "data-paid-paise=\"0\"",
        "data-balance-paise=\"100\"",
        "data-concession-paise=\"0\"",
        "data-refund-paise=\"0\"",
        "data-total-due-paise=\"100\"",
    ] {
        assert_layout(fees::parse_fees(&full.replace(attr, ""), NOW));
    }
    // Blank/whitespace required values are absent, not zero/empty.
    for (attr, blank) in [
        ("data-year=\"2026-27\"", "data-year=\"  \""),
        ("data-category=\"Mock Tuition Fee\"", "data-category=\"\""),
        ("data-total-paise=\"100\"", "data-total-paise=\" \""),
    ] {
        assert_layout(fees::parse_fees(&full.replace(attr, blank), NOW));
    }
    // Semester is the one optional row column: absent or blank = None.
    for page in [
        full.replace("data-semester=\"Sem 5\"", ""),
        full.replace("data-semester=\"Sem 5\"", "data-semester=\"  \""),
    ] {
        let data = fees::parse_fees(&page, NOW).expect("semester optional");
        assert_eq!(data.rows[0].semester, None);
    }
    // Padded text columns are stored trimmed.
    let page = full
        .replace("data-year=\"2026-27\"", "data-year=\" 2026-27 \"")
        .replace(
            "data-category=\"Mock Tuition Fee\"",
            "data-category=\" Mock Tuition Fee \"",
        );
    let data = fees::parse_fees(&page, NOW).expect("padded text parses");
    assert_eq!(data.rows[0].year, "2026-27");
    assert_eq!(data.rows[0].category, "Mock Tuition Fee");
}

#[test]
fn malformed_paise_shapes_are_drift_never_rounded_or_panicking() {
    // Decimals, grouping commas, currency symbols, exponents, a
    // leading '+' and i64 overflow are not paise prints: each money
    // column rejects them instead of rounding/coercing/wrapping.
    for bad in [
        "100.50",
        "1,00,000",
        "\u{20B9}1000",
        "1e5",
        "+100",
        "99999999999999999999999999",
        "-",
        "10 0",
    ] {
        assert_layout(fees::parse_fees(
            &row_page(bad, "0", "0", "0", "0", "0"),
            NOW,
        ));
        assert_layout(fees::parse_fees(
            &row_page("100", "0", bad, "0", "0", "0"),
            NOW,
        ));
    }
    // i64 extremes that are magnitudes parse exactly, no overflow.
    let data = fees::parse_fees(
        &row_page(
            "9223372036854775807",
            "0",
            "9223372036854775807",
            "0",
            "0",
            "0",
        ),
        NOW,
    )
    .expect("i64 max paise parses");
    assert_eq!(data.rows[0].total_paise, i64::MAX);
    assert_eq!(data.balance_paise(), i64::MAX);
}

#[test]
fn absent_instalment_optionals_are_none_never_zero() {
    // Label only: due date / fine / payable were not printed. Absent
    // payable is unknown (blocks cleared), absent fine is not 0.
    let page = format!(
        "{}<tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\"></tr>",
        row_page("100", "100", "0", "0", "0", "0")
    );
    let data = fees::parse_fees(&page, NOW).expect("label-only instalment parses");
    let inst = &data.installments[0];
    assert_eq!(inst.label.as_deref(), Some("Mock Installment 1"));
    assert_eq!(inst.due_date, None);
    assert_eq!(inst.fine_paise, None);
    assert_eq!(inst.payable_paise, None);
    assert!(!data.is_cleared(), "unknown payable blocks cleared");

    // Blank optionals are absent too, not empty strings / zero.
    let page = format!(
        "{MARKER}<tr data-mock-row=\"fee-installment\" data-label=\" \" \
         data-due-date=\"\" data-fine-paise=\" \" data-payable-paise=\"500\"></tr>"
    );
    let data = fees::parse_fees(&page, NOW).expect("blank optionals are absent");
    let inst = &data.installments[0];
    assert_eq!(inst.label, None);
    assert_eq!(inst.due_date, None);
    assert_eq!(inst.fine_paise, None);
    assert_eq!(inst.payable_paise, Some(500));

    // A malformed optional amount is drift, not silently None.
    for attr in ["data-fine-paise=\"10.5\"", "data-payable-paise=\"1,000\""] {
        let page = format!(
            "{MARKER}<tr data-mock-row=\"fee-installment\" \
             data-label=\"Mock Installment 1\" {attr}></tr>"
        );
        assert_layout(fees::parse_fees(&page, NOW));
    }

    // Positive fine with absent payable: still owed, still dated.
    let page = format!(
        "{}<tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\" \
         data-due-date=\"2027-01-15\" data-fine-paise=\"500\"></tr>",
        row_page("100", "100", "0", "0", "0", "0")
    );
    let data = fees::parse_fees(&page, NOW).expect("fine-only instalment parses");
    assert!(!data.is_cleared());
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
}

#[test]
fn rows_and_instalments_keep_page_order() {
    let page = format!(
        "{MARKER}\
         <tr data-mock-row=\"fee-row\" data-year=\"2025-26\" data-category=\"Mock A\" \
         data-total-paise=\"100\" data-paid-paise=\"100\" data-balance-paise=\"0\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" data-total-due-paise=\"0\"></tr>\
         <tr data-mock-row=\"fee-row\" data-year=\"2026-27\" data-category=\"Mock B\" \
         data-total-paise=\"200\" data-paid-paise=\"0\" data-balance-paise=\"200\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" data-total-due-paise=\"200\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 2\" \
         data-due-date=\"2027-03-15\" data-payable-paise=\"200\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\" \
         data-due-date=\"2027-01-15\" data-payable-paise=\"100\"></tr>"
    );
    let data = fees::parse_fees(&page, NOW).expect("multi-row page parses");
    let categories: Vec<&str> = data.rows.iter().map(|r| r.category.as_str()).collect();
    assert_eq!(categories, ["Mock A", "Mock B"]);
    let labels: Vec<Option<&str>> = data
        .installments
        .iter()
        .map(|i| i.label.as_deref())
        .collect();
    assert_eq!(
        labels,
        [Some("Mock Installment 2"), Some("Mock Installment 1")]
    );
    // Earliest due date wins regardless of page order.
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
}

#[test]
fn payment_fields_are_never_parsed_or_stored() {
    // READ-ONLY DISPLAY (Kunal, 21 Dec 2026): a page carrying payment
    // affordances beside the verified columns parses the display
    // fields only. The cache JSON key sets are exact — there is no
    // gateway / pay-url / pay-now field to leak into, ever.
    let page = format!(
        "{MARKER}<table>\
         <tr data-mock-row=\"fee-row\" data-year=\"2026-27\" data-semester=\"Sem 5\" \
         data-category=\"Mock Tuition Fee\" data-total-paise=\"11000000\" \
         data-paid-paise=\"5500000\" data-balance-paise=\"5500000\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"5500000\" \
         data-pay-url=\"https://pay.example.invalid/checkout\" \
         data-gateway=\"mockpay\" data-pay-now=\"true\" \
         data-hdfc-merchant=\"MOCKMERCHANT\" data-order-id=\"MOCKORDER\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 2\" \
         data-due-date=\"2027-01-15\" data-fine-paise=\"0\" \
         data-payable-paise=\"3000000\" \
         data-pay-link=\"https://pay.example.invalid/installment\" \
         data-gateway=\"mockpay\"></tr>\
         <tr data-mock-row=\"fee-payment\" data-gateway=\"mockpay\" \
         data-pay-url=\"https://pay.example.invalid/pay\"></tr>\
         </table>"
    );
    let data = fees::parse_fees(&page, NOW).expect("display columns parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.installments.len(), 1);
    assert_eq!(data.rows[0].balance_paise, 5_500_000);
    assert_eq!(data.installments[0].payable_paise, Some(3_000_000));

    let json = serde_json::to_value(&data).expect("cache JSON");
    let keys = |value: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().expect("object").keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(
        keys(&json),
        ["fetched_at_unix", "installments", "kind", "rows"],
        "FeeStatus carries no payment field"
    );
    assert_eq!(
        keys(&json["rows"][0]),
        [
            "balance_paise",
            "category",
            "concession_paise",
            "paid_paise",
            "refund_paise",
            "semester",
            "total_due_paise",
            "total_paise",
            "year",
        ],
        "FeeRow is exactly the verified display columns"
    );
    assert_eq!(
        keys(&json["installments"][0]),
        ["due_date", "fine_paise", "label", "payable_paise"],
        "FeeInstallment is schedule display only, no pay action"
    );
    let text = json.to_string();
    for forbidden in [
        "pay.example",
        "checkout",
        "gateway",
        "mockpay",
        "pay-now",
        "pay-link",
        "hdfc",
        "MOCKMERCHANT",
        "MOCKORDER",
    ] {
        assert!(
            !text.contains(forbidden),
            "payment field leaked into cache JSON: {forbidden}"
        );
    }
}

#[test]
fn payment_only_rows_are_drift_not_data() {
    // Payment attributes do not count as recognised display fields:
    // a row carrying only payment affordances fails loudly instead
    // of being stored as a blank fee/instalment line.
    for page in [
        format!(
            "{MARKER}<tr data-mock-row=\"fee-installment\" \
             data-pay-url=\"https://pay.example.invalid/pay\" \
             data-gateway=\"mockpay\" data-pay-now=\"true\"></tr>"
        ),
        format!(
            "{MARKER}<tr data-mock-row=\"fee-row\" \
             data-pay-url=\"https://pay.example.invalid/pay\" \
             data-gateway=\"mockpay\"></tr>"
        ),
    ] {
        assert_layout(fees::parse_fees(&page, NOW));
    }
}
