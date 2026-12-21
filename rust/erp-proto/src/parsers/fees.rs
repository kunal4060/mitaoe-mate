//! Fees parser (Fees Details tab, read-only; the hostel ledger reuses it
//! via `hostel_fees`). Recon-verified row columns: Year, Semester,
//! Category, Total, Paid, Balance, Concession, Refund, Total Due.
//! Instalments carry read-only due date, fine and amount due. Amounts are
//! integer paise. Kunal's decision: no payment in the app (like Vitap
//! Mate) — payment pages are never navigated or parsed, and no gateway
//! or pay action exists here. Mock extraction: see `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::mock_rows;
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
    let mut rows = Vec::new();
    for row in mock_rows(page, html, "fee-row")? {
        rows.push(FeeRow {
            year: row.require(page, "year")?.to_string(),
            semester: row.opt_string("semester"),
            category: row.require(page, "category")?.to_string(),
            total_paise: row.i64_field(page, "total-paise")?,
            paid_paise: row.i64_field(page, "paid-paise")?,
            balance_paise: row.i64_field(page, "balance-paise")?,
            concession_paise: row.i64_field(page, "concession-paise")?,
            refund_paise: row.i64_field(page, "refund-paise")?,
            total_due_paise: row.i64_field(page, "total-due-paise")?,
        });
    }
    let mut installments = Vec::new();
    for row in mock_rows(page, html, "fee-installment")? {
        installments.push(FeeInstallment {
            label: row.opt_string("label"),
            due_date: row.opt_string("due-date"),
            fine_paise: row.opt_i64(page, "fine-paise")?,
            payable_paise: row.opt_i64(page, "payable-paise")?,
        });
    }
    Ok(FeeStatus {
        kind,
        rows,
        installments,
        fetched_at_unix,
    })
}
