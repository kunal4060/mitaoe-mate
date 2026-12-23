//! Transport-agnostic Google OAuth2 and Gmail REST client for ERP's sign-in
//! OTP. Shared by the phone app (`mmate-core`, over `HttpURLConnection`
//! by default / opt-in `HttpEngine`/Cronet on API 34+) and the server
//! engine (`erp-engine`, over `reqwest`), so both refresh tokens, search for
//! the newest mail from [`SENDER`], parse the 6-digit code via
//! `page_proto::gmail`, and trash or mark-read the email the exact same way.
//!
//! Tokens, refresh tokens, client secrets, auth codes and OTP codes are never
//! stored or logged here.

use std::collections::HashSet;
use std::fmt;
use std::sync::Arc;
#[cfg(feature = "reqwest")]
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use serde::Deserialize;
use serde_json::Value;

use crate::client::{Hop, Transport, TransportError};
use crate::clock::ErpClock;
/// The OTP and forwarding-confirmation mail parser, always available.
pub use page_proto::gmail::{
    Body, GMAIL_FORWARDING_SENDER, GmailConfirm, Header, Message, Part, SENDER,
    first_six_digit_code, gmail_confirm, otp,
};

/// Gmail REST API base for the authenticated user.
pub const API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";
/// Google OAuth2 token endpoint (authorization code exchange and refresh).
pub const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Google OAuth2 token revocation endpoint.
pub const REVOKE_URL: &str = "https://oauth2.googleapis.com/revoke";

/// Tolerance for clock differences between ERP, Gmail and the client.
pub const CLOCK_SLACK_SECS: u64 = 30;

const POLL_EVERY: Duration = Duration::from_secs(3);
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(15);
const DEFAULT_EXPIRES_IN_SECS: u64 = 3600;
const NETWORK: &str = "rust.network";

/// Gmail access lent for one operation. No `Debug`: it holds a token.
#[derive(Deserialize)]
pub struct GmailAccess {
    pub access_token: String,
    /// Trash the OTP email once read (the app's "Delete After Reading");
    /// otherwise it is only marked read.
    #[serde(default)]
    pub delete_after_reading: bool,
    /// Unix seconds when the access token expires, if known. Waiting stops
    /// before this instead of polling with a dead token.
    #[serde(default)]
    pub expires_at: Option<u64>,
}

impl GmailAccess {
    /// True when the token is expired or will be within `margin` at `now_unix`.
    pub fn expires_within_at(&self, now_unix: u64, margin: Duration) -> bool {
        self.expires_at.is_some_and(|expires_at| {
            expires_at
                <= now_unix.saturating_add(
                    margin
                        .as_secs()
                        .saturating_add(u64::from(margin.subsec_nanos() > 0)),
                )
        })
    }

    /// True when the token is expired or will be within `margin`.
    pub fn expires_within(&self, margin: Duration) -> bool {
        self.expires_within_at(crate::now_unix(), margin)
    }
}

/// An OTP found in the mailbox. `Debug` omits the code.
#[derive(Clone, PartialEq, Eq)]
pub struct GmailOtp {
    pub code: String,
    /// Gmail message id, so a code ERP rejects is not tried again.
    pub message_id: String,
}

impl fmt::Debug for GmailOtp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GmailOtp")
            .field("message_id", &self.message_id)
            .finish_non_exhaustive()
    }
}

/// Reply from Google's OAuth2 token endpoint for an authorization code.
/// No `Debug`: it holds tokens.
pub struct TokenExchange {
    pub access_token: String,
    pub refresh_token: String,
    pub expires_in_secs: u64,
    pub refresh_token_expires_in_secs: Option<u64>,
    pub scope: String,
    pub id_token: Option<String>,
}

/// Fresh access token minted by Google's OAuth2 token endpoint.
/// No `Debug`: it holds an access token.
pub struct RefreshedToken {
    pub access_token: String,
    pub expires_in_secs: u64,
}

/// Error from a Gmail REST or Google OAuth2 HTTP request. Never contains
/// tokens, secrets, emails or OTP codes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GmailApiError {
    /// Connection failed (DNS, refused, unreachable); worth retrying while
    /// waiting for network connectivity.
    Unreachable(String),
    /// Transport timeout or other I/O failure.
    Transport(String),
    /// HTTP 401, or the access token is already expired.
    Unauthorized,
    /// HTTP 403; carries Google's `error.status` when present, else `"403"`.
    Forbidden { status: String },
    /// OAuth2 `invalid_grant`: refresh token revoked, expired or mismatched.
    InvalidGrant,
    /// OAuth2 `invalid_client`: unknown or misconfigured OAuth client.
    InvalidClient,
    /// Any other non-2xx HTTP response, with Google's `error` code if present.
    Http { status: u16, error: Option<String> },
    /// 2xx response had invalid JSON or missed a required field.
    Malformed(&'static str),
}

impl fmt::Display for GmailApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreachable(reason) | Self::Transport(reason) => f.write_str(reason),
            Self::Unauthorized => f.write_str("HTTP 401"),
            Self::Forbidden { status } => write!(f, "HTTP 403, {status}"),
            Self::InvalidGrant => f.write_str("invalid_grant"),
            Self::InvalidClient => f.write_str("invalid_client"),
            Self::Http { status, error } => {
                let code = error.as_deref().unwrap_or("no error code");
                write!(f, "HTTP {status}, {code}")
            }
            Self::Malformed(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for GmailApiError {}

/// Why no OTP came back. Never includes the token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GmailOtpError {
    /// Gmail rejected the token (HTTP 401) or it expired: refresh it and
    /// try again.
    Unauthorized,
    /// Gmail refused access (HTTP 403): missing scope, or the Gmail API is
    /// not enabled for the OAuth client.
    Forbidden,
    /// No matching email arrived before the deadline.
    NotFound,
    Unavailable,
}

impl GmailOtpError {
    /// Stable machine-readable name, used in API replies and FFI errors.
    pub fn code(self) -> &'static str {
        match self {
            Self::Unauthorized => "gmail_unauthorized",
            Self::Forbidden => "gmail_forbidden",
            Self::NotFound => "gmail_otp_not_found",
            Self::Unavailable => "gmail_unavailable",
        }
    }
}

impl From<GmailApiError> for GmailOtpError {
    fn from(error: GmailApiError) -> Self {
        match error {
            GmailApiError::Unauthorized => Self::Unauthorized,
            GmailApiError::Forbidden { .. } => Self::Forbidden,
            GmailApiError::Unreachable(_)
            | GmailApiError::Transport(_)
            | GmailApiError::InvalidGrant
            | GmailApiError::InvalidClient
            | GmailApiError::Http { .. }
            | GmailApiError::Malformed(_) => Self::Unavailable,
        }
    }
}

/// Transport-agnostic client for Google OAuth2 and the Gmail REST API.
#[derive(Clone)]
pub struct GmailClient {
    transport: Arc<dyn Transport>,
    clock: Option<Arc<dyn ErpClock>>,
    token_url: String,
    timeout: Duration,
}

impl fmt::Debug for GmailClient {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Scheme and host only: an unchecked token-url override may carry
        // userinfo or a query secret, and clients get logged.
        let origin = page_proto::http::url_parts(&self.token_url)
            .map(|(scheme, host, _)| format!("{scheme}://{host}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        formatter
            .debug_struct("GmailClient")
            .field("transport", &self.transport)
            .field("custom_clock", &self.clock.is_some())
            .field("token_url", &origin)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl GmailClient {
    /// Builds a client backed by any [`Transport`].
    pub fn new(transport: Arc<dyn Transport>) -> Self {
        Self {
            transport,
            clock: None,
            token_url: TOKEN_URL.to_owned(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Builds a client backed by a `reqwest::Client`.
    #[cfg(feature = "reqwest")]
    pub fn from_reqwest(client: reqwest::Client) -> Self {
        Self::new(crate::client::reqwest_transport(client))
    }

    /// Overrides the OAuth2 token endpoint URL (for tests).
    pub fn with_token_url(mut self, url: impl Into<String>) -> Self {
        self.token_url = url.into();
        self
    }

    /// Sets the per-request HTTP and connect timeout. A zero timeout is
    /// ignored (it would fail every request at once, not mean "no timeout").
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        if !timeout.is_zero() {
            self.timeout = timeout;
        }
        self
    }

    /// Uses `clock` for token expiry checks, polling deadlines and sleeps.
    pub fn with_clock(mut self, clock: Arc<dyn ErpClock>) -> Self {
        self.clock = Some(clock);
        self
    }

    fn now_unix(&self) -> u64 {
        self.clock
            .as_ref()
            .map_or_else(crate::now_unix, |clock| clock.now_unix())
    }

    /// Exchanges an OAuth2 authorization code (with PKCE verifier) for tokens.
    pub async fn exchange_code(
        &self,
        code: &str,
        client_id: &str,
        client_secret: Option<&str>,
        redirect_uri: &str,
        code_verifier: &str,
    ) -> Result<TokenExchange, GmailApiError> {
        #[derive(Deserialize, Default)]
        struct Wire {
            #[serde(default)]
            access_token: String,
            #[serde(default)]
            refresh_token: String,
            expires_in: Option<u64>,
            refresh_token_expires_in: Option<u64>,
            #[serde(default)]
            scope: String,
            id_token: Option<String>,
        }
        let body = self
            .post_form(
                self.checked_token_url()?,
                &[
                    ("code", Some(code)),
                    ("client_id", Some(client_id)),
                    ("client_secret", client_secret),
                    ("redirect_uri", Some(redirect_uri)),
                    ("grant_type", Some("authorization_code")),
                    ("code_verifier", Some(code_verifier)),
                ],
            )
            .await?;
        let wire = serde_json::from_value::<Wire>(body)
            .map_err(|_| GmailApiError::Malformed("token reply had unexpected fields"))?;
        if wire.access_token.trim().is_empty() {
            return Err(GmailApiError::Malformed("no access_token in reply"));
        }
        Ok(TokenExchange {
            access_token: wire.access_token.trim().to_string(),
            // An empty string is no token: storing it would only fail the
            // next refresh as a dead grant instead of "none was issued".
            refresh_token: wire.refresh_token.trim().to_string(),
            expires_in_secs: wire
                .expires_in
                .filter(|&secs| secs > 0)
                .unwrap_or(DEFAULT_EXPIRES_IN_SECS),
            refresh_token_expires_in_secs: wire.refresh_token_expires_in.filter(|&s| s > 0),
            scope: wire.scope,
            id_token: wire
                .id_token
                .map(|token| token.trim().to_string())
                .filter(|token| !token.is_empty()),
        })
    }

    /// Mints a fresh short-lived access token from a refresh token.
    pub async fn refresh_token(
        &self,
        refresh_token: &str,
        client_id: &str,
        client_secret: Option<&str>,
    ) -> Result<RefreshedToken, GmailApiError> {
        let body = self
            .post_form(
                self.checked_token_url()?,
                &[
                    ("refresh_token", Some(refresh_token)),
                    ("client_id", Some(client_id)),
                    ("client_secret", client_secret),
                    ("grant_type", Some("refresh_token")),
                ],
            )
            .await?;
        let access_token = body
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|token| !token.trim().is_empty())
            .ok_or(GmailApiError::Malformed("no access_token in reply"))?
            // Trimmed, as `exchange_code` stores it: a padded token
            // saved verbatim fails every later bearer use that does
            // not trim first.
            .trim()
            .to_owned();
        let expires_in_secs = body
            .get("expires_in")
            .and_then(Value::as_u64)
            .filter(|&secs| secs > 0)
            .unwrap_or(DEFAULT_EXPIRES_IN_SECS);
        Ok(RefreshedToken {
            access_token,
            expires_in_secs,
        })
    }

    /// Revokes an access or refresh token (no-op if empty).
    pub async fn revoke_token(&self, token: &str) -> Result<(), GmailApiError> {
        if token.is_empty() {
            return Ok(());
        }
        let _ = self
            .post_form(REVOKE_URL, &[("token", Some(token))])
            .await?;
        Ok(())
    }

    /// Checks Gmail API access by reading `users/me/profile` and returns
    /// `emailAddress` if present.
    pub async fn profile_email(&self, access_token: &str) -> Result<Option<String>, GmailApiError> {
        let url = format!("{API_BASE}/profile");
        let body = self
            .send_json("GET", &url, Some(access_token), None)
            .await?;
        Ok(body
            .get("emailAddress")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|email| !email.is_empty())
            .map(str::to_owned))
    }

    /// One look at the mailbox: the newest OTP email sent at or after `since_secs`
    /// (unix seconds, caller-owned clock slack), skipping message ids in `tried`.
    pub async fn find_otp(
        &self,
        access_token: &str,
        since_secs: u64,
        tried: &HashSet<String>,
    ) -> Result<Option<GmailOtp>, GmailApiError> {
        // Gmail's `after:` is exclusive, so a mail received in the very
        // second `since_secs` names would be hidden from every poll;
        // ask from one second earlier and let `otp`'s at-or-after check
        // on the message date do the exact filtering.
        let q = format!("from:{SENDER} after:{}", since_secs.saturating_sub(1));
        // Ask for enough that already-tried messages cannot fill the whole
        // page and hide the next candidate forever.
        let max_results = (tried.len() + 10).min(100).to_string();
        let list_url = format!(
            "{API_BASE}/messages?{}",
            encode_query(&[("maxResults", &max_results), ("q", &q)])
        );
        let list = self
            .send_json("GET", &list_url, Some(access_token), None)
            .await?;
        let ids: Vec<String> = list
            .get("messages")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("id").and_then(Value::as_str))
            .filter(|id| !id.is_empty() && !tried.contains(*id))
            .map(str::to_owned)
            .collect();
        let mut seen_ids = HashSet::new();
        let ids: Vec<String> = ids
            .into_iter()
            .filter(|id| seen_ids.insert(id.clone()))
            .collect();

        for id in ids {
            let encoded_id = page_proto::http::url_encode(&id);
            let msg_url = format!("{API_BASE}/messages/{encoded_id}?format=full");
            let raw = match self
                .send_json("GET", &msg_url, Some(access_token), None)
                .await
            {
                Ok(raw) => raw,
                // One deleted/unreadable message must not hide the others;
                // an auth failure still aborts at once.
                Err(
                    error @ (GmailApiError::Unauthorized
                    | GmailApiError::Forbidden { .. }
                    | GmailApiError::Http {
                        status: 403 | 429, ..
                    }),
                ) => {
                    return Err(error);
                }
                Err(_) => continue,
            };
            if let Ok(message) = serde_json::from_value::<Message>(raw)
                && let Some(code) = otp(&message, since_secs)
            {
                return Ok(Some(GmailOtp {
                    code,
                    message_id: id,
                }));
            }
        }
        Ok(None)
    }

    /// One look at the mailbox with expiry checking up front, applying
    /// [`CLOCK_SLACK_SECS`] to `issued_at_secs`.
    pub async fn find_otp_with_access(
        &self,
        access: &GmailAccess,
        issued_at_secs: u64,
        tried: &HashSet<String>,
    ) -> Result<Option<GmailOtp>, GmailOtpError> {
        if access.expires_within_at(self.now_unix(), Duration::from_secs(5)) {
            return Err(GmailOtpError::Unauthorized);
        }
        let since = issued_at_secs.saturating_sub(CLOCK_SLACK_SECS);
        self.find_otp(&access.access_token, since, tried)
            .await
            .map_err(GmailOtpError::from)
    }

    /// Polls with [`Self::find_otp_with_access`] every few seconds until an OTP
    /// shows up or `wait` runs out.
    pub async fn wait_for_otp(
        &self,
        access: &GmailAccess,
        issued_at_secs: u64,
        wait: Duration,
        tried: &HashSet<String>,
    ) -> Result<GmailOtp, GmailOtpError> {
        let deadline_unix = self.clock.as_ref().map(|clock| {
            clock.now_unix().saturating_add(
                wait.as_secs()
                    .saturating_add(u64::from(wait.subsec_nanos() > 0)),
            )
        });
        let deadline = if deadline_unix.is_none() {
            Instant::now().checked_add(wait)
        } else {
            None
        };
        // A transient failure (network blip, Gmail 429/5xx) is retried
        // until the deadline like an empty mailbox; only a refused token
        // ends the wait at once. The last transient error is what the
        // caller hears if the deadline runs out on one.
        let mut last_transient: Option<GmailOtpError>;
        loop {
            match self
                .find_otp_with_access(access, issued_at_secs, tried)
                .await
            {
                Ok(Some(found)) => return Ok(found),
                Ok(None) => last_transient = None,
                Err(error @ (GmailOtpError::Unauthorized | GmailOtpError::Forbidden)) => {
                    return Err(error);
                }
                Err(error) => last_transient = Some(error),
            }
            // Sleep only what is left of the wait, then poll once more at
            // the deadline: giving up when a whole poll interval no
            // longer fits cut a wait that is not a multiple of it short
            // (a 10s wait last looked at 9s; a 1-2s wait never looked
            // again at all).
            if let Some(clock) = &self.clock {
                let remaining = deadline_unix
                    .map(|end| end.saturating_sub(clock.now_unix()))
                    .unwrap_or(u64::MAX);
                if remaining == 0 {
                    return Err(last_transient.unwrap_or(GmailOtpError::NotFound));
                }
                let pause = Duration::from_secs(remaining.min(POLL_EVERY.as_secs()));
                // Stop before the token lapses rather than failing mid-poll.
                if access.expires_within_at(clock.now_unix(), pause + Duration::from_secs(5)) {
                    return Err(GmailOtpError::Unauthorized);
                }
                clock.sleep(pause).await;
            } else {
                let remaining = deadline.map(|end| end.saturating_duration_since(Instant::now()));
                if remaining.is_some_and(|left| left.is_zero()) {
                    return Err(last_transient.unwrap_or(GmailOtpError::NotFound));
                }
                let pause = remaining.map_or(POLL_EVERY, |left| left.min(POLL_EVERY));
                // Stop before the token lapses rather than failing mid-poll.
                if access.expires_within_at(crate::now_unix(), pause + Duration::from_secs(5)) {
                    return Err(GmailOtpError::Unauthorized);
                }
                self.transport.pause(pause).await;
            }
        }
    }

    /// Trashes the message when `delete_after_reading` is true, or removes the
    /// `UNREAD` label otherwise.
    pub async fn tidy_up(
        &self,
        access_token: &str,
        message_id: &str,
        delete_after_reading: bool,
    ) -> Result<(), GmailApiError> {
        let encoded_id = page_proto::http::url_encode(message_id);
        let (url, body) = if delete_after_reading {
            (format!("{API_BASE}/messages/{encoded_id}/trash"), None)
        } else {
            (
                format!("{API_BASE}/messages/{encoded_id}/modify"),
                Some((
                    "application/json",
                    br#"{"removeLabelIds":["UNREAD"]}"#.to_vec(),
                )),
            )
        };
        let _ = self
            .send_json("POST", &url, Some(access_token), body)
            .await?;
        Ok(())
    }

    /// The token endpoint receives the client secret / refresh token, so
    /// an override may only name Google's HTTPS endpoint or a loopback
    /// mock: anything else would hand the grant to a third party (or
    /// send it in cleartext).
    fn checked_token_url(&self) -> Result<&str, GmailApiError> {
        let url = self.token_url.trim();
        let (scheme, rest) = url
            .split_once("://")
            .ok_or(GmailApiError::Malformed("bad token url"))?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        // The port and anything after a bracketed host must be ones the
        // transport will dial as written: `:99999`, `:abc` and
        // `[::1]evil` otherwise pass here and fail on every refresh.
        let valid_port = |port: &str| {
            let significant = port.trim_start_matches('0');
            !significant.is_empty()
                && significant.len() <= 5
                && port.bytes().all(|byte| byte.is_ascii_digit())
                && significant
                    .parse::<u32>()
                    .is_ok_and(|port| (1..=65_535).contains(&port))
        };
        let (host, authority_ok) = match authority.strip_prefix('[') {
            Some(v6) => match v6.split_once(']') {
                Some((host, "")) => (host, true),
                Some((host, rest)) => (host, rest.strip_prefix(':').is_some_and(valid_port)),
                None => ("", false),
            },
            None => match authority.split_once(':') {
                Some((host, port)) => (host, !port.contains(':') && valid_port(port)),
                None => (authority, true),
            },
        };
        let host = host.to_ascii_lowercase();
        // `127.` alone is not loopback: `127.evil.example` is a DNS name,
        // and `127.999.1.1` is no address at all.
        let loopback = host == "localhost"
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
        let ok = authority_ok
            && !authority.contains('@')
            && !url.contains(['?', '#', '\\'])
            && !url.bytes().any(|byte| byte <= b' ' || byte == 0x7f)
            && ((scheme.eq_ignore_ascii_case("https") && host == "oauth2.googleapis.com")
                || (loopback
                    && (scheme.eq_ignore_ascii_case("http")
                        || scheme.eq_ignore_ascii_case("https"))));
        if ok {
            Ok(url)
        } else {
            Err(GmailApiError::Malformed("bad token url"))
        }
    }

    async fn post_form(
        &self,
        url: &str,
        fields: &[(&str, Option<&str>)],
    ) -> Result<Value, GmailApiError> {
        let form = encode_form(fields);
        self.send_json(
            "POST",
            url,
            None,
            Some(("application/x-www-form-urlencoded", form.into_bytes())),
        )
        .await
    }

    async fn send_json(
        &self,
        method: &str,
        url: &str,
        bearer: Option<&str>,
        body: Option<(&str, Vec<u8>)>,
    ) -> Result<Value, GmailApiError> {
        let path = url_path(url);
        let started = Instant::now();
        let mut headers = Vec::new();
        if let Some(token) = bearer {
            let token = token.trim();
            if token.is_empty()
                || !token
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() && byte != b'"')
            {
                return Err(GmailApiError::Unauthorized);
            }
            headers.push(("Authorization".to_owned(), format!("Bearer {token}")));
        }
        let body_bytes = match body {
            Some((content_type, bytes)) => {
                headers.push(("Content-Type".to_owned(), content_type.to_owned()));
                bytes
            }
            None => Vec::new(),
        };
        let hop = Hop {
            method: method.to_owned(),
            url: url.to_owned(),
            headers,
            body: body_bytes,
            timeout: self.timeout,
            connect_timeout: self.timeout,
            download_to: None,
        };
        let response = match self.transport.send(hop).await {
            Ok(response) => response,
            Err(TransportError::Connect(reason)) => {
                log::warn!(target: NETWORK, "gmail {method} {path} connect failed");
                return Err(GmailApiError::Unreachable(reason));
            }
            Err(error) => {
                log::warn!(target: NETWORK, "gmail {method} {path} failed: {error}");
                return Err(GmailApiError::Transport(error.to_string()));
            }
        };
        let status = response.status;
        let bytes = response
            .bytes_limited(8 * 1024 * 1024)
            .await
            .map_err(|error| {
                log::warn!(target: NETWORK, "gmail {method} {path} read failed: {error}");
                GmailApiError::Transport(error.to_string())
            })?;
        log::info!(
            target: NETWORK,
            "gmail {method} {path} {status} {}ms",
            started.elapsed().as_millis()
        );

        if (200..300).contains(&status) {
            if bytes.is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_slice::<Value>(&bytes)
                .map_err(|_| GmailApiError::Malformed("invalid json"));
        }

        let parsed = serde_json::from_slice::<Value>(&bytes).unwrap_or(Value::Null);
        Err(classify_error(status, &parsed))
    }
}

/// A server-supplied error code, kept only when it looks like one: these
/// strings reach logs and API replies, so an endpoint echoing a token or a
/// paragraph must not ride along.
fn error_code(value: Option<&str>) -> Option<String> {
    value
        .filter(|code| {
            !code.is_empty()
                && code.len() <= 64
                && code
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
        })
        .map(str::to_owned)
}

fn classify_error(status: u16, body: &Value) -> GmailApiError {
    // The token endpoint names its failure in the body whatever status
    // carries it (`invalid_client` commonly arrives as 401): checking
    // the status first reported a misconfigured client as an expired
    // token. Gmail API errors carry an object here, never this string,
    // so the string form can only be the OAuth2 one.
    match body.get("error").and_then(Value::as_str) {
        Some("invalid_grant") => return GmailApiError::InvalidGrant,
        Some("invalid_client") => return GmailApiError::InvalidClient,
        _ => {}
    }
    if status == 401 {
        return GmailApiError::Unauthorized;
    }
    if status == 403 {
        let err_status = error_code(
            body.get("error")
                .and_then(|e| e.get("status"))
                .and_then(Value::as_str),
        )
        .unwrap_or_else(|| "403".to_string());
        // Gmail also answers quota/rate limits with 403
        // (`rateLimitExceeded` / `userRateLimitExceeded`, status
        // `RESOURCE_EXHAUSTED`): transient, like a 429, not a refused
        // token — polling must retry it, not give up as Forbidden.
        let reason = body
            .get("error")
            .and_then(|e| e.get("errors"))
            .and_then(Value::as_array)
            .and_then(|errors| errors.first())
            .and_then(|first| first.get("reason"))
            .and_then(Value::as_str);
        if err_status == "RESOURCE_EXHAUSTED"
            || matches!(
                reason,
                Some("rateLimitExceeded" | "userRateLimitExceeded" | "quotaExceeded")
            )
        {
            return GmailApiError::Http {
                status,
                error: error_code(reason).or(Some(err_status)),
            };
        }
        return GmailApiError::Forbidden { status: err_status };
    }
    GmailApiError::Http {
        status,
        error: error_code(body.get("error").and_then(Value::as_str)),
    }
}

/// Encodes URL query parameters (`key=value&...`, space as `%20`).
pub fn encode_query(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for &(key, value) in pairs {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(&page_proto::http::url_encode(key));
        out.push('=');
        out.push_str(&page_proto::http::url_encode(value));
    }
    out
}

fn encode_form(fields: &[(&str, Option<&str>)]) -> String {
    let pairs: Vec<(&str, &str)> = fields
        .iter()
        .filter_map(|&(key, value)| Some((key, value?)))
        .collect();
    page_proto::http::form_encode(&pairs)
}

fn url_path(url: &str) -> &str {
    let without_query = url.split(['?', '#']).next().unwrap_or(url);
    let after_scheme = without_query
        .split_once("://")
        .map_or(without_query, |(_, rest)| rest);
    after_scheme
        .find('/')
        .and_then(|idx| after_scheme.get(idx..))
        .unwrap_or("/")
}

/// A shared `reqwest`-backed [`GmailClient`] for server callers.
#[cfg(feature = "reqwest")]
fn default_client() -> Result<GmailClient, GmailOtpError> {
    static CLIENT: OnceLock<std::sync::Mutex<Option<GmailClient>>> = OnceLock::new();
    let cell = CLIENT.get_or_init(|| std::sync::Mutex::new(None));
    let mut client = cell.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if client.is_none() {
        // A build failure is retried on the next call, not cached forever.
        *client = crate::client::https_client(&[])
            // Never follow a redirect with a token request's body (refresh
            // token, client secret) or a bearer header attached: Google's
            // endpoints answer directly, so a 3xx is an error to classify.
            .redirect(reqwest::redirect::Policy::none())
            .timeout(DEFAULT_TIMEOUT)
            .build()
            .ok()
            .map(GmailClient::from_reqwest);
    }
    client.clone().ok_or(GmailOtpError::Unavailable)
}

/// One look at the mailbox over the shared `reqwest` client: the newest OTP
/// email sent after `issued_at` (unix seconds), skipping message ids in `tried`.
#[cfg(feature = "reqwest")]
pub async fn find_otp(
    access: &GmailAccess,
    issued_at: u64,
    tried: &HashSet<String>,
) -> Result<Option<GmailOtp>, GmailOtpError> {
    if access.expires_within(Duration::from_secs(5)) {
        return Err(GmailOtpError::Unauthorized);
    }
    default_client()?
        .find_otp_with_access(access, issued_at, tried)
        .await
}

/// Polls with [`find_otp`] over the shared `reqwest` client until an OTP shows
/// up or `wait` runs out.
#[cfg(feature = "reqwest")]
pub async fn wait_for_otp(
    access: &GmailAccess,
    issued_at: u64,
    wait: Duration,
    tried: &HashSet<String>,
) -> Result<GmailOtp, GmailOtpError> {
    default_client()?
        .wait_for_otp(access, issued_at, wait, tried)
        .await
}

/// Trashes the message or marks it read, per [`GmailAccess::delete_after_reading`],
/// over the shared `reqwest` client. Best effort.
#[cfg(feature = "reqwest")]
pub async fn tidy_up(access: &GmailAccess, id: &str) {
    let Ok(client) = default_client() else {
        return;
    };
    if let Err(error) = client
        .tidy_up(&access.access_token, id, access.delete_after_reading)
        .await
    {
        log::info!(
            target: NETWORK,
            "gmail POST tidy up OTP email failed: {error}"
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::client::{HopFuture, HopResponse};

    #[derive(Debug, Default)]
    struct MockTransport {
        seen: Mutex<Vec<Hop>>,
        responses: Mutex<VecDeque<Result<HopResponse, TransportError>>>,
        pauses: Mutex<Vec<Duration>>,
    }

    impl MockTransport {
        fn push_json(&self, status: u16, body: Value) {
            self.responses
                .lock()
                .unwrap()
                .push_back(Ok(HopResponse::whole(
                    status,
                    Vec::new(),
                    String::new(),
                    body.to_string().into_bytes(),
                )));
        }

        fn push_empty(&self, status: u16) {
            self.responses
                .lock()
                .unwrap()
                .push_back(Ok(HopResponse::whole(
                    status,
                    Vec::new(),
                    String::new(),
                    Vec::new(),
                )));
        }

        fn push_err(&self, err: TransportError) {
            self.responses.lock().unwrap().push_back(Err(err));
        }
    }

    impl Transport for MockTransport {
        fn send(&self, hop: Hop) -> HopFuture<'_> {
            self.seen.lock().unwrap().push(hop);
            let next = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .unwrap_or_else(|| Err(TransportError::Other("no canned response".into())));
            Box::pin(async move { next })
        }

        fn pause(&self, duration: Duration) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            self.pauses.lock().unwrap().push(duration);
            Box::pin(async {})
        }
    }

    fn encode_b64_url(text: &str) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
        let mut out = String::new();
        for chunk in text.as_bytes().chunks(3) {
            let mut buf = [0_u8; 3];
            buf[..chunk.len()].copy_from_slice(chunk);
            let n = u32::from(buf[0]) << 16 | u32::from(buf[1]) << 8 | u32::from(buf[2]);
            for i in 0..=chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
            }
        }
        out
    }

    fn message_json(id: &str, internal_date_ms: u64, code: &str) -> Value {
        json!({
            "id": id,
            "internalDate": internal_date_ms.to_string(),
            "snippet": "",
            "payload": {
                "headers": [{ "name": "From", "value": "ERP <noreply.sdc@mitaoe.ac.in>" }],
                "body": { "data": encode_b64_url(&format!("Your OTP is {code}")) }
            }
        })
    }

    #[tokio::test]
    async fn expiring_tokens_are_refused_up_front() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());
        let access = GmailAccess {
            access_token: "t".into(),
            delete_after_reading: false,
            expires_at: Some(crate::now_unix() + 2),
        };
        assert!(access.expires_within(Duration::from_secs(5)));
        let result = client
            .find_otp_with_access(&access, 0, &HashSet::new())
            .await;
        assert_eq!(result, Err(GmailOtpError::Unauthorized));
        assert!(transport.seen.lock().unwrap().is_empty());

        let fresh = GmailAccess {
            expires_at: Some(crate::now_unix() + 3600),
            ..access
        };
        assert!(!fresh.expires_within(Duration::from_secs(60)));
    }

    #[tokio::test]
    async fn refresh_token_handles_secret_and_errors() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());

        // With secret
        transport.push_json(
            200,
            json!({ "access_token": " ya29.fresh ", "expires_in": 3599 }),
        );
        let tok = client
            .refresh_token("r1", "cid", Some("csec"))
            .await
            .unwrap();
        assert_eq!(tok.access_token, "ya29.fresh");
        assert_eq!(tok.expires_in_secs, 3599);

        // Without secret
        transport.push_json(200, json!({ "access_token": "ya29.nosec" }));
        let tok2 = client.refresh_token("r1", "cid", None).await.unwrap();
        assert_eq!(tok2.expires_in_secs, 3600);

        {
            let seen = transport.seen.lock().unwrap();
            assert_eq!(seen[0].url, TOKEN_URL);
            let body0 = String::from_utf8_lossy(&seen[0].body);
            assert!(body0.contains("client_secret=csec"));
            let body1 = String::from_utf8_lossy(&seen[1].body);
            assert!(!body1.contains("client_secret="));
        }

        // Error classifications
        transport.push_json(400, json!({ "error": "invalid_grant" }));
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::InvalidGrant)
        );

        transport.push_json(400, json!({ "error": "invalid_client" }));
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::InvalidClient)
        );

        // `invalid_client` commonly arrives as 401; the body's named
        // failure wins over the status, or a misconfigured client is
        // reported as an expired token.
        transport.push_json(401, json!({ "error": "invalid_client" }));
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::InvalidClient)
        );

        transport.push_json(403, json!({ "error": { "status": "PERMISSION_DENIED" } }));
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::Forbidden {
                status: "PERMISSION_DENIED".into()
            })
        );

        transport.push_empty(500);
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::Http {
                status: 500,
                error: None
            })
        );

        transport.push_json(200, json!({ "expires_in": 10 }));
        assert_eq!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::Malformed("no access_token in reply"))
        );

        transport.push_err(TransportError::Connect("dns".into()));
        assert!(matches!(
            client.refresh_token("r", "c", None).await.err(),
            Some(GmailApiError::Unreachable(_))
        ));
    }

    #[tokio::test]
    async fn find_otp_uses_caller_since_and_skips_tried() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());
        let since: u64 = 1_763_700_000;

        transport.push_json(
            200,
            json!({ "messages": [{ "id": "m1" }, { "id": "m2" }, { "id": "m3" }] }),
        );
        // m2 is 10s before since (rejected — find_otp does not subtract extra slack),
        // m3 is at since (accepted).
        transport.push_json(200, message_json("m2", (since - 10) * 1000, "111111"));
        transport.push_json(200, message_json("m3", since * 1000, "654321"));

        let tried: HashSet<String> = ["m1".to_owned()].into_iter().collect();
        let found = client
            .find_otp("ya29.tok", since, &tried)
            .await
            .unwrap()
            .expect("should find m3");
        assert_eq!(found.message_id, "m3");
        assert_eq!(found.code, "654321");
        assert!(!format!("{found:?}").contains("654321"));

        let seen = transport.seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        // `after:` is exclusive in Gmail search, so the query starts a
        // second early; the message-date check keeps it exact.
        assert!(seen[0].url.contains(&format!("after%3A{}", since - 1)));
        assert!(!seen.iter().any(|h| h.url.contains("/messages/m1")));
    }

    #[tokio::test]
    async fn find_otp_with_access_applies_clock_slack() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());
        let issued_at: u64 = 1_763_700_000;

        transport.push_json(200, json!({ "messages": [{ "id": "m1" }] }));
        transport.push_json(200, message_json("m1", (issued_at - 20) * 1000, "654321"));

        let access = GmailAccess {
            access_token: "ya29.tok".into(),
            delete_after_reading: false,
            expires_at: Some(crate::now_unix() + 3600),
        };
        let found = client
            .find_otp_with_access(&access, issued_at, &HashSet::new())
            .await
            .unwrap()
            .expect("should find m1 within slack");
        assert_eq!(found.code, "654321");
        let seen = transport.seen.lock().unwrap();
        assert!(
            seen[0]
                .url
                .contains(&format!("after%3A{}", issued_at - CLOCK_SLACK_SECS - 1))
        );
    }

    #[tokio::test]
    async fn tidy_up_trashes_or_marks_read() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());

        transport.push_empty(200);
        client.tidy_up("tok", "msg-1", true).await.unwrap();

        transport.push_json(200, json!({}));
        client.tidy_up("tok", "msg-2", false).await.unwrap();

        let seen = transport.seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].method, "POST");
        assert!(seen[0].url.ends_with("/messages/msg-1/trash"));
        assert!(seen[0].body.is_empty());

        assert_eq!(seen[1].method, "POST");
        assert!(seen[1].url.ends_with("/messages/msg-2/modify"));
        assert_eq!(
            String::from_utf8_lossy(&seen[1].body),
            r#"{"removeLabelIds":["UNREAD"]}"#
        );
    }

    #[tokio::test]
    async fn wait_for_otp_polls_until_found() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());
        let issued_at: u64 = 1_763_700_000;

        // First poll: empty. Second poll: found.
        transport.push_json(200, json!({ "messages": [] }));
        transport.push_json(200, json!({ "messages": [{ "id": "m1" }] }));
        transport.push_json(200, message_json("m1", issued_at * 1000, "246810"));

        let access = GmailAccess {
            access_token: "ya29.tok".into(),
            delete_after_reading: false,
            expires_at: Some(crate::now_unix() + 3600),
        };
        let found = client
            .wait_for_otp(&access, issued_at, Duration::from_secs(30), &HashSet::new())
            .await
            .unwrap();
        assert_eq!(found.code, "246810");
        assert_eq!(transport.pauses.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn wait_for_otp_retries_a_transient_failure() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());
        let issued_at: u64 = 1_763_700_000;

        // First poll: Gmail 500. Second poll: found. The wait must not
        // give up on the blip.
        transport.push_empty(500);
        transport.push_json(200, json!({ "messages": [{ "id": "m1" }] }));
        transport.push_json(200, message_json("m1", issued_at * 1000, "135790"));

        let access = GmailAccess {
            access_token: "ya29.tok".into(),
            delete_after_reading: false,
            expires_at: Some(crate::now_unix() + 3600),
        };
        let found = client
            .wait_for_otp(&access, issued_at, Duration::from_secs(30), &HashSet::new())
            .await
            .unwrap();
        assert_eq!(found.code, "135790");
        assert_eq!(transport.pauses.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn profile_email_and_revoke() {
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone());

        transport.push_json(200, json!({ "emailAddress": "a@mitaoestudent.ac.in" }));
        let email = client.profile_email("tok").await.unwrap();
        assert_eq!(email.as_deref(), Some("a@mitaoestudent.ac.in"));

        // A blank address is no address, not an identity to compare.
        transport.push_json(200, json!({ "emailAddress": "  " }));
        assert_eq!(client.profile_email("tok").await.unwrap(), None);

        // Empty revoke is a no-op.
        client.revoke_token("").await.unwrap();
        assert_eq!(transport.seen.lock().unwrap().len(), 2);

        transport.push_empty(200);
        client.revoke_token("r-tok").await.unwrap();
        let seen = transport.seen.lock().unwrap();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[2].url, REVOKE_URL);
        assert_eq!(String::from_utf8_lossy(&seen[2].body), "token=r-tok");
    }

    #[tokio::test]
    async fn wait_for_otp_uses_injected_clock_for_expiry_and_sleep() {
        use std::sync::atomic::{AtomicU64, Ordering};

        struct FakeClock {
            now: AtomicU64,
            sleeps: Mutex<Vec<Duration>>,
        }
        impl ErpClock for FakeClock {
            fn now_unix(&self) -> u64 {
                self.now.load(Ordering::SeqCst)
            }
            fn sleep(&self, dur: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
                self.sleeps.lock().unwrap().push(dur);
                self.now.fetch_add(dur.as_secs(), Ordering::SeqCst);
                Box::pin(async {})
            }
        }

        let clock = Arc::new(FakeClock {
            now: AtomicU64::new(1_800_000_000),
            sleeps: Mutex::new(Vec::new()),
        });
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone()).with_clock(clock.clone());
        let issued_at: u64 = 1_800_000_000;

        // First poll empty, second poll finds the OTP after fake clock sleep.
        transport.push_json(200, json!({ "messages": [] }));
        transport.push_json(200, json!({ "messages": [{ "id": "m1" }] }));
        transport.push_json(200, message_json("m1", issued_at * 1000, "998877"));

        let access = GmailAccess {
            access_token: "ya29.tok".into(),
            delete_after_reading: false,
            expires_at: Some(1_800_000_120),
        };
        let found = client
            .wait_for_otp(&access, issued_at, Duration::from_secs(10), &HashSet::new())
            .await
            .unwrap();
        assert_eq!(found.code, "998877");
        assert_eq!(*clock.sleeps.lock().unwrap(), vec![POLL_EVERY]);
        assert!(transport.pauses.lock().unwrap().is_empty());

        // When the fake clock passes expiry, find_otp_with_access refuses up front.
        clock.now.store(1_800_000_116, Ordering::SeqCst);
        let err = client
            .find_otp_with_access(&access, issued_at, &HashSet::new())
            .await
            .unwrap_err();
        assert_eq!(err, GmailOtpError::Unauthorized);
    }

    #[tokio::test]
    async fn wait_for_otp_polls_once_more_at_a_non_multiple_deadline() {
        use std::sync::atomic::{AtomicU64, Ordering};

        struct FakeClock {
            now: AtomicU64,
            sleeps: Mutex<Vec<Duration>>,
        }
        impl ErpClock for FakeClock {
            fn now_unix(&self) -> u64 {
                self.now.load(Ordering::SeqCst)
            }
            fn sleep(&self, dur: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
                self.sleeps.lock().unwrap().push(dur);
                self.now.fetch_add(dur.as_secs(), Ordering::SeqCst);
                Box::pin(async {})
            }
        }

        let clock = Arc::new(FakeClock {
            now: AtomicU64::new(1_800_000_000),
            sleeps: Mutex::new(Vec::new()),
        });
        let transport = Arc::new(MockTransport::default());
        let client = GmailClient::new(transport.clone()).with_clock(clock.clone());
        // Empty at 0/3/6/9s, found at the 10s deadline itself: the last
        // sleep is the 1s remainder, not a give-up at 9s.
        for _ in 0..4 {
            transport.push_json(200, json!({ "messages": [] }));
        }
        transport.push_json(200, json!({ "messages": [{ "id": "m1" }] }));
        transport.push_json(200, message_json("m1", 1_800_000_000_000, "112233"));
        let access = GmailAccess {
            access_token: "ya29.tok".into(),
            delete_after_reading: false,
            expires_at: Some(1_800_000_120),
        };
        let found = client
            .wait_for_otp(
                &access,
                1_800_000_000,
                Duration::from_secs(10),
                &HashSet::new(),
            )
            .await
            .unwrap();
        assert_eq!(found.code, "112233");
        assert_eq!(
            *clock.sleeps.lock().unwrap(),
            vec![
                Duration::from_secs(3),
                Duration::from_secs(3),
                Duration::from_secs(3),
                Duration::from_secs(1)
            ]
        );
    }

    #[test]
    fn token_url_override_cannot_exfiltrate_the_grant() {
        let client = |url: &str| {
            GmailClient::new(Arc::new(MockTransport::default())).with_token_url(url.to_string())
        };
        assert!(client(TOKEN_URL).checked_token_url().is_ok());
        assert!(
            client("http://127.0.0.1:8080/token")
                .checked_token_url()
                .is_ok()
        );
        assert!(
            client("http://[::1]:8080/token")
                .checked_token_url()
                .is_ok()
        );
        let shown = format!(
            "{:?}",
            client("https://user:secret@evil.example/token?t=secret")
        );
        assert!(!shown.contains("secret"), "{shown}");
        for bad in [
            "https://evil.example/token",
            "http://oauth2.googleapis.com/token",
            "https://oauth2.googleapis.com@evil.example/token",
            "https://oauth2.googleapis.com/token?next=evil",
            "https://oauth2.googleapis.com:99999/token",
            "http://127.0.0.1:abc/token",
            "http://[::1]evil/token",
            "http://127.999.1.1/token",
        ] {
            assert!(client(bad).checked_token_url().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_403_rate_limit_is_transient_not_forbidden() {
        let body = json!({ "error": {
            "status": "RESOURCE_EXHAUSTED",
            "errors": [{ "reason": "userRateLimitExceeded" }],
        }});
        assert_eq!(
            classify_error(403, &body),
            GmailApiError::Http {
                status: 403,
                error: Some("userRateLimitExceeded".into()),
            }
        );
        let denied = json!({ "error": { "status": "PERMISSION_DENIED" } });
        assert!(matches!(
            classify_error(403, &denied),
            GmailApiError::Forbidden { .. }
        ));
    }
}
