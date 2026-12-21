//! Fees page parser. Amounts are integer paise. Mock stage: see mod docs.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{mock_page_attr, mock_rows};
use crate::types::{FeeComponent, FeeReceipt, FeeStatus};

pub const PAGE: &str = "fees";

pub fn parse_fees(html: &str, fetched_at_unix: u64) -> ErpResult<FeeStatus> {
    let mut components = Vec::new();
    for row in mock_rows(PAGE, html, "fee-component")? {
        components.push(FeeComponent {
            head: row.require(PAGE, "head")?.to_string(),
            amount_paise: row
                .opt_i64(PAGE, "amount-paise")?
                .ok_or_else(|| ErpError::layout(PAGE, "fee component missing data-amount-paise"))?,
            paid_paise: row.opt_i64(PAGE, "paid-paise")?,
            due_date: row.opt_string("due-date"),
        });
    }
    let mut receipts = Vec::new();
    for row in mock_rows(PAGE, html, "fee-receipt")? {
        receipts.push(FeeReceipt {
            receipt_no: row.opt_string("receipt-no"),
            date: row.opt_string("date"),
            amount_paise: row
                .opt_i64(PAGE, "amount-paise")?
                .ok_or_else(|| ErpError::layout(PAGE, "fee receipt missing data-amount-paise"))?,
            mode: row.opt_string("mode"),
        });
    }
    Ok(FeeStatus {
        academic_year: mock_page_attr(html, "academic-year"),
        components,
        total_due_paise: page_i64(html, "total-due-paise")?,
        total_paid_paise: page_i64(html, "total-paid-paise")?,
        erp_balance_paise: match mock_page_attr(html, "balance-paise") {
            None => None,
            Some(raw) => Some(raw.trim().parse::<i64>().map_err(|_| {
                ErpError::layout(PAGE, format!("balance-paise is not an integer: {raw:?}"))
            })?),
        },
        receipts,
        due_date: mock_page_attr(html, "due-date"),
        fetched_at_unix,
    })
}

fn page_i64(html: &str, key: &str) -> ErpResult<i64> {
    let raw = mock_page_attr(html, key)
        .ok_or_else(|| ErpError::layout(PAGE, format!("page missing data-mock-{key}")))?;
    raw.trim()
        .parse::<i64>()
        .map_err(|_| ErpError::layout(PAGE, format!("{key} is not an integer: {raw:?}")))
}
