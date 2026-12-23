//! Platform I/O boundary value types: HTTP, account-proof WebSockets, Keystore secrets and cleanup hooks.

use std::fmt;

const REDACTED: &str = "[REDACTED]";

/// One HTTP header; a name can repeat (`Set-Cookie`).
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Header {
    pub name: String,
    pub value: String,
}

/// One HTTP hop, headers final: the transport adds no cookies and follows no redirects.
/// No `Debug`: headers carry cookies, the body a password or OTP.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct HttpRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Vec<u8>,
    /// The whole hop, body included.
    pub timeout_ms: u32,
    pub connect_timeout_ms: u32,
    /// A download: write the body to this file (created or truncated) and answer with
    /// [`HttpResponse::saved_size`] and no body.
    pub download_to: Option<String>,
}

/// The HTTP answer as it came (a 3xx too), every header kept, the body decompressed.
/// `url` is the request's. A body past the host's in-memory cap still answers this
/// way — status and headers (`Set-Cookie` above all) intact, `body` truncated to the
/// cap — with the over-cap signal in [`HttpResponse::saved_size`]; it is never a
/// transport error discarding the headers with the body.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<Header>,
    pub url: String,
    pub body: Vec<u8>,
    /// With [`HttpRequest::download_to`] set: the body's size as written to that
    /// file, and `body` is empty. Without it: `Some(n)` is the typed over-cap
    /// signal — the body passed the host's in-memory cap, `body` holds only its
    /// truncated prefix, and `n` is how many bytes had been seen when the read
    /// stopped (past the cap; a lower bound on the true size, never drained just
    /// to count it). Consumers must preserve `status`/`headers` (storing any
    /// `Set-Cookie`) before rejecting the truncated body as too large.
    pub saved_size: Option<u64>,
}

/// A transport hop that got no answer; `reason` never holds the URL.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::error)]
pub enum TransportError {
    Timeout {
        reason: String,
    },
    /// No connection: DNS, refused, unreachable.
    Connect {
        reason: String,
    },
    Other {
        reason: String,
    },
}

impl fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Timeout { reason } | Self::Connect { reason } | Self::Other { reason } => {
                formatter.write_str(reason)
            }
        }
    }
}

impl std::error::Error for TransportError {}

#[cfg(feature = "ffi")]
impl From<boltffi::UnexpectedFfiCallbackError> for TransportError {
    fn from(_error: boltffi::UnexpectedFfiCallbackError) -> Self {
        // The callback's message is platform exception text and can embed the
        // request URL (host, path, query); `reason` must never hold it.
        Self::Other {
            reason: "transport callback failed".into(),
        }
    }
}

/// Why a secret seal/open call failed (the Keystore didn't answer); never holds the secret.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::error)]
pub enum SecretError {
    Unavailable { reason: String },
}

impl fmt::Display for SecretError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unavailable { reason } => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for SecretError {}

#[cfg(feature = "ffi")]
impl From<boltffi::UnexpectedFfiCallbackError> for SecretError {
    fn from(_error: boltffi::UnexpectedFfiCallbackError) -> Self {
        // Platform exception text must not ride into logs: `reason` never
        // holds the secret, and the callback message is not ours to vouch for.
        Self::Unavailable {
            reason: "secret callback failed".into(),
        }
    }
}

/// Result of opening a sealed secret through `SecretPort::open`.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum SecretOpen {
    Opened {
        plain: Vec<u8>,
    },
    /// Sealed under another key (restored onto another phone, or key gone after reinstall),
    /// or malformed ciphertext: will never open here.
    WrongKey,
    /// Temporary Keystore failure: the ciphertext stays on disk and may open on the next try.
    Unavailable {
        reason: String,
    },
}

impl fmt::Debug for SecretOpen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Opened { .. } => f.debug_struct("Opened").field("plain", &REDACTED).finish(),
            Self::WrongKey => f.write_str("WrongKey"),
            Self::Unavailable { reason } => f
                .debug_struct("Unavailable")
                .field("reason", reason)
                .finish(),
        }
    }
}

/// Platform-side cleanup actions requested by the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PlatformCleanup {
    ClearWebViewCookies,
    RescheduleBackgroundSync,
    /// The last student's things went: drop what the app shows of them (Gmail, forwarding).
    StudentForgotten,
    /// Forwarding or Gmail may have changed (an address moved, Google refused): read both again.
    MailSourcesChanged,
}

/// One message on the account-proof WebSocket.
/// Manual `Debug`: frames carry the tlsn session / reveal, which may hold
/// cookies, a password or an OTP — length only, never content.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ProofFrame {
    /// The tlsn session, either way.
    Binary { data: Vec<u8> },
    /// The engine's last message: proved, or why not.
    Text { text: String },
}

impl fmt::Debug for ProofFrame {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Binary { data } => f
                .debug_struct("Binary")
                .field("data", &REDACTED)
                .field("data_len", &data.len())
                .finish(),
            Self::Text { text } => f
                .debug_struct("Text")
                .field("text", &REDACTED)
                .field("text_len", &text.len())
                .finish(),
        }
    }
}

/// What opening the account-proof WebSocket gave.
/// Manual `Debug`: the refusal body is server-controlled and may echo
/// credentials — status and body length only, never content.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ProofOpened {
    Open {
        id: u64,
    },
    /// The server refused before the upgrade: its status and `{ code, error }` body.
    Refused {
        status: u16,
        body: Vec<u8>,
    },
}

impl fmt::Debug for ProofOpened {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open { id } => f.debug_struct("Open").field("id", id).finish(),
            Self::Refused { status, body } => f
                .debug_struct("Refused")
                .field("status", status)
                .field("body", &REDACTED)
                .field("body_len", &body.len())
                .finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_open_redacts_plaintext_in_debug() {
        let opened = SecretOpen::Opened {
            plain: b"top-secret-password".to_vec(),
        };
        assert!(!format!("{opened:?}").contains("top-secret-password"));
    }

    #[test]
    fn proof_frame_and_opened_redact_content_in_debug() {
        let secret = "session=abc123; password=hunter2; otp=123456";
        let frames = [
            ProofFrame::Binary {
                data: secret.as_bytes().to_vec(),
            },
            ProofFrame::Text {
                text: secret.to_string(),
            },
        ];
        for frame in &frames {
            let debug = format!("{frame:?}");
            assert!(!debug.contains(secret), "{debug}");
            // Derived `Debug` on `Vec<u8>` leaks the content as a byte list.
            assert!(
                !debug.contains(&format!("{:?}", secret.as_bytes())),
                "{debug}"
            );
            assert!(!debug.contains("hunter2"), "{debug}");
            assert!(debug.contains(REDACTED), "{debug}");
            assert!(debug.contains(&secret.len().to_string()), "{debug}");
        }

        let refused = ProofOpened::Refused {
            status: 401,
            body: secret.as_bytes().to_vec(),
        };
        let debug = format!("{refused:?}");
        assert!(!debug.contains(secret), "{debug}");
        assert!(
            !debug.contains(&format!("{:?}", secret.as_bytes())),
            "{debug}"
        );
        assert!(!debug.contains("hunter2"), "{debug}");
        assert!(debug.contains("401"), "{debug}");
        assert!(debug.contains(REDACTED), "{debug}");
        assert!(debug.contains(&secret.len().to_string()), "{debug}");

        // Non-secret variant stays fully visible.
        assert_eq!(
            format!("{:?}", ProofOpened::Open { id: 42 }),
            "Open { id: 42 }"
        );
    }
}
