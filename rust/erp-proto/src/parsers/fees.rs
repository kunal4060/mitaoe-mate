//! Fees parser (Fees Details tab, read-only; the hostel ledger reuses it
//! via `hostel_fees`). Recon-verified row columns: Year, Semester,
//! Category, Total, Paid, Balance, Concession, Refund, Total Due.
//! Instalments carry read-only due date, fine and amount due. Amounts are
//! integer paise. Kunal's decision: no payment in the app (like Vitap
//! Mate) — payment pages are never navigated or parsed, and no gateway
//! or pay action exists here. Mock extraction: see `parsers::mod` docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_rows};
use crate::types::{FeeInstallment, FeeKind, FeeRow, FeeStatus};

pub const PAGE: &str = "fees";

pub fn parse_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    parse_fee_status(PAGE, FeeKind::Academic, html, fetched_at_unix)
}

/// Shared extraction for the academic and hostel ledgers; `page` names the
/// layout error, `kind` stamps the payload.
pub(crate) fn parse_fee_status(
    page: &str,
    kind: FeeKind,
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<FeeStatus> {
    // One budget for both kinds: fee rows + instalments share the
    // page caps, they do not each get a fresh allowance.
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(page, html, "fee-row", &mut budget)? {
        let parsed = FeeRow {
            year: row.require(page, "year")?.to_string(),
            semester: row.opt_string("semester"),
            category: row.require(page, "category")?.to_string(),
            total_paise: row.i64_field(page, "total-paise")?,
            paid_paise: row.i64_field(page, "paid-paise")?,
            balance_paise: row.i64_field(page, "balance-paise")?,
            concession_paise: row.i64_field(page, "concession-paise")?,
            refund_paise: row.i64_field(page, "refund-paise")?,
            total_due_paise: row.i64_field(page, "total-due-paise")?,
        };
        // Total/Paid/Concession/Refund are magnitudes: a negative one
        // is column/sign drift, not a fee figure (money back has its
        // own Refund column, so Paid never goes negative either).
        // Balance and Total Due stay signed — a negative there is a
        // credit balance, which `FeeStatus::is_cleared` already
        // treats as settled. Storing a negative magnitude would
        // render a negative fee total and could read "cleared" off
        // a drifted row.
        for (field, value) in [
            ("total-paise", parsed.total_paise),
            ("paid-paise", parsed.paid_paise),
            ("concession-paise", parsed.concession_paise),
            ("refund-paise", parsed.refund_paise),
        ] {
            if value < 0 {
                return Err(ErpError::layout(
                    page,
                    format!("data-{field} is negative: {value}"),
                ));
            }
        }
        rows.push(parsed);
    }
    let mut installments = Vec::new();
    for row in mock_rows(page, html, "fee-installment", &mut budget)? {
        let installment = FeeInstallment {
            label: row.opt_string("label"),
            due_date: row.opt_string("due-date"),
            fine_paise: row.opt_i64(page, "fine-paise")?,
            payable_paise: row.opt_i64(page, "payable-paise")?,
        };
        // Fine is a magnitude, like the fee-row columns above: a
        // negative fine is sign drift, and `is_cleared` treats any
        // fine <= 0 as no fine, so a sign-flipped fine beside a zero
        // payable would read "cleared" off a drifted row. Payable
        // stays signed (a negative amount due is a credit, as with
        // Balance/Total Due).
        if let Some(fine) = installment.fine_paise.filter(|fine| *fine < 0) {
            return Err(ErpError::layout(
                page,
                format!("data-fine-paise is negative: {fine}"),
            ));
        }
        // Each field is optional on its own, but an instalment with
        // none of them is column drift: stored, it renders as a blank
        // schedule line and `next_due_date`/`is_cleared` silently
        // ignore it, hiding the drift instead of failing loudly.
        // Zero fine/payable with no label or date is the same blank
        // line (a drifted grid's empty row): it carries no schedule
        // identity and nothing owed, yet `is_some` alone counted it
        // as data in the cache guard, so it could replace a real
        // ledger whose fee rows had vanished. A negative payable
        // alone is the same identity-less line (nothing owed, no
        // label/date to attach the credit to), so the bound is
        // <= 0, not == 0.
        if installment.label.is_none()
            && installment.due_date.is_none()
            && installment.fine_paise.is_none_or(|fine| fine == 0)
            && installment.payable_paise.is_none_or(|payable| payable <= 0)
        {
            return Err(ErpError::layout(
                page,
                "mock fee-installment row has no recognised fields",
            ));
        }
        installments.push(installment);
    }
    Ok(FeeStatus {
        kind,
        rows,
        installments,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_installment_is_drift_not_a_schedule_line() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\"></tr>";
        assert!(parse_fees(html, 0).is_err());
        assert!(super::super::hostel_fees::parse_hostel_fees(html, 0).is_err());
        // Any one recognised field is enough.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-due-date=\"2027-01-15\"></tr>";
        let data = parse_fees(html, 0).expect("dated installment parses");
        assert_eq!(data.installments.len(), 1);
        // Zero amounts with no label/date are still a blank line,
        // not data that may replace a real ledger in the cache.
        for html in [
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-fine-paise=\"0\" data-payable-paise=\"0\"></tr>",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-payable-paise=\"0\"></tr>",
            // A negative payable alone is the same identity-less
            // blank line, not data for the cache guard.
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
             data-payable-paise=\"-100\"></tr>",
        ] {
            assert!(parse_fees(html, 0).is_err(), "{html} must fail");
        }
        // A settled instalment keeps its identity: label/date plus
        // zero amounts parses, as does a positive amount alone.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"0\" data-payable-paise=\"0\"></tr>";
        assert_eq!(
            parse_fees(html, 0)
                .expect("settled installment parses")
                .installments
                .len(),
            1
        );
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-payable-paise=\"100\"></tr>";
        assert!(parse_fees(html, 0).is_ok());
        // A labelled credit instalment (negative payable) keeps its
        // identity and still parses, like a credit balance row.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"0\" data-payable-paise=\"-100\"></tr>";
        assert!(parse_fees(html, 0).is_ok());
    }

    #[test]
    fn negative_fine_is_drift_not_a_cleared_instalment() {
        // Label/date/zero payable do not rescue a negative fine: it
        // is a magnitude, and `is_cleared` would treat it as no fine.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-installment\" \
                    data-label=\"Mock Installment 1\" data-due-date=\"2026-08-01\" \
                    data-fine-paise=\"-500\" data-payable-paise=\"0\"></tr>";
        assert!(parse_fees(html, 0).is_err());
        assert!(super::super::hostel_fees::parse_hostel_fees(html, 0).is_err());
    }

    #[test]
    fn negative_magnitude_amounts_are_drift_credit_balance_is_not() {
        fn page(
            total: i64,
            paid: i64,
            balance: i64,
            concession: i64,
            refund: i64,
            due: i64,
        ) -> String {
            format!(
                "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
                 data-category=\"Mock Tuition Fee\" data-total-paise=\"{total}\" \
                 data-paid-paise=\"{paid}\" data-balance-paise=\"{balance}\" \
                 data-concession-paise=\"{concession}\" data-refund-paise=\"{refund}\" \
                 data-total-due-paise=\"{due}\"></tr>"
            )
        }
        // Each magnitude column negative on its own is drift.
        assert!(parse_fees(&page(-1, 0, 0, 0, 0, 0), 0).is_err());
        assert!(parse_fees(&page(100, -1, 0, 0, 0, 0), 0).is_err());
        assert!(parse_fees(&page(100, 0, 0, -1, 0, 0), 0).is_err());
        assert!(parse_fees(&page(100, 0, 0, 0, -1, 0), 0).is_err());
        assert!(
            super::super::hostel_fees::parse_hostel_fees(&page(-1, 0, 0, 0, 0, 0), 0).is_err()
        );
        // Negative balance/total-due is a credit balance: settled,
        // still parses (and reads cleared).
        let data = parse_fees(&page(100, 150, -50, 0, 0, -50), 0).expect("credit parses");
        assert_eq!(data.rows[0].balance_paise, -50);
        assert!(data.is_cleared());
    }
}
