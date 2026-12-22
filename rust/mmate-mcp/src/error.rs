//! Error taxonomy for tool calls (PLAN.md section 4e honesty rules).
//!
//! A tool failure is returned as an MCP tool result with `isError: true`
//! and a structured `{ kind, message, retryable, action }` payload — never
//! as empty or zeroed data. In particular a parser-drift or session-expired
//! failure must not be disguised as "0% attendance" or an empty list.

use serde::Serialize;

use crate::consent::is_unsafe_display_char;

/// Bound and sanitise a core-supplied string before it reaches the MCP
/// client, a transcript or a log. Core error details are the one echo
/// path that was neither capped nor control-stripped: a buggy core
/// returning a megabyte detail (or one carrying newlines/bidi marks)
/// would pin memory in the client and forge log lines. This does not
/// redact secrets — the contract that details never contain
/// credentials, cookies or tokens still stands — it only bounds size
/// and display safety, like every client-controlled echo in the server.
fn bounded(raw: &str) -> String {
    const MAX_CHARS: usize = 512;
    // Ellipsis iff displayable content was actually cut. Counting the
    // raw string instead appended '…' to short messages padded with
    // >512 stripped controls (claiming truncation that never
    // happened) and rescanned the whole detail just to decide.
    let mut displayable = raw.chars().filter(|c| !is_unsafe_display_char(*c));
    let mut out: String = displayable.by_ref().take(MAX_CHARS).collect();
    if displayable.next().is_some() {
        out.push('…');
    }
    out
}

/// Everything a [`crate::core::CoreData`] implementation (or the consent
/// gate) can refuse a read with.
#[derive(Clone, PartialEq, Eq)]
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
    /// The local ERP cache cannot answer this read: no envelope yet
    /// (the app has not synced this page), a corrupt / wrong-page /
    /// wrong-schema / wrong-term envelope, an unreadable cache file,
    /// or no current term configured for a term-scoped page. This is
    /// the cache-backed core's honest "unavailable" — never replaced
    /// by mock data, empty lists or zeroed numbers, and distinct from
    /// [`CoreError::NotAvailable`] (the ERP itself has not published
    /// the data). `detail` never carries a filesystem path (it can
    /// contain the student's username) or payload content.
    CacheUnavailable { what: String, detail: String },
    /// The caller passed arguments the tool does not accept.
    InvalidArgument { detail: String },
    /// Anything else; message must never contain credentials, cookies,
    /// session tokens or encrypted ERP URLs.
    Internal { detail: String },
}

/// Bounded like [`CoreError::message`]: the derived form printed
/// the raw detail/client id unbounded, so a stray `{:?}` in a log
/// could pin megabytes and forge lines the message path strips.
impl std::fmt::Debug for CoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreError")
            .field("kind", &self.kind())
            .field("message", &self.message())
            .finish()
    }
}

impl CoreError {
    /// Stable machine-readable kind, safe for clients to branch on.
    pub fn kind(&self) -> &'static str {
        match self {
            CoreError::ConsentRequired { .. } => "consent_required",
            CoreError::SessionExpired => "session_expired",
            CoreError::ParserDrift { .. } => "parser_drift",
            CoreError::NotAvailable { .. } => "not_available",
            CoreError::CacheUnavailable { .. } => "cache_unavailable",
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
            CoreError::CacheUnavailable { .. } => {
                "Ask the student to open MITAOE Mate and sync (or check the \
                 cache directory and term this server was started with), then \
                 retry. Do not present mock, empty or zeroed data instead."
            }
            CoreError::InvalidArgument { .. } => "Fix the tool arguments and retry.",
            CoreError::Internal { .. } => "Retry once; if it persists, report it.",
        }
    }

    pub fn message(&self) -> String {
        match self {
            CoreError::ConsentRequired { client_id } => {
                format!(
                    "client '{}' has no read consent from the student",
                    bounded(client_id)
                )
            }
            CoreError::SessionExpired => "ERP session expired".to_string(),
            CoreError::ParserDrift { page, detail } => {
                format!("parser drift on {}: {}", bounded(page), bounded(detail))
            }
            CoreError::NotAvailable { what } => {
                format!("{} is not available yet", bounded(what))
            }
            CoreError::CacheUnavailable { what, detail } => format!(
                "{} is not available from the local cache: {}",
                bounded(what),
                bounded(detail)
            ),
            CoreError::InvalidArgument { detail } => bounded(detail),
            CoreError::Internal { detail } => bounded(detail),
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
