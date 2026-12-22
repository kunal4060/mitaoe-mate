//! Admit Card table parser (Examination menu). Recon-verified: a table
//! with a Seat No column, empty in the recon session (no card issued yet
//! is a legitimate empty state). The card document is a host download
//! through the session, never parsed here. Mock extraction: see mod docs.
//!
//! Exam-fee/payment fields are never carried: payment is permanently
//! out of the app, so a fee/payment column or pay action riding in the
//! unverified generic fields is stripped instead of reaching the cache
//! (same rule as the EXAM REGISTRATION grid).

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MockRow, PageBudget, mock_page_bool, mock_rows};
use crate::types::{AdmitCardData, AdmitCardRow, LabelValue};

pub const PAGE: &str = "admit_card";

pub fn parse_admit_card(html: &str, fetched_at_unix: u64) -> ErpResult<AdmitCardData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "admit-card-row", &mut budget)? {
        let mut extra = row.fields(PAGE, &mut budget)?;
        extra.retain(|field| !is_payment_field(field));
        let parsed = AdmitCardRow {
            course_code: optional_identity(&row, "code")?,
            course_name: row.opt_string("course"),
            exam_name: row.opt_string("exam"),
            seat_no: optional_identity(&row, "seat-no")?,
            extra,
        };
        // Every column is optional until an issued card verifies the
        // set, but a row carrying none of them (typed or generic) is
        // column drift, not a card: stored, it would count as
        // non-empty and replace a real card in the cache with a blank.
        // A payment field alone is not a card either — it is stripped
        // above, so such a row lands here blank and fails the same way.
        if parsed.course_code.is_none()
            && parsed.course_name.is_none()
            && parsed.exam_name.is_none()
            && parsed.seat_no.is_none()
            // Blank-valued generic fields are the same blank card as no
            // fields (`Centre=`), matching the OD/generic-row rule: a
            // labels-only row must not replace a real card in the cache.
            && parsed
                .extra
                .iter()
                .all(|field| field.value.trim().is_empty())
        {
            return Err(ErpError::layout(
                PAGE,
                "mock admit-card-row has no recognised fields",
            ));
        }
        rows.push(parsed);
    }
    Ok(AdmitCardData {
        rows,
        download_available: mock_page_bool(PAGE, html, "download-available")?,
        fetched_at_unix,
    })
}

/// An optional identity value (course code, seat no): absent or blank
/// stays `None` — never invented — but a printed value carrying
/// control characters is drift, exactly as a required identity is
/// refused by `MockRow::require_identity`. The course code joins this
/// row to the exam schedule / registered courses and the seat no is
/// the one recon-verified column; storing a control-laden value would
/// file the row under an identity nothing can join on and pour raw
/// controls into logs via `Debug`. The value is never echoed in the
/// error.
fn optional_identity(row: &MockRow, key: &str) -> ErpResult<Option<String>> {
    match row.get(key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-{key} identity contains control characters"),
        )),
        Some(value) => Ok(Some(value.to_string())),
    }
}

/// Label tokens that name an exam-fee/payment column. Token matching
/// (not substring) keeps innocent labels such as `Feedback` or a
/// `Due Date` intact. Mirrors the EXAM REGISTRATION grid's rule; a
/// shared helper belongs in `mock_html` when that file is next
/// touched, so the two lists cannot drift apart silently.
const PAYMENT_LABEL_TOKENS: &[&str] = &[
    "fee",
    "fees",
    "payment",
    "payments",
    "pay",
    "payable",
    "paid",
    "unpaid",
    "receipt",
    "receipts",
    "transaction",
    "transactions",
    "gateway",
    "checkout",
    "upi",
    "hdfc",
    "razorpay",
    "paytm",
    "phonepe",
    "gpay",
    "billing",
    "invoice",
    "amount",
    "balance",
];

/// Compact (separator-free) label shapes token matching would miss,
/// e.g. `OnlinePayment`, `PayNow`, `TotalDue`.
const PAYMENT_COMPACT_SHAPES: &[&str] = &[
    "payment",
    "paynow",
    "payfee",
    "feepay",
    "payonline",
    "onlinepay",
    "checkout",
    "gateway",
    "totaldue",
    "amountdue",
    "feedue",
    "feepaid",
];

fn tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn compact(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// True when free text names a payment state/action rather than card
/// data (`Fee Paid`, `Payment Pending`, `Pay Now`).
fn is_payment_text(text: &str) -> bool {
    let compact = compact(text);
    PAYMENT_COMPACT_SHAPES
        .iter()
        .any(|shape| compact.contains(shape))
        || tokens(text)
            .iter()
            .any(|token| PAYMENT_LABEL_TOKENS.contains(&token.as_str()))
}

/// True when a generic field is an exam-fee/payment column, a pay
/// action/link, or a payment state hiding under a neutral label
/// (`Remarks=Fee paid`), and so must not reach the cache. The one
/// exception is a subject label: a course named "Payment Systems"
/// is ordinary subject matter, not a payment surface.
fn is_payment_field(field: &LabelValue) -> bool {
    if is_payment_text(&field.label) {
        return true;
    }
    if !is_payment_text(&field.value) {
        return false;
    }
    !tokens(&field.label).iter().any(|token| {
        matches!(
            token.as_str(),
            "course" | "subject" | "paper" | "exam" | "title" | "name"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_row_is_drift_not_a_card() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\"></tr>";
        assert!(parse_admit_card(html, 0).is_err());
        // Labels with every value blank are still a blank card.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Centre=;Seat=  \"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "blank extra must fail");
        // A payment field alone is not a card: it is stripped, and
        // the row left behind is blank drift, not a cached card.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Fee Paid=Yes\"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "payment-only must fail");
        // Generic-only columns still parse: the column set is unverified.
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-fields=\"Centre=Mock Hall\"></tr>";
        let data = parse_admit_card(html, 0).expect("extra-only row parses");
        assert_eq!(data.rows[0].extra.len(), 1);
    }

    #[test]
    fn payment_fields_are_stripped_and_identity_controls_refused() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-seat-no=\"M-42\" \
                    data-fields=\"Centre=Mock Hall;Pay Now=Online\"></tr>";
        let data = parse_admit_card(html, 0).expect("seat row parses");
        assert_eq!(data.rows[0].extra.len(), 1);
        assert_eq!(data.rows[0].extra[0].label, "Centre");

        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"admit-card-row\" \
                    data-code=\"MOCK\u{1}301\" data-seat-no=\"M-42\"></tr>";
        assert!(parse_admit_card(html, 0).is_err(), "control code must fail");
    }
}
