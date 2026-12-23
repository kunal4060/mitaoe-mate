//! The HTTP transport seam: one hop in, one hop out.
//!
//! The client owns the session dance (cookies, redirects, login
//! classification); a transport owns exactly one request/response
//! exchange. The contract, from `erp-proto::http` and
//! `docs/PHASE-F-AUTH-DESIGN.md` §3/§8:
//!
//! - **Never follow redirects.** A 3xx returns as-is with its
//!   `Location` and every `Set-Cookie`, so the client sees each step
//!   of the login dance and can refuse an off-host hop.
//! - **No cookie store.** The client's host-pinned jar is the only
//!   jar; the transport sends the `Cookie` header it is given and
//!   surfaces raw `Set-Cookie` values back.
//! - **Enforce the body cap while streaming.** Reject an over-cap
//!   `Content-Length` up front and abort the read as soon as streamed
//!   bytes pass `body_limit` — never buffer unbounded, then check.
//! - **Never retry.** One call is one send, whatever
//!   [`Request::retry`] says; retry policy belongs to the client,
//!   and a login POST is sent exactly once per attempt permit.
//! - **Classify failure honestly.** [`TransportErrorKind::NeverSent`]
//!   means no request bytes left the device (DNS/connect/TLS
//!   handshake failure): a login attempt that never sent consumes no
//!   credential budget. Anything after bytes may have left — timeout
//!   waiting for the answer, connection dropped mid-response — is
//!   [`TransportErrorKind::SentUnknown`]: the ERP may have counted
//!   the attempt, so the gate treats it as abandoned (base
//!   cooldown), never as a free retry (PHASE-F §3.2.3).
//! - **Error text carries no secrets**: no URL path/query (paths are
//!   session-encrypted hrefs), no headers, no body.

use std::fmt;
use std::future::Future;

use erp_proto::http::{Request, Response};

/// How a hop failed, at the granularity the attempt gate needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransportErrorKind {
    /// No request bytes left the device (DNS, connect refused, TLS
    /// handshake). Safe to treat as "the attempt never happened".
    NeverSent,
    /// The request may have reached the ERP but the outcome is
    /// unknown (timeout, dropped connection, unreadable response).
    /// For a login POST the ERP may have counted it.
    SentUnknown,
    /// The response body passed the cap for this fetch kind and the
    /// read was aborted. The ERP did answer, so for a login POST
    /// the attempt was counted even though the answer is unusable.
    TooLarge,
    /// The request itself could not be formed (bad URL). Nothing
    /// was sent; this is a client bug, not an ERP signal.
    InvalidRequest,
}

/// One failed hop. `message` is transport diagnostics with no URL
/// path/query, header or body content (see module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    pub kind: TransportErrorKind,
    pub message: String,
}

impl TransportError {
    pub fn new(kind: TransportErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }

    pub fn never_sent(message: impl Into<String>) -> Self {
        Self::new(TransportErrorKind::NeverSent, message)
    }

    pub fn sent_unknown(message: impl Into<String>) -> Self {
        Self::new(TransportErrorKind::SentUnknown, message)
    }
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "transport {:?}: {}", self.kind, self.message)
    }
}

impl std::error::Error for TransportError {}

/// One HTTP hop. Implementations: [`crate::ReqwestTransport`]
/// (feature `reqwest`), the phone's `HttpURLConnection` (default) /
/// opt-in `HttpEngine`/Cronet (API 34+) bridge through FFI, and
/// [`crate::mock::ScriptedTransport`] in tests (feature
/// `test-util`).
///
/// `body_limit` is the cap for this fetch kind
/// (`erp_proto::http::MAX_*_BYTES`); see module docs for the
/// streaming-enforcement contract.
pub trait Transport: Send + Sync {
    fn send(
        &self,
        request: Request,
        body_limit: usize,
    ) -> impl Future<Output = Result<Response, TransportError>> + Send;
}
