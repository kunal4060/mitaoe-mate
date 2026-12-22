//! EXAM REGISTRATION grid parser (Examination menu). Recon-verified: rows
//! carry a status such as `REGISTERED`; other columns ride in `extra`
//! until a populated grid verifies them. Registering is a write action.
//! Mock extraction: see `parsers::mod` docs.
//!
//! The row type has no typed Regular/Backlog field (that kind is typed
//! on the Exam Time Table's `ExamSlot`), so a kind column printed here
//! is preserved verbatim in `extra` rather than dropped or normalised
//! into a guessed value. Exam-fee/payment fields are never carried:
//! payment is permanently out of the app, so a fee/payment column or
//! pay action on this grid is stripped instead of reaching the cache.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{MockRow, PageBudget, mock_page_attr, mock_rows};
use crate::types::{ExamRegistrationData, ExamRegistrationRow, LabelValue};

pub const PAGE: &str = "exam_registration";

/// Row attributes that name the registration kind. The Exam Time Table
/// prints this column as Regular/Backlog (`data-regular-backlog` in
/// the mock encoding); the registration fixture labels it Exam Type.
/// Whichever spelling a capture uses, the value is preserved in
/// `extra` under its printed label — absent stays absent, never a
/// defaulted `Regular`.
const KIND_ATTRS: [(&str, &str); 5] = [
    ("regular-backlog", "Regular/Backlog"),
    ("exam-type", "Exam Type"),
    ("registration-kind", "Registration Kind"),
    ("registration-type", "Registration Type"),
    ("type", "Type"),
];

pub fn parse_exam_registration(
    html: &str,
    fetched_at_unix: u64,
) -> ErpResult<ExamRegistrationData> {
    let mut budget = PageBudget::new();
    let mut rows = Vec::new();
    for row in mock_rows(PAGE, html, "exam-registration-row", &mut budget)? {
        // Status is the one recon-verified column: a row without it
        // is column drift, and defaulting it to `None` would read
        // downstream as "not registered" (`is_registered` false).
        let status = row.require(PAGE, "status")?.to_string();
        // A payment state is not a registration status. Surfacing it
        // would put an exam-fee payment surface in the cache, and
        // rewriting it to a guessed registration state would invent
        // data — so it is loud drift, keeping the previous cache.
        if is_payment_text(&status) {
            return Err(ErpError::layout(
                PAGE,
                "exam registration status is a payment state, not a registration status",
            ));
        }
        let mut extra = row.fields(PAGE, &mut budget)?;
        extra.retain(|field| !is_payment_field(field));
        for (attr, label) in KIND_ATTRS {
            if let Some(value) = row.get(attr)
                && !is_payment_text(value)
            {
                extra.push(LabelValue {
                    label: label.to_string(),
                    value: value.to_string(),
                });
            }
        }
        rows.push(ExamRegistrationRow {
            course_code: optional_identity(&row, "code")?,
            course_name: row.opt_string("course"),
            semester: optional_identity(&row, "semester")?,
            status: Some(status),
            extra,
        });
    }
    Ok(ExamRegistrationData {
        semester: optional_page_identity(html, "semester")?,
        session: optional_page_identity(html, "session")?,
        rows,
        fetched_at_unix,
    })
}

/// An optional identity value (course code, semester): absent or
/// blank stays `None` — never invented — but a printed value carrying
/// control characters is drift, exactly as a required identity is
/// refused by `MockRow::require_identity`. The value is never echoed
/// in the error.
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

/// Page-level counterpart of [`optional_identity`] for the term
/// identity (semester/session) the cache is filed under.
fn optional_page_identity(html: &str, key: &str) -> ErpResult<Option<String>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-mock-{key} identity contains control characters"),
        )),
        Some(value) => Ok(Some(value)),
    }
}

/// Label tokens that name an exam-fee/payment column. Token matching
/// (not substring) keeps innocent labels such as `Feedback` or a
/// registration `Due Date` intact.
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

/// True when free text names a payment state/action rather than a
/// registration state or kind (`Fee Paid`, `Payment Pending`,
/// `Pay Now`). Used for the typed status and kind values, where the
/// whole value is the state — never for course names, where a word
/// like "Payment" is ordinary subject matter.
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
    fn row_without_status_is_drift_not_unregistered() {
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-code=\"MOCK301\"></tr>";
        assert!(parse_exam_registration(html, 0).is_err());
        let html = "<!-- MOCK FIXTURE --><tr data-mock-row=\"exam-registration-row\" \
                    data-status=\"REGISTERED\"></tr>";
        let data = parse_exam_registration(html, 0).expect("status row parses");
        assert!(data.rows[0].is_registered());
    }
}
