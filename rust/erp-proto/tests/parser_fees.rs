//! Fees parser contract (`parsers::fees`, Student Complete Detail >
//! Fees tab).
//!
//! Real structure (22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md):
//! shape A (Student Complete Detail > Fees Details) is the exact
//! 10-column Academic Year / Semester / Fees Type / Receipt Date /
//! Receipt No / Actual Fees / Paid / Fees Outstanding / Excess Fees /
//! Cancelled table; shape B (earlier check) is Applied / Paid /
//! Excess / Outstanding Amount. Neither prints a summary. Extraction
//! anchors on exact normalised header names only — never substring,
//! so `Paid Date` / `Receipt …` columns cannot hijack an amount.
//! Rupee prints convert to exact integer paise. The mock fixture
//! format remains a fallback. Assumption disclosure: shape B's
//! surrounding columns (Sr. No. / Academic Year / Semester / Fee
//! Category / title row) and the instalment-schedule table
//! (Installment / Due Date / Fine / Amount Due) were NOT captured
//! on either real shape — tests using them pin retained parser
//! behaviour only, never a verified ERP layout.
//!
//! Kunal's decision: fees are READ-ONLY DISPLAY. No
//! payment/gateway/pay-now field is ever parsed or stored — pinned
//! below by exact cache-JSON key sets and by payment columns/buttons
//! being dropped. All values here are invented; no real student data.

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

/// Shape B table: the four earlier-check amount columns, surrounded
/// by assumed (uncaptured) title/Sr. No./year/semester/category
/// columns. Invented values; Outstanding all zero, as in the
/// earlier 22 Dec check.
const REAL_PAGE: &str = r#"<html><body>
<div class="tab-pane" id="fees"><h4>Fees Details</h4>
<table class="table table-bordered">
<thead>
<tr><th colspan="8">Fees Details</th></tr>
<tr><th>Sr. No.</th><th>Academic Year</th><th>Semester</th><th>Fee Category</th>
<th>Applied Amount</th><th>Paid Amount</th><th>Excess Amount</th>
<th>Outstanding Amount</th></tr>
</thead>
<tbody>
<tr><td>1</td><td>2026-27</td><td>Sem 5</td><td>Tuition Fee</td>
<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td></tr>
<tr><td>2</td><td>2026-27</td><td>Sem 5</td><td>Development Fee</td>
<td>15,000.50</td><td>16,000.50</td><td>1,000.00</td><td>0</td></tr>
</tbody></table></div>
</body></html>"#;

#[test]
fn real_table_parses_by_header_anchor_in_exact_paise() {
    let data = fees::parse_fees(REAL_PAGE, NOW).expect("real-shape table parses");
    assert_eq!(data.kind, FeeKind::Academic);
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    let row = &data.rows[0];
    assert_eq!(row.year, "2026-27");
    assert_eq!(row.semester.as_deref(), Some("Sem 5"));
    assert_eq!(row.category, "Tuition Fee");
    assert_eq!(row.applied_paise, 11_000_000);
    assert_eq!(row.paid_paise, 11_000_000);
    assert_eq!(row.excess_paise, 0);
    assert_eq!(row.outstanding_paise, 0);
    // Overpayment sits in Excess; Outstanding stays 0, never negative.
    assert_eq!(data.rows[1].applied_paise, 1_500_050);
    assert_eq!(data.rows[1].excess_paise, 100_000);
    assert_eq!(data.rows[1].outstanding_paise, 0);
    assert_eq!(data.outstanding_paise(), 0);
    assert!(data.is_cleared(), "all Outstanding 0 reads cleared");
    assert!(data.installments.is_empty());
}

#[test]
fn column_order_and_extra_columns_do_not_matter() {
    // Amount columns shuffled, payment column + button present:
    // header names fix the mapping, payment is dropped unread.
    let page = r#"<table><tr>
      <th>Outstanding Amount</th><th>Particulars</th><th>Excess Amount</th>
      <th>Paid Amount</th><th>Applied Amount</th><th>Pay Now</th></tr>
      <tr><td>5,500.25</td><td>Exam Fee</td><td>-</td><td>₹4,499.75</td>
      <td>Rs. 10,000</td>
      <td><a href="https://pay.example.invalid/checkout">Pay</a></td></tr>
      </table>"#;
    let data = fees::parse_fees(page, NOW).expect("shuffled columns parse");
    assert_eq!(data.rows.len(), 1);
    let row = &data.rows[0];
    assert_eq!(row.category, "Exam Fee");
    assert_eq!(row.applied_paise, 1_000_000);
    assert_eq!(row.paid_paise, 449_975);
    assert_eq!(row.excess_paise, 0, "dash is the ERP's zero");
    assert_eq!(row.outstanding_paise, 550_025);
    assert_eq!(row.year, "", "no year column/cell: empty, not invented");
    assert_eq!(row.semester, None);
    assert!(!data.is_cleared());
    let text = serde_json::to_string(&data).expect("cache JSON");
    assert!(!text.contains("pay.example"), "payment link leaked: {text}");
}

#[test]
fn instalment_table_is_read_only_schedule() {
    let page = format!(
        "{REAL_PAGE}<table>
         <tr><th>Installment</th><th>Due Date</th><th>Fine</th>
         <th>Amount Due</th><th>Action</th></tr>
         <tr><td>Installment 2</td><td>15-01-2027</td><td>0.00</td>
         <td>30,000.00</td><td><button>Pay Now</button></td></tr>
         <tr><td>Installment 3</td><td>15/03/2027</td><td></td>
         <td>29,500.00</td><td></td></tr></table>"
    );
    let data = fees::parse_fees(&page, NOW).expect("instalment table parses");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.installments.len(), 2);
    assert_eq!(data.installments[0].label.as_deref(), Some("Installment 2"));
    assert_eq!(data.installments[0].due_date.as_deref(), Some("2027-01-15"));
    assert_eq!(data.installments[0].fine_paise, Some(0));
    assert_eq!(data.installments[0].payable_paise, Some(3_000_000));
    // Blank fine is absent, never zero.
    assert_eq!(data.installments[1].due_date.as_deref(), Some("2027-03-15"));
    assert_eq!(data.installments[1].fine_paise, None);
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
    assert!(!data.is_cleared(), "amount due blocks cleared");
}

#[test]
fn no_four_column_header_is_drift_never_empty_or_cleared() {
    for body in [
        "",
        "not a fees page at all",
        "<html><body>Fees Details</body></html>",
        // The summary shape the real page does NOT print must not anchor.
        "<table><tr><th>Total</th><th>Paid</th><th>Balance</th></tr>\
         <tr><td>100</td><td>100</td><td>0</td></tr></table>",
        // One amount column missing: no anchor, loud drift.
        "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
         <th>Outstanding Amount</th></tr>\
         <tr><td>100</td><td>100</td><td>0</td></tr></table>",
        // Payment-only page: nothing read-only to display.
        "<table><tr><th>Pay Now</th><th>Gateway</th></tr>\
         <tr><td>Pay</td><td>mockpay</td></tr></table>",
    ] {
        assert_layout(fees::parse_fees(body, NOW));
    }
}

#[test]
fn malformed_or_negative_amounts_are_drift_never_rounded() {
    let page = |applied: &str, outstanding: &str| {
        format!(
            "<table><tr><th>Fee Category</th><th>Applied Amount</th>\
             <th>Paid Amount</th><th>Excess Amount</th>\
             <th>Outstanding Amount</th></tr>\
             <tr><td>Tuition Fee</td><td>{applied}</td><td>0</td>\
             <td>0</td><td>{outstanding}</td></tr></table>"
        )
    };
    for bad in ["100.505", "1e5", "+100", "", "abc", "99999999999999999999"] {
        assert_layout(fees::parse_fees(&page(bad, "0"), NOW));
        assert_layout(fees::parse_fees(&page("100", bad), NOW));
    }
    // Negative in any amount column is sign drift; Excess is the
    // credit column, Outstanding never prints negative.
    assert_layout(fees::parse_fees(&page("-100", "0"), NOW));
    assert_layout(fees::parse_fees(&page("100", "-50.00"), NOW));
    // Short row under the header: drift, not a partial row.
    let short = "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
                 <th>Excess Amount</th><th>Outstanding Amount</th></tr>\
                 <tr><td>100</td><td>0</td></tr></table>";
    assert_layout(fees::parse_fees(short, NOW));
}

#[test]
fn total_rows_and_unrelated_tables_are_not_fee_rows() {
    let page = format!(
        "{REAL_PAGE}
         <table><tr><th>Subject</th><th>Marks</th></tr>
         <tr><td>Mock Subject</td><td>90</td></tr></table>"
    );
    let data = fees::parse_fees(&page, NOW).expect("page parses");
    assert_eq!(data.rows.len(), 2, "unrelated table adds no rows");

    let with_total = REAL_PAGE.replace(
        "</tbody>",
        "<tr><td></td><td></td><td></td><td>Total</td>\
         <td>1,25,000.50</td><td>1,26,000.50</td><td>1,000.00</td>\
         <td>0.00</td></tr></tbody>",
    );
    let data = fees::parse_fees(&with_total, NOW).expect("total row page parses");
    assert_eq!(data.rows.len(), 2, "summary row is never a fee row");
    assert!(data.is_cleared());
}

#[test]
fn header_only_table_is_unknown_never_cleared() {
    let page = "<table><tr><th>Applied Amount</th><th>Paid Amount</th>\
                <th>Excess Amount</th><th>Outstanding Amount</th></tr></table>";
    let data = fees::parse_fees(page, NOW).expect("anchored empty table parses");
    assert!(data.rows.is_empty());
    assert!(!data.is_cleared(), "no fee rows is unknown, never cleared");
}

#[test]
fn cache_json_carries_exactly_the_display_columns() {
    let data = fees::parse_fees(REAL_PAGE, NOW).expect("real-shape table parses");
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
            "applied_paise",
            "cancelled",
            "category",
            "excess_paise",
            "outstanding_paise",
            "paid_paise",
            "receipt_date",
            "receipt_no",
            "semester",
            "year",
        ],
        "FeeRow is exactly the real display columns"
    );
}

/// Shape A, exact real headers (22 Dec 2026 Fees Details tab), 6
/// invented rows, Receipt No a link cell, Cancelled NO throughout,
/// last row Outstanding 0.00, no summary. All amounts invented.
const SHAPE_A_PAGE: &str = r#"<html><body>
<div class="tab-pane"><h4>Fees Details</h4>
<table class="table table-bordered">
<tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th>
<th>Receipt Date</th><th>Receipt No</th><th>Actual Fees</th><th>Paid</th>
<th>Fees Outstanding</th><th>Excess Fees</th><th>Cancelled</th></tr>
<tr><td>2026-27</td><td>III</td><td>Tuition Fee</td><td>01-08-2026</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-001</a></td>
<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
<tr><td>2026-27</td><td>III</td><td>Development Fee</td><td>01-08-2026</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-002</a></td>
<td>15,000.50</td><td>16,000.50</td><td>0.00</td><td>1,000.00</td><td>NO</td></tr>
<tr><td>2026-27</td><td>III</td><td>Exam Fee</td><td>02-08-2026</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-003</a></td>
<td>2,500.25</td><td>2,500.25</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
<tr><td>2026-27</td><td>II</td><td>Tuition Fee</td><td>05-01-2026</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-004</a></td>
<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
<tr><td>2026-27</td><td>II</td><td>Library Fee</td><td>05-01-2026</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-005</a></td>
<td>1,000.00</td><td>1,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
<tr><td>2026-27</td><td>I</td><td>Admission Fee</td><td>10-07-2025</td>
<td><a href="https://erp.example.invalid/session/receipt-link-must-not-store">RCPT-006</a></td>
<td>5,000.00</td><td>5,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>
</table></div>
</body></html>"#;

#[test]
fn shape_a_exact_ten_columns_parse_in_exact_paise() {
    let data = fees::parse_fees(SHAPE_A_PAGE, NOW).expect("shape A parses");
    assert_eq!(data.rows.len(), 6);
    let row = &data.rows[0];
    assert_eq!(row.year, "2026-27");
    assert_eq!(row.semester.as_deref(), Some("III"));
    assert_eq!(row.category, "Tuition Fee", "Fees Type is the category");
    assert_eq!(row.applied_paise, 11_000_000, "Actual Fees, paise-exact");
    assert_eq!(row.paid_paise, 11_000_000);
    assert_eq!(row.outstanding_paise, 0, "Fees Outstanding");
    assert_eq!(row.excess_paise, 0, "Excess Fees");
    assert_eq!(row.receipt_date.as_deref(), Some("2026-08-01"));
    assert_eq!(
        row.receipt_no.as_deref(),
        Some("RCPT-001"),
        "link text only"
    );
    assert_eq!(row.cancelled.as_deref(), Some("NO"), "verbatim");
    assert!(!row.is_cancelled());
    // Paise-exact fractions and overpayment in Excess, never negative
    // Outstanding.
    assert_eq!(data.rows[1].applied_paise, 1_500_050);
    assert_eq!(data.rows[1].paid_paise, 1_600_050);
    assert_eq!(data.rows[1].excess_paise, 100_000);
    assert_eq!(data.rows[2].applied_paise, 250_025);
    assert_eq!(
        data.rows[5].outstanding_paise, 0,
        "last row Outstanding 0.00"
    );
    assert!(
        data.rows
            .iter()
            .all(|r| r.cancelled.as_deref() == Some("NO"))
    );
    assert_eq!(data.outstanding_paise(), 0);
    assert!(data.is_cleared(), "all-zero Outstanding reads cleared");
    assert!(data.installments.is_empty());
    let text = serde_json::to_string(&data).expect("cache JSON");
    assert!(
        !text.contains("receipt-link-must-not-store") && !text.contains("erp.example"),
        "receipt href leaked: {text}"
    );
}

#[test]
fn shape_b_bare_amount_headers_parse_without_receipt_columns() {
    // Earlier-check shape with bare prints; no receipt/cancelled data
    // is invented for it.
    let page = "<table><tr><th>Applied</th><th>Paid</th><th>Excess</th>                <th>Outstanding Amount</th></tr>                <tr><td>10,000.00</td><td>10,000.00</td><td>0.00</td>                <td>0.00</td></tr></table>";
    let data = fees::parse_fees(page, NOW).expect("shape B bare headers parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].applied_paise, 1_000_000);
    assert_eq!(data.rows[0].receipt_date, None);
    assert_eq!(data.rows[0].receipt_no, None);
    assert_eq!(data.rows[0].cancelled, None);
    assert!(data.is_cleared());
}

#[test]
fn paid_date_and_receipt_decoys_never_hijack_amount_columns() {
    // Substring anchoring would map Paid from `Paid Date` (first
    // match) and choke/corrupt; exact anchoring cannot.
    let page = "<table><tr><th>Paid Date</th><th>Receipt Amount</th>                <th>Applied Amount</th><th>Paid Amount</th>                <th>Excess Amount</th><th>Outstanding Amount</th></tr>                <tr><td>01-08-2026</td><td>99,999.00</td><td>10,000.00</td>                <td>4,000.00</td><td>0.00</td><td>6,000.00</td></tr></table>";
    let data = fees::parse_fees(page, NOW).expect("decoy columns dropped");
    assert_eq!(data.rows[0].paid_paise, 400_000);
    assert_eq!(data.rows[0].applied_paise, 1_000_000);
    assert_eq!(data.rows[0].outstanding_paise, 600_000);

    // Same decoy inserted into shape A, before the real Paid column.
    let page = SHAPE_A_PAGE
        .replace("<th>Paid</th>", "<th>Paid Date</th><th>Paid</th>")
        .replace(
            "<td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>\n<tr><td>2026-27</td><td>III</td><td>Development Fee</td>",
            "<td>1,10,000.00</td><td>01-08-2026</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td><td>NO</td></tr>\n<tr><td>2026-27</td><td>III</td><td>Development Fee</td>",
        );
    // Only the first data row gained the extra cell; the rest are
    // short of the shifted Cancelled column and must drift loudly
    // rather than parse with misaligned money.
    assert_layout(fees::parse_fees(&page, NOW));

    // A duplicated money header is ambiguous: no anchor, loud drift.
    let dup = "<table><tr><th>Applied Amount</th><th>Paid Amount</th>               <th>Paid Amount</th><th>Excess Amount</th>               <th>Outstanding Amount</th></tr>               <tr><td>100</td><td>100</td><td>0</td><td>0</td><td>0</td></tr></table>";
    assert_layout(fees::parse_fees(dup, NOW));
}

#[test]
fn partial_shape_a_is_drift_never_a_silent_partial_parse() {
    // Any A-specific header without the full exact 10 — e.g. the
    // Cancelled column dropped by drift — must not fall through to
    // shape B and lose the flag.
    for page in [
        SHAPE_A_PAGE.replace("<th>Cancelled</th>", ""),
        SHAPE_A_PAGE.replace("<th>Receipt No</th>", ""),
        SHAPE_A_PAGE.replace("<th>Actual Fees</th>", "<th>Applied Fees</th>"),
        SHAPE_A_PAGE.replace("<th>Fees Outstanding</th>", "<th>Outstanding</th>"),
        SHAPE_A_PAGE.replace("<th>Excess Fees</th>", "<th>Excess</th>"),
    ] {
        assert_layout(fees::parse_fees(&page, NOW));
    }
}

#[test]
fn shape_a_total_footer_is_not_a_data_row() {
    for footer in [
        // Label in Fees Type, identity cells blank.
        "<tr><td></td><td></td><td>Total</td><td></td><td></td>         <td>2,43,500.75</td><td>2,44,500.75</td><td>0.00</td>         <td>1,000.00</td><td></td></tr>",
        // Label after filled year/semester cells.
        "<tr><td>2026-27</td><td>III</td><td>Grand Total</td><td></td>         <td></td><td>2,43,500.75</td><td>2,44,500.75</td><td>0.00</td>         <td>1,000.00</td><td></td></tr>",
    ] {
        let page = SHAPE_A_PAGE.replace("</table>", &format!("{footer}</table>"));
        let data = fees::parse_fees(&page, NOW).expect("footer page parses");
        assert_eq!(data.rows.len(), 6, "Total footer is never a fee row");
        assert_eq!(data.outstanding_paise(), 0);
        assert!(data.is_cleared());
    }
}

#[test]
fn shape_a_cancelled_yes_is_verbatim_and_void_for_money() {
    // One invented cancelled receipt still owing on paper: kept as a
    // row with the flag verbatim, but its Outstanding must not read
    // as money owed or block "cleared".
    let page = SHAPE_A_PAGE.replace(
        "<td>2,500.25</td><td>2,500.25</td><td>0.00</td><td>0.00</td><td>NO</td>",
        "<td>2,500.25</td><td>0.00</td><td>2,500.25</td><td>0.00</td><td>YES</td>",
    );
    let data = fees::parse_fees(&page, NOW).expect("cancelled row parses");
    assert_eq!(data.rows.len(), 6);
    assert_eq!(data.rows[2].cancelled.as_deref(), Some("YES"));
    assert!(data.rows[2].is_cancelled());
    assert_eq!(
        data.rows[2].outstanding_paise, 250_025,
        "printed value kept"
    );
    assert_eq!(data.outstanding_paise(), 0, "cancelled row is void");
    assert!(data.is_cleared());

    // An unknown flag value is drift, never a guessed void/live row.
    let page = SHAPE_A_PAGE.replacen("<td>NO</td>", "<td>MAYBE</td>", 1);
    assert_layout(fees::parse_fees(&page, NOW));
}

#[test]
fn shape_a_spanned_amount_cell_is_drift_never_duplicated_money() {
    // One merged Actual+Paid cell must not copy its amount into
    // both money columns: the spanned-over Paid cell is blank, so
    // the row is loud drift, never a duplicated ₹1,10,000.
    let page = SHAPE_A_PAGE.replacen(
        "<td>1,10,000.00</td><td>1,10,000.00</td>",
        "<td colspan=\"2\">1,10,000.00</td>",
        1,
    );
    assert_layout(fees::parse_fees(&page, NOW));
}

#[test]
fn shape_a_all_rows_cancelled_is_unknown_never_cleared() {
    // Cancelled rows are void for money, but a ledger with no live
    // row at all is unknown — outstanding 0 must not read cleared.
    let page = SHAPE_A_PAGE.replace("<td>NO</td>", "<td>YES</td>");
    let data = fees::parse_fees(&page, NOW).expect("all-cancelled page parses");
    assert_eq!(data.rows.len(), 6);
    assert!(data.rows.iter().all(|r| r.is_cancelled()));
    assert_eq!(data.outstanding_paise(), 0, "cancelled rows are void");
    assert!(!data.is_cleared(), "no live row is unknown, never cleared");
}

#[test]
fn shape_a_negative_outstanding_is_drift() {
    let page = SHAPE_A_PAGE.replace(
        "<td>5,000.00</td><td>5,000.00</td><td>0.00</td>",
        "<td>5,000.00</td><td>5,500.00</td><td>-500.00</td>",
    );
    assert_layout(fees::parse_fees(&page, NOW));
}

#[test]
fn mock_fixture_fallback_still_parses() {
    let page = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-semester=\"Sem 5\" data-category=\"Mock Tuition Fee\" \
         data-applied-paise=\"11000000\" data-paid-paise=\"5500000\" \
         data-excess-paise=\"0\" data-outstanding-paise=\"5500000\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 2\" \
         data-due-date=\"2027-01-15\" data-fine-paise=\"0\" \
         data-payable-paise=\"3000000\"></tr>"
    );
    let data = fees::parse_fees(&page, NOW).expect("mock fallback parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].outstanding_paise, 5_500_000);
    assert_eq!(data.installments.len(), 1);
    assert_eq!(data.installments[0].payable_paise, Some(3_000_000));

    // Marker-only body: empty payload, never "cleared".
    let data = fees::parse_fees(MARKER, NOW).expect("empty mock parses");
    assert!(data.rows.is_empty() && data.installments.is_empty());
    assert!(!data.is_cleared());
}
