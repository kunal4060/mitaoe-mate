//! ERP traffic through the app's HTTP stack (`HttpURLConnection` by default;
//! opt-in `HttpEngine`/Cronet on API 34+): Kotlin implements
//! [`crate::host::NetPort`] for one hop; page-client follows redirects, decides retries and reads and
//! writes the cookies (in the app's `CookieManager`, see [`crate::store::cookies`]). Mail forwarding
//! sends its edge calls through it too. Without one set (host tests), page-client's default transport.

use std::cell::RefCell;
use std::sync::Arc;

use page_client::client::{Hop, HopFuture, HopResponse, Transport};

use crate::Shared;
use crate::host::NetPort;
pub use mmate_domain::host::{Header, HttpRequest, HttpResponse, TransportError};

thread_local! {
    /// The flow of the [`crate::traced`] call being polled on this thread, sent as
    /// `x-request-id`.
    static FLOW: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The flow of the call being polled on this thread (empty outside one).
pub(crate) fn flow() -> String {
    FLOW.with_borrow(Clone::clone).unwrap_or_default()
}

/// Runs `work` with `flow` set in [`FLOW`] around each poll, whichever thread polls it.
pub(crate) async fn with_flow<F: Future>(flow: String, work: F) -> F::Output {
    crate::runtime::scoped(&FLOW, flow, work).await
}

/// Direct [`page_client::client::Transport`] over [`NetPort::http_send`].
pub(crate) struct NetTransport(pub(crate) Arc<dyn NetPort>);

impl std::fmt::Debug for NetTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("NetTransport")
    }
}

impl Transport for NetTransport {
    fn send(&self, hop: Hop) -> HopFuture<'_> {
        Box::pin(async move {
            use page_client::client::TransportError as Core;
            let header = |(name, value)| Header { name, value };
            let mut headers: Vec<Header> = hop.headers.into_iter().map(header).collect();
            let has_id = headers
                .iter()
                .any(|h| h.name.eq_ignore_ascii_case("x-request-id"));
            if let (false, Some(flow)) = (
                has_id,
                FLOW.with_borrow(Clone::clone)
                    .filter(|flow| !flow.is_empty()),
            ) {
                headers.push(header(("x-request-id".to_string(), flow)));
            }
            // Round up, never to 0: the host stack reads 0 ms as no
            // timeout, so truncating a sub-millisecond finite timeout
            // would silently make it infinite.
            let millis = |duration: std::time::Duration| {
                let ms =
                    duration.as_millis() + u128::from(duration.subsec_nanos() % 1_000_000 != 0);
                u32::try_from(ms).unwrap_or(u32::MAX)
            };
            // Whether `saved_size` in the answer means a file written (this
            // hop asked for one) or the over-cap signal (it did not).
            let downloading = hop.download_to.is_some();
            let request =
                HttpRequest {
                    method: hop.method,
                    url: hop.url,
                    headers,
                    body: hop.body,
                    timeout_ms: millis(hop.timeout),
                    connect_timeout_ms: millis(hop.connect_timeout),
                    // A lossy path would silently download to a different file
                    // than the caller asked for; refuse a non-UTF-8 one instead.
                    download_to: match hop.download_to {
                        Some(path) => Some(path.to_str().map(str::to_owned).ok_or_else(|| {
                            Core::Other("download path is not valid UTF-8".into())
                        })?),
                        None => None,
                    },
                };
            let response = self
                .0
                .http_send(request)
                .await
                .map_err(|error| match error {
                    TransportError::Timeout { reason } => Core::Timeout(reason),
                    TransportError::Connect { reason } => Core::Connect(reason),
                    TransportError::Other { reason } => Core::Other(reason),
                })?;
            let headers = response.headers.into_iter();
            let headers = headers.map(|h| (h.name, h.value)).collect();
            Ok(match (response.saved_size, downloading) {
                (Some(size), true) => {
                    HopResponse::saved(response.status, headers, response.url, size)
                }
                // No download was asked for: `saved_size` is the host's
                // over-cap signal and `body` its truncated prefix. Status
                // and headers ride on whole — page-client stores the
                // `Set-Cookie` values and follows a redirect before any
                // body read fails as too large.
                (Some(size), false) => HopResponse::truncated(
                    response.status,
                    headers,
                    response.url,
                    response.body,
                    size,
                ),
                (None, _) => {
                    HopResponse::whole(response.status, headers, response.url, response.body)
                }
            })
        })
    }
}

/// The app's transport ([`NetTransport`] over [`NetPort`]), else page-client's default (none in
/// the app build: page-client comes without reqwest), behind the route switch
/// ([`crate::remote::route::Routed`]).
pub(crate) fn current(shared: &Arc<Shared>) -> page_client::ErpResult<Arc<dyn Transport>> {
    let inner = match &shared.http {
        Some(transport) => transport.clone(),
        None => page_client::client::default_transport(&crate::dev::erp_config(shared))?,
    };
    Ok(Arc::new(crate::remote::route::Routed(
        inner,
        shared.clone(),
    )))
}

/// The intermediate CA ERP leaves out of its chain (PEM), for the app's TLS to trust too.
pub fn erp_intermediate_ca() -> String {
    page_client::client::INTERMEDIATE_CA_PEM.to_string()
}

/// The one origin real ERP traffic may touch (MasterSoft, host-pinned).
/// `erp-client` pins by construction (`Origin::erp`); this adapter refuses
/// anything else again before the hop leaves, so a future caller building a
/// request by hand cannot widen it.
pub(crate) const ERP_ORIGIN: &str = "https://mitaoe.mastersofterp.in";

fn on_erp_origin(url: &str) -> bool {
    url == ERP_ORIGIN
        || url
            .strip_prefix(ERP_ORIGIN)
            .is_some_and(|rest| rest.starts_with(['/', '?', '#']))
}

/// Sanitized failure diagnostics parsed out of a host transport's
/// `reason` slug (`kind=… stack=… exc=… bytes=… status=… [code=…]`,
/// built by the Android stacks; see `transportReason` in
/// `AndroidHttp.kt`). Every field is re-validated against an
/// allowlist here: the raw reason is never logged or forwarded, so
/// a host bug (or an older/other platform still sending free text
/// like "timed out after 90000 ms") degrades to all-`None` instead
/// of putting a URL, header, body or credential echo in the log.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct TransportDiag {
    pub(crate) kind: Option<&'static str>,
    pub(crate) stack: Option<&'static str>,
    pub(crate) exc: Option<String>,
    pub(crate) bytes_read: Option<u64>,
    pub(crate) status: Option<u16>,
    pub(crate) code: Option<i32>,
}

impl TransportDiag {
    pub(crate) fn parse(reason: &str) -> Self {
        let mut diag = Self::default();
        for field in reason.split_ascii_whitespace() {
            let Some((key, value)) = field.split_once('=') else {
                return Self::default();
            };
            match key {
                "kind" => {
                    diag.kind = match value {
                        "timeout" => Some("timeout"),
                        "connect" => Some("connect"),
                        "oversize" => Some("oversize"),
                        "io" => Some("io"),
                        "other" => Some("other"),
                        "invalid_status" => Some("invalid_status"),
                        _ => return Self::default(),
                    }
                }
                "stack" => {
                    diag.stack = match value {
                        "urlconnection" => Some("urlconnection"),
                        "httpengine" => Some("httpengine"),
                        "reqwest" => Some("reqwest"),
                        _ => return Self::default(),
                    }
                }
                "exc" => {
                    if value.is_empty()
                        || value.len() > 64
                        || !value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
                    {
                        return Self::default();
                    }
                    diag.exc = Some(value.to_string());
                }
                "bytes" => {
                    diag.bytes_read = match value {
                        "-" => None,
                        _ => match value.parse::<u64>() {
                            Ok(bytes) => Some(bytes),
                            Err(_) => return Self::default(),
                        },
                    }
                }
                "status" => {
                    diag.status = match value {
                        "-" => None,
                        _ => match value.parse::<u16>() {
                            Ok(status @ 100..=999) => Some(status),
                            _ => return Self::default(),
                        },
                    }
                }
                "code" => {
                    diag.code = match value.parse::<i32>() {
                        Ok(code @ -100_000..=100_000) => Some(code),
                        _ => return Self::default(),
                    }
                }
                _ => return Self::default(),
            }
        }
        // A slug must at least name its kind; anything else (free
        // text that happened to be `key=value` shaped) is not one.
        if diag.kind.is_none() {
            return Self::default();
        }
        diag
    }

    /// Canonical re-serialization from the validated fields only —
    /// safe to log and to carry as the error message.
    pub(crate) fn slug(&self) -> Option<String> {
        let kind = self.kind?;
        let mut slug = format!("kind={kind}");
        if let Some(stack) = self.stack {
            slug.push_str(&format!(" stack={stack}"));
        }
        if let Some(exc) = &self.exc {
            slug.push_str(&format!(" exc={exc}"));
        }
        match self.bytes_read {
            Some(bytes) => slug.push_str(&format!(" bytes={bytes}")),
            None => slug.push_str(" bytes=-"),
        }
        match self.status {
            Some(status) => slug.push_str(&format!(" status={status}")),
            None => slug.push_str(" status=-"),
        }
        if let Some(code) = self.code {
            slug.push_str(&format!(" code={code}"));
        }
        Some(slug)
    }
}

/// [`erp_client::Transport`] over the phone's [`NetPort`]: one hop in, one
/// hop out, redirects returned as-is (the client follows same-host hops
/// itself and refuses off-pin ones), no cookie store of its own — the
/// client's host-pinned jar is the only jar, so the `Cookie` header the
/// client set is forwarded verbatim and raw `Set-Cookie` values come back
/// in the response headers for the jar. An over-cap body is handed on
/// for the client's hop to reject after storing those cookies, never
/// discarded here with its cookies: the host stack answers past its
/// 16 MiB in-memory cap (matching `MAX_RESPONSE_BODY_BYTES`) with the
/// status/headers whole, a truncated prefix and the `saved_size`
/// over-cap signal (no `download_to` is ever set on this path), and this
/// adapter turns that into a body the hop's cap check rejects — or, for
/// a redirect, no body at all, so the redirect is followed.
///
/// Failure classification for the attempt gate: a connect failure never
/// sent anything ([`erp_client::TransportErrorKind::NeverSent`], no
/// credential budget consumed); a timeout or any other failure may have
/// reached ERP ([`erp_client::TransportErrorKind::SentUnknown`]), so a
/// login POST is treated as counted, never as a free retry. An over-cap
/// body stays distinct ([`erp_client::TransportErrorKind::TooLarge`],
/// gate-equivalent to sent-unknown: ERP did answer) instead of
/// collapsing into sent-unknown with its reason dropped. Error text is
/// the validated [`TransportDiag`] slug when the host sent one, else a
/// fixed string — never a URL, header or body.
pub(crate) enum ErpTransport {
    Net {
        net: Arc<dyn NetPort>,
        timeout_ms: u32,
    },
    /// Scripted in-memory transport for host tests; records requests, so it
    /// exists only under `cfg(test)` (the `test-util` dev-dependency).
    #[cfg(test)]
    Scripted(Arc<erp_client::mock::ScriptedTransport>),
}

impl std::fmt::Debug for ErpTransport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Net { .. } => formatter.write_str("ErpTransport::Net"),
            #[cfg(test)]
            Self::Scripted(_) => formatter.write_str("ErpTransport::Scripted"),
        }
    }
}

/// The ERP transport for a new session: the phone's [`NetPort`] when the
/// platform handed one over, else the scripted test transport, else none —
/// a real sign-in without a transport refuses instead of falling back to
/// the legacy page-client (whose auto-captcha/OTP login must never see a
/// real password again).
pub(crate) fn erp_transport(shared: &Arc<Shared>) -> Option<ErpTransport> {
    #[cfg(test)]
    if let Some(scripted) = &shared.erp_test_transport {
        return Some(ErpTransport::Scripted(scripted.clone()));
    }
    shared.net.as_ref().map(|net| ErpTransport::Net {
        net: net.clone(),
        timeout_ms: crate::dev::erp_request_timeout_ms(shared),
    })
}

/// Connect bound for every ERP hop, login or page fetch: a
/// connection not established within this long is dead, however
/// long the answer itself may take. The whole-hop budget stays
/// per path (30 s default page fetch, 90 s login — see
/// `erp_client`'s login timeouts).
const ERP_CONNECT_TIMEOUT_MS: u32 = 15_000;

impl ErpTransport {
    /// One ERP hop, optionally under an explicit budget (the
    /// login POST + redirect GETs). Logs one line per hop —
    /// method, status, body length, header count, elapsed, and
    /// the transport kind slug (`ok` / `never_sent` /
    /// `sent_unknown` / `too_large` / `invalid_request`) — and,
    /// on failure, the sanitized host diagnostics (failure kind
    /// `timeout`/`connect`/`oversize`/`io`/`other`/
    /// `invalid_status`, stack `urlconnection`/`httpengine`,
    /// exception class, bytes read, status if known, engine
    /// error code): enough to tell a 90 s dashboard timeout
    /// from a mid-body drop from an over-cap body, with no URL,
    /// headers, body or credentials.
    async fn send_hop(
        &self,
        request: erp_proto::http::Request,
        body_limit: usize,
        timeouts: Option<erp_client::HopTimeouts>,
    ) -> Result<erp_proto::http::Response, erp_client::TransportError> {
        let method = match request.method {
            erp_proto::http::Method::Get => "GET",
            erp_proto::http::Method::Post => "POST",
        };
        let started = std::time::Instant::now();
        let result = self.send_hop_inner(request, body_limit, timeouts).await;
        let elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        match &result {
            Ok(response) => tracing::info!(
                method,
                status = response.status,
                body_len = response.body.len(),
                body_limit,
                header_count = response.headers.len() + response.set_cookies.len(),
                elapsed_ms,
                kind = "ok",
                "erp hop"
            ),
            Err(error) => {
                // Re-parse rather than trusting the message: only
                // allowlisted slug fields reach the log, whatever
                // transport produced the error.
                let diag = TransportDiag::parse(&error.message);
                tracing::warn!(
                    method,
                    body_limit,
                    elapsed_ms,
                    kind = error.kind.slug(),
                    diag_kind = diag.kind.unwrap_or("-"),
                    stack = diag.stack.unwrap_or("-"),
                    exc = diag.exc.as_deref().unwrap_or("-"),
                    bytes_read = diag
                        .bytes_read
                        .map_or_else(|| "-".to_string(), |bytes| bytes.to_string()),
                    status = diag
                        .status
                        .map_or_else(|| "-".to_string(), |status| status.to_string()),
                    code = diag
                        .code
                        .map_or_else(|| "-".to_string(), |code| code.to_string()),
                    "erp hop failed"
                )
            }
        }
        result
    }

    async fn send_hop_inner(
        &self,
        request: erp_proto::http::Request,
        body_limit: usize,
        timeouts: Option<erp_client::HopTimeouts>,
    ) -> Result<erp_proto::http::Response, erp_client::TransportError> {
        #[cfg(test)]
        use erp_client::Transport as _;
        use erp_client::TransportError as ErpTransportError;
        // The limit shapes only the over-cap marker body on the Net
        // path (see below); whole bodies are handed on as they came.
        match self {
            #[cfg(test)]
            Self::Scripted(scripted) => scripted.send(request, body_limit).await,
            Self::Net { net, timeout_ms } => {
                if !on_erp_origin(&request.url) {
                    return Err(ErpTransportError::new(
                        erp_client::TransportErrorKind::InvalidRequest,
                        "request URL is off the ERP origin; refused before sending",
                    ));
                }
                // Whole-hop budget: the caller's explicit budget
                // (login: 90 s) or this transport's default (the
                // Developer tunable, 30 s). A larger Developer
                // tunable still wins over the login budget, so
                // raising it in settings keeps working; a smaller
                // one never shrinks the login allowance. Connect
                // is capped separately at 15 s on every hop.
                let whole_ms = match timeouts {
                    Some(timeouts) => u32::try_from(timeouts.whole.as_millis())
                        .unwrap_or(u32::MAX)
                        .max(*timeout_ms),
                    None => *timeout_ms,
                }
                .max(1);
                let connect_ms = match timeouts {
                    Some(timeouts) => u32::try_from(timeouts.connect.as_millis())
                        .unwrap_or(u32::MAX)
                        .min(ERP_CONNECT_TIMEOUT_MS),
                    None => ERP_CONNECT_TIMEOUT_MS,
                }
                .min(whole_ms)
                .max(1);
                let mut headers: Vec<Header> = request
                    .headers
                    .into_iter()
                    .map(|(name, value)| Header { name, value })
                    .collect();
                if !headers
                    .iter()
                    .any(|h| h.name.eq_ignore_ascii_case("x-request-id"))
                    && let Some(flow) = FLOW.with_borrow(Clone::clone).filter(|f| !f.is_empty())
                {
                    headers.push(Header {
                        name: "x-request-id".into(),
                        value: flow,
                    });
                }
                let response = net
                    .http_send(HttpRequest {
                        method: match request.method {
                            erp_proto::http::Method::Get => "GET".into(),
                            erp_proto::http::Method::Post => "POST".into(),
                        },
                        url: request.url,
                        headers,
                        body: request.body,
                        timeout_ms: whole_ms,
                        connect_timeout_ms: connect_ms,
                        download_to: None,
                    })
                    .await
                    .map_err(|error| {
                        let (variant, reason) = match error {
                            TransportError::Connect { reason } => ("connect", reason),
                            TransportError::Timeout { reason } => ("timeout", reason),
                            TransportError::Other { reason } => ("other", reason),
                        };
                        let diag = TransportDiag::parse(&reason);
                        // The validated slug is the message; a host
                        // reason that is not a slug is dropped, never
                        // forwarded raw.
                        let message = diag.slug();
                        match variant {
                            // No connection was made: nothing left the phone.
                            "connect" => ErpTransportError::never_sent(
                                message.unwrap_or_else(|| "could not connect to ERP".into()),
                            ),
                            // ERP answered but the body passed the host
                            // cap: distinct from a timeout/drop, and
                            // gate-equivalent to sent-unknown.
                            _ if diag.kind == Some("oversize") => ErpTransportError::new(
                                erp_client::TransportErrorKind::TooLarge,
                                message.unwrap_or_else(|| "ERP response over the size cap".into()),
                            ),
                            // Timeout or anything else: the request may
                            // have reached ERP; its outcome is unknown
                            // and a login attempt may have counted. The
                            // slug's diag_kind still tells them apart
                            // in the hop log.
                            _ => ErpTransportError::sent_unknown(
                                message.unwrap_or_else(|| "ERP did not answer".into()),
                            ),
                        }
                    })?;
                // `download_to` is never set on this path, so a
                // `saved_size` is the host's typed over-cap signal:
                // the body passed its 16 MiB in-memory cap and
                // `response.body` is only the truncated prefix, but
                // the status and headers — `Set-Cookie` above all —
                // are whole. It must not become a `TooLarge` error
                // here: that discarded the session cookies with the
                // body, surfacing an accepted login as
                // outcome-unknown. Hand it on instead, shaped so
                // the client's hop stores the cookies first and
                // only then rejects the body (its cap check is
                // `body.len() > body_limit`): a redirect's body is
                // never read, so it is dropped and the redirect
                // followed; any other answer keeps a `body_limit + 1`
                // marker prefix, which that check rejects.
                let over_cap_bytes = response.saved_size;
                let set_cookies = response
                    .headers
                    .iter()
                    .filter(|h| h.name.eq_ignore_ascii_case("set-cookie"))
                    .map(|h| h.value.clone())
                    .collect();
                let headers: Vec<(String, String)> = response
                    .headers
                    .into_iter()
                    .map(|h| (h.name, h.value))
                    .collect();
                let body = match over_cap_bytes {
                    None => response.body,
                    Some(bytes_seen) => {
                        let redirect = matches!(response.status, 301 | 302 | 303 | 307 | 308)
                            && headers
                                .iter()
                                .any(|(name, _)| name.eq_ignore_ascii_case("location"));
                        tracing::warn!(
                            status = response.status,
                            bytes_seen,
                            body_limit,
                            redirect,
                            kind = "too_large",
                            "erp hop over cap; status/headers/cookies preserved"
                        );
                        if redirect {
                            Vec::new()
                        } else if let Some(marker) = body_limit.checked_add(1) {
                            let mut body = response.body;
                            body.truncate(marker);
                            body.resize(marker, 0);
                            body
                        } else {
                            response.body
                        }
                    }
                };
                // A whole over-`body_limit` body (under the host cap,
                // over a smaller per-fetch limit) is likewise handed
                // on, not rejected here, for the same cookie-first
                // verdict in the client's hop.
                Ok(erp_proto::http::Response {
                    status: response.status,
                    headers,
                    set_cookies,
                    body,
                })
            }
        }
    }
}

impl erp_client::Transport for ErpTransport {
    async fn send(
        &self,
        request: erp_proto::http::Request,
        body_limit: usize,
    ) -> Result<erp_proto::http::Response, erp_client::TransportError> {
        self.send_hop(request, body_limit, None).await
    }

    async fn send_with_timeouts(
        &self,
        request: erp_proto::http::Request,
        body_limit: usize,
        timeouts: erp_client::HopTimeouts,
    ) -> Result<erp_proto::http::Response, erp_client::TransportError> {
        self.send_hop(request, body_limit, Some(timeouts)).await
    }
}

#[cfg(test)]
mod tests;
