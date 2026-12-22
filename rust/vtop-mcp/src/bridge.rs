//! Sessions from vtop-engine, fetched with the caller's own access key.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::StatusCode;
use serde_json::Value;
use vtop_client::SessionState;

/// Who a key belongs to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Identity {
    pub registration_number: String,
    pub key_label: Option<String>,
    /// The semester picked in the student's app, once it has sent one.
    pub semester_id: Option<String>,
    /// Whether the student let this key apply for and cancel outings.
    pub outings: bool,
    /// Whether the student let this key take their live VTOP session (`get_session`).
    pub session: bool,
}

/// Where tools get VTOP sessions from. Every call carries the caller's key.
#[async_trait]
pub trait SessionSource: Send + Sync {
    /// Who `key` belongs to, or `None` for an unknown or revoked key.
    async fn whoami(&self, key: &str) -> Result<Option<Identity>, String>;
    /// A session for `key`; `ip` is where the caller's `/mcp` call came from, for the phone's
    /// approve sheet.
    async fn session(&self, key: &str, ip: Option<&str>) -> Result<SessionState, String>;
    async fn expire(&self, key: &str) -> Result<(), String>;
}

const CALL_TIMEOUT: Duration = Duration::from_secs(20);
/// Cap phone waits under Convex's 32 s `/mcp` proxy timeout so the client gets
/// an actionable tool error instead of a generic 504.
pub const PENDING_WAIT: Duration = Duration::from_secs(25);
pub const PHONE_TIMEOUT_ERROR: &str = "Your phone didn't answer in time. Open VITAP Mate on your phone and retry, or turn on Store on server in Connected apps for offline access.";

pub struct BridgeClient {
    http: reqwest::Client,
    base_url: String,
    call_timeout: Duration,
    pending_wait: Duration,
    /// `INTERNAL_TOKEN`, so Convex believes the caller's address this states.
    internal_token: Option<String>,
}

/// Bridge replies are a whoami or one session: anything bigger is not one,
/// and reading it whole would let a broken/hostile bridge exhaust memory.
const MAX_BRIDGE_BYTES: usize = 1024 * 1024;

fn capped(text: &str, max_chars: usize) -> String {
    // Control and bidi-format characters go too: these strings reach logs
    // and tool results verbatim, where a newline would forge a log line
    // and a right-to-left override would reorder what is read.
    let clean: String = text
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{061c}'
                        | '\u{200b}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                        | '\u{e0001}'
                        | '\u{e0020}'..='\u{e007f}'
                )
        })
        .collect();
    if clean.chars().count() <= max_chars {
        clean
    } else {
        clean.chars().take(max_chars).collect::<String>() + "…"
    }
}

/// Whether the bridge may be spoken to at `base_url`: HTTPS, or plain
/// HTTP only to this machine (tests). The requests carry the caller's
/// access key, the internal token and, back, a live VTOP session, so a
/// misconfigured `http://` edge must fail closed instead of sending
/// them in clear. Userinfo, a query or a fragment in the base would
/// also change where the appended paths land.
fn base_url_ok(base_url: &str) -> bool {
    if base_url.contains(['?', '#']) {
        return false;
    }
    let Some((scheme, authority)) = base_url.split_once("://") else {
        return false;
    };
    let authority = authority.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if scheme.eq_ignore_ascii_case("https") {
        return true;
    }
    if !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    let host = authority
        .strip_prefix('[')
        .and_then(|rest| rest.split(']').next())
        .unwrap_or_else(|| authority.split(':').next().unwrap_or_default());
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether `url` is on the bridge's own origin. The HTTP client is the
/// caller's and may follow redirects; a redirect elsewhere must not be
/// answered with a session, and the custom internal-token header is not
/// one reqwest strips cross-host, so the reply is refused outright.
fn same_origin(base_url: &str, url: &reqwest::Url) -> bool {
    let Ok(base) = reqwest::Url::parse(base_url) else {
        return false;
    };
    base.scheme() == url.scheme()
        && base.host_str() == url.host_str()
        && base.port_or_known_default() == url.port_or_known_default()
}

fn error_text(body: &Value, fallback: &str) -> String {
    // Capped: these strings reach tool results and logs verbatim.
    let code = capped(
        body.get("code")
            .and_then(Value::as_str)
            .unwrap_or("bridge_error"),
        64,
    );
    let message = capped(
        body.get("error")
            .and_then(Value::as_str)
            .unwrap_or(fallback),
        500,
    );
    let (code, message) = (code.as_str(), message.as_str());
    if message.starts_with(code) {
        message.to_string()
    } else {
        format!("{code}: {message}")
    }
}

fn session_of(body: &Value) -> Result<SessionState, String> {
    body.get("session")
        .cloned()
        .and_then(|session| serde_json::from_value::<SessionState>(session).ok())
        // A session with no cookies is a broken bridge reply, not a
        // signed-in session worth caching and handing to tools.
        .filter(|session| !session.cookies.trim().is_empty())
        .ok_or_else(|| "bridge: unreadable session reply".to_string())
}

impl BridgeClient {
    pub fn new(http: reqwest::Client, base_url: String) -> Self {
        // Redirects are never followed: reqwest strips `Authorization`
        // cross-host but not the custom `x-vtop-internal` header, and
        // `same_origin` can only refuse the reply after a redirect target
        // has already been sent that header. A built client's policy
        // cannot be changed, so the bridge gets its own no-redirect
        // client (the same bundled roots the engine builds with). If
        // that build fails, a plain no-redirect client is next; the
        // passed client (which may follow redirects) is only the last
        // resort, where `same_origin` still refuses a cross-origin reply.
        let http = vtop_client::client::https_client(&[])
            // The rebuilt client must keep a connect bound too; the
            // passed client's was the only one.
            .connect_timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .or_else(|_| {
                reqwest::Client::builder()
                    .connect_timeout(Duration::from_secs(10))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
            })
            .unwrap_or(http);
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            call_timeout: CALL_TIMEOUT,
            pending_wait: PENDING_WAIT,
            internal_token: None,
        }
    }

    /// States the caller's address on session requests, proved with `token` (`INTERNAL_TOKEN`).
    pub fn with_internal_token(mut self, token: String) -> Self {
        self.internal_token = Some(token);
        self
    }

    pub fn with_pending_wait(mut self, pending_wait: Duration) -> Self {
        self.pending_wait = pending_wait;
        self
    }

    #[cfg(test)]
    fn with_call_timeout(mut self, call_timeout: Duration) -> Self {
        self.call_timeout = call_timeout;
        self
    }

    /// Sends a request with the key. Only idempotent (`GET`) calls retry once on
    /// non-timeout transport errors or a waking 502/503 without a bridge error
    /// body. Non-idempotent calls (`POST /v1/session`, `/v1/session/expire`) and
    /// timeouts are never retried.
    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        key: &str,
    ) -> Result<(StatusCode, Value), String> {
        self.call_with_timeout(method, path, key, &[], self.call_timeout, true)
            .await
    }

    async fn call_with_timeout(
        &self,
        method: reqwest::Method,
        path: &str,
        key: &str,
        headers: &[(&str, &str)],
        timeout: Duration,
        // False when `timeout` is a hard deadline (session polling): a retry
        // would run a second full timeout past it.
        allow_retry: bool,
    ) -> Result<(StatusCode, Value), String> {
        if !base_url_ok(&self.base_url) {
            return Err("bridge url is not https (or loopback http)".to_string());
        }
        let idempotent = allow_retry && method == reqwest::Method::GET;
        let mut attempt = 0;
        loop {
            attempt += 1;
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", self.base_url))
                .bearer_auth(key)
                // So the account shows this key was used by an AI agent.
                .header("x-vtop-client", "mcp")
                .timeout(timeout);
            for (name, value) in headers {
                request = request.header(*name, *value);
            }
            let sent = request.send().await;
            let response = match sent {
                Ok(response) => response,
                Err(error)
                    if idempotent
                        && attempt == 1
                        && !error.is_timeout()
                        && (error.is_connect() || error.is_request()) =>
                {
                    continue;
                }
                Err(error) => return Err(format!("bridge unreachable: {}", error.without_url())),
            };
            if !same_origin(&self.base_url, response.url()) {
                return Err("bridge redirected to another origin".to_string());
            }
            let status = response.status();
            let mut response = response;
            let mut bytes: Vec<u8> = Vec::new();
            loop {
                match response.chunk().await {
                    Ok(Some(chunk)) => {
                        if bytes.len() + chunk.len() > MAX_BRIDGE_BYTES {
                            return Err("bridge response too large".to_string());
                        }
                        bytes.extend_from_slice(&chunk);
                    }
                    Ok(None) => break,
                    Err(error) => {
                        return Err(format!(
                            "bridge response unreadable: {}",
                            error.without_url()
                        ));
                    }
                }
            }
            let parsed = if status == StatusCode::NO_CONTENT && bytes.is_empty() {
                Ok(Value::Null)
            } else {
                serde_json::from_slice::<Value>(&bytes)
            };
            let waking = matches!(status.as_u16(), 502 | 503)
                && parsed
                    .as_ref()
                    .ok()
                    .and_then(|body| body.get("code"))
                    .is_none();
            if waking && idempotent && attempt == 1 {
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
            let body = parsed.map_err(|error| {
                format!("bridge returned invalid JSON (HTTP {status}): {error}")
            })?;
            return Ok((status, body));
        }
    }
}

#[async_trait]
impl SessionSource for BridgeClient {
    async fn whoami(&self, key: &str) -> Result<Option<Identity>, String> {
        let (status, body) = self.call(reqwest::Method::GET, "/v1/whoami", key).await?;
        match status {
            // A 200 without a registration number is a broken bridge, not a
            // revoked key: reporting None would 401 a valid key and hide it.
            StatusCode::OK
                if body
                    .get("registrationNumber")
                    .and_then(Value::as_str)
                    .is_none_or(|reg| reg.trim().is_empty()) =>
            {
                Err("bridge: unreadable whoami reply".to_string())
            }
            StatusCode::OK => Ok(body.get("registrationNumber").and_then(Value::as_str).map(
                |registration_number| Identity {
                    // Capped like error text: these reach tool results.
                    registration_number: capped(registration_number.trim(), 64),
                    key_label: body
                        .get("keyLabel")
                        .and_then(Value::as_str)
                        .map(|label| capped(label, 200)),
                    semester_id: body
                        .get("semesterId")
                        .and_then(Value::as_str)
                        .map(|id| capped(id, 64)),
                    outings: body.get("keyOutings").and_then(Value::as_bool) == Some(true),
                    session: body.get("keySession").and_then(Value::as_bool) == Some(true),
                },
            )),
            StatusCode::UNAUTHORIZED => Ok(None),
            other => Err(error_text(&body, other.as_str())),
        }
    }

    async fn session(&self, key: &str, ip: Option<&str>) -> Result<SessionState, String> {
        // A zero or absurd pending wait is a phone timeout, not a
        // zero-length request timeout or an overflowing deadline.
        let Some(deadline) = Instant::now().checked_add(self.pending_wait) else {
            return Err(PHONE_TIMEOUT_ERROR.to_string());
        };
        if self.pending_wait.is_zero() {
            return Err(PHONE_TIMEOUT_ERROR.to_string());
        }
        // The token proves our engine asks, so Convex lets an AI app's key without `session`
        // through for the read tools; get_session checks `session` itself first.
        let engine: Vec<(&str, &str)> = self
            .internal_token
            .as_deref()
            .map(|token| ("x-vtop-internal", token))
            .into_iter()
            .collect();
        let mut asker = engine.clone();
        // Only a parseable address is stated to Convex / shown on the
        // approve sheet; other header text is dropped.
        if let (Some(ip), false) = (
            ip.filter(|ip| ip.parse::<std::net::IpAddr>().is_ok()),
            engine.is_empty(),
        ) {
            asker.push(("x-vtop-asker-ip", ip));
        }
        let (status, body) = self
            .call_with_timeout(
                reqwest::Method::POST,
                "/v1/session",
                key,
                &asker,
                // The pending-wait deadline covers this first call too.
                self.call_timeout.min(self.pending_wait),
                false,
            )
            .await?;
        match status {
            StatusCode::OK => return session_of(&body),
            StatusCode::ACCEPTED => {}
            other => return Err(error_text(&body, other.as_str())),
        }
        let request_id = body
            .get("requestId")
            .and_then(Value::as_str)
            .ok_or_else(|| "bridge: pending reply without requestId".to_string())?
            .to_string();
        // Interpolated into the poll path with the internal token attached:
        // a bridge-supplied id must not be able to traverse or add a query.
        if request_id.is_empty()
            || request_id.len() > 128
            || !request_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
            || request_id == "."
            || request_id == ".."
        {
            return Err("bridge: pending reply with an unusable requestId".to_string());
        }
        let poll_after = Duration::from_millis(
            body.get("pollAfterMs")
                .and_then(Value::as_u64)
                .unwrap_or(1500)
                .clamp(10, 5000),
        );
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(PHONE_TIMEOUT_ERROR.to_string());
            }
            tokio::time::sleep(poll_after.min(remaining)).await;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(PHONE_TIMEOUT_ERROR.to_string());
            }
            let path = format!("/v1/session/requests/{request_id}");
            let (status, body) = match self
                .call_with_timeout(
                    reqwest::Method::GET,
                    &path,
                    key,
                    &engine,
                    remaining.min(self.call_timeout),
                    false,
                )
                .await
            {
                Ok(reply) => reply,
                Err(_) if Instant::now() >= deadline => {
                    return Err(PHONE_TIMEOUT_ERROR.to_string());
                }
                Err(err) => return Err(err),
            };
            match status {
                StatusCode::ACCEPTED => {}
                StatusCode::OK if body.get("status").and_then(Value::as_str) == Some("ready") => {
                    return session_of(&body);
                }
                StatusCode::OK => return Err(error_text(&body, "the session request failed")),
                StatusCode::GONE => {
                    return Err(PHONE_TIMEOUT_ERROR.to_string());
                }
                other => return Err(error_text(&body, other.as_str())),
            }
        }
    }

    async fn expire(&self, key: &str) -> Result<(), String> {
        let (status, body) = self
            .call(reqwest::Method::POST, "/v1/session/expire", key)
            .await?;
        if status.is_success() {
            Ok(())
        } else {
            Err(error_text(&body, status.as_str()))
        }
    }
}

const MAX_CACHED_SESSIONS: usize = 256;

struct CachedEntry {
    inserted_at: Instant,
    last_used: u64,
    session: SessionState,
}

#[derive(Default)]
struct SessionCacheState {
    entries: HashMap<String, CachedEntry>,
    clock: u64,
    /// Bumped on evict/expire so a fetch in flight during a revocation
    /// cannot re-cache the revoked key's session when it answers.
    epoch: u64,
}

/// Keeps each key's session in RAM for `ttl`, so tools called one after another
/// skip the trip to the edge (and the edge's VTOP check of its cached
/// session). Keyed by SHA-256 hex of the access key so the backend can evict
/// entries when storage settings change or a key is revoked. When VTOP rejects
/// a kept session, the tools call `expire`, which drops it here too and fetches
/// a fresh one.
pub struct CachedSessions {
    inner: Arc<dyn SessionSource>,
    ttl: Duration,
    max_entries: usize,
    kept: Mutex<SessionCacheState>,
}

impl CachedSessions {
    pub fn new(inner: Arc<dyn SessionSource>, ttl: Duration) -> Self {
        Self {
            inner,
            ttl,
            max_entries: MAX_CACHED_SESSIONS,
            kept: Mutex::new(SessionCacheState::default()),
        }
    }

    #[cfg(test)]
    fn with_max_entries(mut self, max_entries: usize) -> Self {
        self.max_entries = max_entries;
        self
    }

    /// Drops cached sessions for the given SHA-256 hex key hashes.
    pub fn evict_hashes(&self, key_hashes: &[String]) -> usize {
        if key_hashes.is_empty() {
            return 0;
        }
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.epoch = kept.epoch.wrapping_add(1);
        let mut removed = 0;
        for hash in key_hashes {
            if kept.entries.remove(hash).is_some() {
                removed += 1;
            }
        }
        removed
    }
}

#[async_trait]
impl SessionSource for CachedSessions {
    async fn whoami(&self, key: &str) -> Result<Option<Identity>, String> {
        self.inner.whoami(key).await
    }

    async fn session(&self, key: &str, ip: Option<&str>) -> Result<SessionState, String> {
        let hash = crate::hex_sha256(key);
        let epoch = {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.entries
                .retain(|_, entry| entry.inserted_at.elapsed() < self.ttl);
            if kept.entries.contains_key(&hash) {
                kept.clock = kept.clock.saturating_add(1);
                let tick = kept.clock;
                if let Some(entry) = kept.entries.get_mut(&hash) {
                    entry.last_used = tick;
                    return Ok(entry.session.clone());
                }
            }
            kept.epoch
        };
        let session = self.inner.session(key, ip).await?;
        // Only a signed-in session is worth reusing, not one waiting on an OTP.
        if session.otp_issued_at.is_none() && self.max_entries > 0 {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.epoch != epoch {
                return Ok(session);
            }
            kept.entries
                .retain(|_, entry| entry.inserted_at.elapsed() < self.ttl);
            if !kept.entries.contains_key(&hash) {
                while kept.entries.len() >= self.max_entries {
                    let Some(lru_key) = kept
                        .entries
                        .iter()
                        .min_by_key(|(_, entry)| entry.last_used)
                        .map(|(k, _)| k.clone())
                    else {
                        break;
                    };
                    kept.entries.remove(&lru_key);
                }
            }
            kept.clock = kept.clock.saturating_add(1);
            let tick = kept.clock;
            kept.entries.insert(
                hash,
                CachedEntry {
                    inserted_at: Instant::now(),
                    last_used: tick,
                    session: session.clone(),
                },
            );
            debug_assert!(kept.entries.len() <= self.max_entries);
        }
        Ok(session)
    }

    async fn expire(&self, key: &str) -> Result<(), String> {
        {
            let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.epoch = kept.epoch.wrapping_add(1);
            kept.entries.remove(&crate::hex_sha256(key));
        }
        self.inner.expire(key).await
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[derive(Default)]
    struct Counting {
        sessions: AtomicUsize,
        expires: AtomicUsize,
    }

    #[async_trait]
    impl SessionSource for Counting {
        async fn whoami(&self, _key: &str) -> Result<Option<Identity>, String> {
            Ok(None)
        }
        async fn session(&self, key: &str, _ip: Option<&str>) -> Result<SessionState, String> {
            let n = self.sessions.fetch_add(1, Ordering::SeqCst);
            Ok(SessionState {
                cookies: format!("{key}-{n}"),
                csrf_token: None,
                registration_number: None,
                otp_issued_at: None,
                logged_in_at: None,
            })
        }
        async fn expire(&self, _key: &str) -> Result<(), String> {
            self.expires.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn bridge_url_must_be_https_or_loopback() {
        for ok in [
            "https://convex.example",
            "https://convex.example/base",
            "http://127.0.0.1:8080",
            "http://localhost:8080",
            "http://[::1]:8080",
        ] {
            assert!(base_url_ok(ok), "{ok}");
        }
        for bad in [
            "http://convex.example",
            "http://127.0.0.1.evil.example",
            "https://user@convex.example",
            "https://convex.example?x=1",
            "convex.example",
            "",
        ] {
            assert!(!base_url_ok(bad), "{bad}");
        }
        assert_eq!(capped("a\nb\u{7}c", 10), "abc");
        assert_eq!(capped("a\u{202e}b\u{2066}c", 10), "abc");
        assert_eq!(capped("a\u{61c}b\u{2060}c\u{e0041}d", 10), "abcd");
        let url = |raw: &str| reqwest::Url::parse(raw).unwrap();
        assert!(same_origin(
            "https://convex.example",
            &url("https://convex.example/v1/whoami")
        ));
        assert!(!same_origin(
            "https://convex.example",
            &url("https://evil.example/v1/whoami")
        ));
        assert!(!same_origin(
            "https://convex.example",
            &url("http://convex.example/v1/whoami")
        ));
    }

    /// A redirect elsewhere must not be followed at all: following it
    /// would send `x-vtop-internal` (which reqwest does not strip
    /// cross-host) to the target before `same_origin` could refuse.
    #[tokio::test]
    async fn bridge_redirect_is_not_followed_with_the_internal_token() {
        let target = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({"registrationNumber": "22BCE0001"})),
            )
            .mount(&target)
            .await;
        let location = format!("{}/v1/whoami", target.uri());
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/v1/whoami"))
            .respond_with(
                wiremock::ResponseTemplate::new(302).insert_header("location", location.as_str()),
            )
            .mount(&server)
            .await;
        let http = vtop_client::client::https_client(&[]).build().unwrap();
        let client =
            BridgeClient::new(http, server.uri()).with_internal_token("internal-token".into());
        assert!(client.whoami("vtm_k").await.is_err());
        assert!(target.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn keeps_a_session_until_expired() {
        let inner = Arc::new(Counting::default());
        let cached = CachedSessions::new(inner.clone(), Duration::from_secs(60));
        let first = cached.session("a", None).await.unwrap();
        assert_eq!(cached.session("a", None).await.unwrap(), first);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 1);
        // Another key gets its own.
        assert_ne!(cached.session("b", None).await.unwrap(), first);
        cached.expire("a").await.unwrap();
        assert_eq!(inner.expires.load(Ordering::SeqCst), 1);
        assert_ne!(cached.session("a", None).await.unwrap(), first);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn fetches_again_after_the_ttl() {
        let inner = Arc::new(Counting::default());
        let cached = CachedSessions::new(inner.clone(), Duration::ZERO);
        cached.session("a", None).await.unwrap();
        cached.session("a", None).await.unwrap();
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn evicts_by_key_hash_without_touching_other_keys() {
        let inner = Arc::new(Counting::default());
        let cached = CachedSessions::new(inner.clone(), Duration::from_secs(300));
        let a1 = cached.session("vtm_a", None).await.unwrap();
        let b1 = cached.session("vtm_b", None).await.unwrap();
        assert_eq!(cached.session("vtm_a", None).await.unwrap(), a1);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 2);

        let removed = cached.evict_hashes(&[crate::hex_sha256("vtm_a")]);
        assert_eq!(removed, 1);
        assert_eq!(cached.session("vtm_b", None).await.unwrap(), b1);
        assert_ne!(cached.session("vtm_a", None).await.unwrap(), a1);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn pending_wait_caps_below_convex_timeout_with_clear_tool_error() {
        assert!(PENDING_WAIT < Duration::from_secs(32));
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v1/session"))
            .respond_with(
                wiremock::ResponseTemplate::new(202)
                    .set_body_json(serde_json::json!({"requestId": "req-1", "pollAfterMs": 10})),
            )
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/v1/session/requests/req-1"))
            .respond_with(
                wiremock::ResponseTemplate::new(202)
                    .set_body_json(serde_json::json!({"status": "pending", "stage": "phone"})),
            )
            .mount(&server)
            .await;

        let http = vtop_client::client::https_client(&[]).build().unwrap();
        let client =
            BridgeClient::new(http, server.uri()).with_pending_wait(Duration::from_millis(35));
        let err = client.session("vtm_k", None).await.unwrap_err();
        assert_eq!(err, PHONE_TIMEOUT_ERROR);
    }

    #[tokio::test]
    async fn expired_request_returns_clear_tool_error() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v1/session"))
            .respond_with(
                wiremock::ResponseTemplate::new(202)
                    .set_body_json(serde_json::json!({"requestId": "req-gone", "pollAfterMs": 10})),
            )
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/v1/session/requests/req-gone"))
            .respond_with(
                wiremock::ResponseTemplate::new(410)
                    .set_body_json(serde_json::json!({"code": "request_expired"})),
            )
            .mount(&server)
            .await;

        let http = vtop_client::client::https_client(&[]).build().unwrap();
        let client = BridgeClient::new(http, server.uri());
        let err = client.session("vtm_k", None).await.unwrap_err();
        assert_eq!(err, PHONE_TIMEOUT_ERROR);
    }

    #[tokio::test]
    async fn post_session_and_expire_are_never_retried_on_502_or_timeout() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v1/session"))
            .respond_with(wiremock::ResponseTemplate::new(502))
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("POST"))
            .and(wiremock::matchers::path("/v1/session/expire"))
            .respond_with(
                wiremock::ResponseTemplate::new(204).set_delay(Duration::from_millis(120)),
            )
            .mount(&server)
            .await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/v1/whoami"))
            .respond_with(
                wiremock::ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "registrationNumber": "22BCE0001" }))
                    .set_delay(Duration::from_millis(120)),
            )
            .mount(&server)
            .await;

        let http = vtop_client::client::https_client(&[]).build().unwrap();
        let client =
            BridgeClient::new(http, server.uri()).with_call_timeout(Duration::from_millis(40));

        assert!(client.session("vtm_k", None).await.is_err());
        assert!(client.expire("vtm_k").await.is_err());
        // Even idempotent GET must not retry on timeout.
        assert!(client.whoami("vtm_k").await.is_err());

        let requests = server.received_requests().await.unwrap();
        assert_eq!(requests.len(), 3, "no retries on POST or timeouts");
    }

    #[tokio::test]
    async fn invalid_json_response_returns_error_instead_of_null() {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path("/v1/whoami"))
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_string("<html>oops</html>"))
            .mount(&server)
            .await;

        let http = vtop_client::client::https_client(&[]).build().unwrap();
        let client = BridgeClient::new(http, server.uri());
        let err = client.whoami("vtm_k").await.unwrap_err();
        assert!(err.contains("invalid JSON"), "{err}");
    }

    #[tokio::test]
    async fn cached_sessions_evicts_least_recently_used_at_capacity() {
        let inner = Arc::new(Counting::default());
        let cached =
            CachedSessions::new(inner.clone(), Duration::from_secs(60)).with_max_entries(2);
        let a1 = cached.session("a", None).await.unwrap();
        let b1 = cached.session("b", None).await.unwrap();
        // Touch "a" so "b" becomes least recently used.
        assert_eq!(cached.session("a", None).await.unwrap(), a1);
        let _c1 = cached.session("c", None).await.unwrap();
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 3);

        // "a" is still cached, "b" was evicted and must refetch.
        assert_eq!(cached.session("a", None).await.unwrap(), a1);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 3);
        assert_ne!(cached.session("b", None).await.unwrap(), b1);
        assert_eq!(inner.sessions.load(Ordering::SeqCst), 4);
    }
}
