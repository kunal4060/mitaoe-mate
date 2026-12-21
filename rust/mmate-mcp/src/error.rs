//! Error taxonomy for tool calls (PLAN.md section 4e honesty rules).
//!
//! A tool failure is returned as an MCP tool result with `isError: true`
//! and a structured `{ kind, message, retryable, action }` payload — never
//! as empty or zeroed data. In particular a parser-drift or session-expired
//! failure must not be disguised as "0% attendance" or an empty list.

use serde::Serialize;

/// Everything a [`crate::core::CoreData`] implementation (or the consent
/// gate) can refuse a read with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreError {
    /// No client consent scope covers this read (per-student, per-client,
    /// revocable; PLAN.md section 4e consent gate).
    ConsentRequired { client_id: String },
    /// The ERP session is gone. The student must re-login and solve the
    /// captcha themselves; nothing is ever replayed silently (section 5).
    SessionExpired,
    /// A page that previously parsed no longer matches its expected layout.
    /// Last-good cache is kept by the core; the tool reports drift instead
    /// of serving numbers it cannot trust.
    ParserDrift { page: String, detail: String },
    /// The data legitimately does not exist yet (e.g. results before the
    /// ERP posts them, hostel fees before a non-payment read source is
    /// verified). Distinct from drift: nothing is broken.
    NotAvailable { what: String },
    /// The caller passed arguments the tool does not accept.
    InvalidArgument { detail: String },
    /// Anything else; message must never contain credentials, cookies,
    /// session tokens or encrypted ERP URLs.
    Internal { detail: String },
}

impl CoreError {
    /// Stable machine-readable kind, safe for clients to branch on.
    pub fn kind(&self) -> &'static str {
        match self {
            CoreError::ConsentRequired { .. } => "consent_required",
            CoreError::SessionExpired => "session_expired",
            CoreError::ParserDrift { .. } => "parser_drift",
            CoreError::NotAvailable { .. } => "not_available",
            CoreError::InvalidArgument { .. } => "invalid_argument",
            CoreError::Internal { .. } => "internal",
        }
    }

    /// Whether retrying the same call could succeed without human action.
    /// Session/consent/drift failures are never auto-retried: retrying a
    /// dead session is exactly the lockout hazard of PLAN.md section 5.
    pub fn retryable(&self) -> bool {
        matches!(self, CoreError::Internal { .. })
    }

    /// Plain-language next step for the student/client.
    pub fn action(&self) -> &'static str {
        match self {
            CoreError::ConsentRequired { .. } => {
                "Ask the student to grant this client read consent, then retry."
            }
            CoreError::SessionExpired => {
                "Ask the student to log in to the ERP again (they solve the captcha); \
                 do not retry until they confirm."
            }
            CoreError::ParserDrift { .. } => {
                "The ERP layout may have changed. Verify in the ERP portal; \
                 do not present cached numbers as current."
            }
            CoreError::NotAvailable { .. } => "Nothing to do: the ERP has not published this yet.",
            CoreError::InvalidArgument { .. } => "Fix the tool arguments and retry.",
            CoreError::Internal { .. } => "Retry once; if it persists, report it.",
        }
    }

    pub fn message(&self) -> String {
        match self {
            CoreError::ConsentRequired { client_id } => {
                format!("client '{client_id}' has no read consent from the student")
            }
            CoreError::SessionExpired => "ERP session expired".to_string(),
            CoreError::ParserDrift { page, detail } => {
                format!("parser drift on {page}: {detail}")
            }
            CoreError::NotAvailable { what } => format!("{what} is not available yet"),
            CoreError::InvalidArgument { detail } => detail.clone(),
            CoreError::Internal { detail } => detail.clone(),
        }
    }

    /// The structured payload embedded in the MCP tool result.
    pub fn to_payload(&self) -> ErrorPayload {
        ErrorPayload {
            kind: self.kind(),
            message: self.message(),
            retryable: self.retryable(),
            action: self.action(),
        }
    }
}

impl std::fmt::Display for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.kind(), self.message())
    }
}

impl std::error::Error for CoreError {}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorPayload {
    pub kind: &'static str,
    pub message: String,
    pub retryable: bool,
    pub action: &'static str,
}
