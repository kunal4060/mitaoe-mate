//! Student Information parser (Academic menu). Identity fields are typed;
//! anything else the ERP shows rides in `extra` verbatim until verified —
//! except payment and credential fields, which never reach the cache:
//! payment is permanently out of the app (docs/ERP-DATA-LAYER.md), and a
//! secret printed on a drifted or hostile page must not be stored or
//! logged. Mock extraction: see `parsers::mod` docs.
//!
//! Typed identity/contact values carrying control characters are layout
//! drift (the value is never echoed in the error), as in
//! `exam_registration`. An absent, blank or conflicting optional value
//! stays `None` — never invented, never first-wins; a missing, blank or
//! conflicting name is drift, since a profile without a name is not a
//! profile to cache.

use crate::error::{ErpError, ErpResult};
use crate::parsers::mock_html::{PageBudget, mock_page_attr, parse_fields, require_mock_marker};
use crate::types::StudentProfile;

pub const PAGE: &str = "profile";

pub fn parse_profile(html: &str, fetched_at_unix: u64) -> ErpResult<StudentProfile> {
    require_mock_marker(PAGE, html)?;
    let name = required_identity(html, "name")?;
    let mut budget = PageBudget::new();
    let mut extra = parse_fields(PAGE, mock_page_attr(html, "fields").as_deref(), &mut budget)?;
    extra.retain(|field| !is_stripped_field(&field.label));
    Ok(StudentProfile {
        name,
        prn: optional_identity(html, "prn")?,
        programme: optional_identity(html, "programme")?,
        branch: optional_identity(html, "branch")?,
        semester: optional_identity(html, "semester")?,
        division: optional_identity(html, "division")?,
        batch: optional_identity(html, "batch")?,
        email: optional_identity(html, "email")?,
        phone: optional_identity(html, "phone")?,
        extra,
        fetched_at_unix,
    })
}

/// The required identity value (the student's name): present, and free
/// of control characters. The value itself is never echoed in an error.
fn required_identity(html: &str, key: &str) -> ErpResult<String> {
    optional_identity(html, key)?
        .ok_or_else(|| ErpError::layout(PAGE, format!("profile missing data-mock-{key}")))
}

/// An optional identity/contact value: absent, blank or conflicting
/// stays `None` (the shared page-attribute reader withholds ambiguous
/// duplicates rather than picking first), but a printed value carrying
/// control characters is drift — storing it would pour raw controls
/// into the cache and any log that prints it. The value itself is
/// never echoed in the error.
fn optional_identity(html: &str, key: &str) -> ErpResult<Option<String>> {
    match mock_page_attr(html, key) {
        None => Ok(None),
        Some(value) if value.chars().any(char::is_control) => Err(ErpError::layout(
            PAGE,
            format!("data-mock-{key} identity contains control characters"),
        )),
        Some(value) => Ok(Some(value)),
    }
}

/// Label tokens that name a payment or credential column. Token
/// matching (not substring) keeps innocent labels intact: `Feedback`
/// is not a fee, `Secretary` is not a secret, and a postal `PIN` is
/// not a credential. Payment tokens mirror `exam_registration`, whose
/// generic `extra` strips the same columns.
const STRIPPED_LABEL_TOKENS: &[&str] = &[
    // Payment: permanently out of the app, never cached.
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
    // Credentials/secrets: never stored, never logged.
    "password",
    "passwd",
    "passphrase",
    "passcode",
    "otp",
    "totp",
    "secret",
    "token",
    "credential",
    "credentials",
];

/// Adjacent label-token pairs that name a credential key (`API Key`,
/// `Private Key`, …). A bare `Key` label is not stripped on its own.
const STRIPPED_LABEL_PAIRS: &[(&str, &str)] = &[
    ("api", "key"),
    ("private", "key"),
    ("access", "key"),
    ("secret", "key"),
    ("auth", "key"),
];

/// Glued spellings with no token boundary (`UserPassword`, `apiKey`).
/// Only long, unambiguous markers are substring-matched on the
/// alphanumeric-only label, so short markers cannot false-positive
/// inside innocent words (`Footpath` contains `otp`).
const STRIPPED_LABEL_MARKERS: &[&str] = &[
    "password",
    "passphrase",
    "passcode",
    "credential",
    "apikey",
    "privatekey",
    "accesskey",
    "secretkey",
];

fn is_stripped_field(label: &str) -> bool {
    let tokens: Vec<String> = label
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    if tokens
        .iter()
        .any(|token| STRIPPED_LABEL_TOKENS.contains(&token.as_str()))
    {
        return true;
    }
    if tokens.windows(2).any(|pair| {
        matches!(pair, [first, second]
            if STRIPPED_LABEL_PAIRS.contains(&(first.as_str(), second.as_str())))
    }) {
        return true;
    }
    let glued: String = tokens.concat();
    STRIPPED_LABEL_MARKERS
        .iter()
        .any(|marker| glued.contains(marker))
}
