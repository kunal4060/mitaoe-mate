//! reqwest transport (feature `reqwest`): desktop, MCP and tests.
//!
//! rustls + ring + bundled webpki roots at runtime, like
//! `page-client`, via a preconfigured TLS config — the system
//! certificate store is never read. That is not a graph property:
//! reqwest's `rustls-no-provider` still pulls
//! `rustls-platform-verifier` and its helpers into this feature's
//! graph (preconfiguring keeps them unused), and deny.toml bans
//! OpenSSL/native-tls/aws-lc, not the verifier crates. The shipped
//! Android build enables no `reqwest` feature, so none of this is
//! in the phone library.
//! Redirects are never followed and reqwest's cookie store is
//! never enabled: the client's host-pinned jar is the only jar.
//! Body caps are enforced while streaming, and failures are
//! classified never-sent vs sent-unknown for the attempt gate
//! (see [`crate::transport`]).

use std::sync::Arc;
use std::time::Duration;

use erp_proto::http::{MAX_RESPONSE_HEADERS, Method, Request, Response};

use crate::transport::{HopTimeouts, Transport, TransportError, TransportErrorKind};

/// One-hop reqwest transport. Clone shares the connection pool.
#[derive(Clone)]
pub struct ReqwestTransport {
    client: reqwest::Client,
}

impl std::fmt::Debug for ReqwestTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReqwestTransport").finish_non_exhaustive()
    }
}

impl ReqwestTransport {
    /// Default timeouts: 10 s connect, 30 s whole hop.
    pub fn new() -> Result<Self, TransportError> {
        Self::with_timeouts(Duration::from_secs(10), Duration::from_secs(30))
    }

    pub fn with_timeouts(
        connect_timeout: Duration,
        request_timeout: Duration,
    ) -> Result<Self, TransportError> {
        // Webpki roots only: no bundled intermediate for the
        // mitaoe.mastersofterp.in chain (unlike legacy
        // page-client's Sectigo extra root), and no certificate
        // pinning. That is a conscious decision — credential
        // protection is the origin pinning in `url.rs`, which
        // keeps every request on that one origin; TLS here is
        // ordinary webpki chain validation. Loopback mock
        // servers in tests speak plain http, so these roots
        // only matter for the real https ERP origin.
        let roots = rustls::RootCertStore {
            roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
        };
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|_| {
            TransportError::new(
                TransportErrorKind::InvalidRequest,
                "TLS configuration failed",
            )
        })?;
        let mut tls = tls.with_root_certificates(roots).with_no_client_auth();
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            // The client follows redirects manually, collecting
            // Set-Cookie per hop; reqwest must not.
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(connect_timeout)
            .timeout(request_timeout)
            .build()
            .map_err(|_| {
                TransportError::new(
                    TransportErrorKind::InvalidRequest,
                    "HTTP client setup failed",
                )
            })?;
        Ok(Self { client })
    }
}

impl ReqwestTransport {
    async fn send_inner(
        &self,
        request: Request,
        body_limit: usize,
        whole_timeout: Option<Duration>,
    ) -> Result<Response, TransportError> {
        let method = match request.method {
            Method::Get => reqwest::Method::GET,
            Method::Post => reqwest::Method::POST,
        };
        let mut builder = self.client.request(method, &request.url);
        for (name, value) in &request.headers {
            // `builder.header` panics on an invalid name/value; a
            // cookie/referer value carrying CRLF or non-ASCII must
            // refuse as never-sent, never crash the login dance.
            let Ok(name) = reqwest::header::HeaderName::from_bytes(name.as_bytes()) else {
                return Err(TransportError::new(
                    TransportErrorKind::InvalidRequest,
                    "request header name is invalid",
                ));
            };
            let Ok(value) = reqwest::header::HeaderValue::from_str(value) else {
                return Err(TransportError::new(
                    TransportErrorKind::InvalidRequest,
                    "request header value is invalid",
                ));
            };
            builder = builder.header(name, value);
        }
        builder = builder.body(request.body);
        if let Some(whole) = whole_timeout {
            // Per-request whole-hop budget (the login path).
            // reqwest has no per-request connect timeout — the
            // client-level one from `with_timeouts` still bounds
            // connecting.
            builder = builder.timeout(whole);
        }
        let mut response = builder.send().await.map_err(classify_error)?;

        // Cap up front when the server declares a length, then
        // enforce while streaming regardless.
        if response
            .content_length()
            .is_some_and(|len| len > body_limit as u64)
        {
            return Err(TransportError::new(
                TransportErrorKind::TooLarge,
                "response body over cap",
            ));
        }
        let status = response.status().as_u16();
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut set_cookies: Vec<String> = Vec::new();
        for (name, value) in response.headers() {
            // Silently truncating could drop a Location/Set-Cookie
            // past the cap and misread the hop; over-cap is an
            // unreadable response, not a shorter one.
            if headers.len() + set_cookies.len() >= MAX_RESPONSE_HEADERS {
                return Err(TransportError::new(
                    TransportErrorKind::TooLarge,
                    "response headers over cap",
                ));
            }
            let Ok(value) = value.to_str() else {
                // A non-UTF8 Location/Set-Cookie cannot be read
                // faithfully; dropping it would misread the hop
                // (lost session cookie, lost redirect). Other
                // headers are diagnostics and may be skipped.
                if name.as_str().eq_ignore_ascii_case("set-cookie")
                    || name.as_str().eq_ignore_ascii_case("location")
                {
                    return Err(TransportError::sent_unknown(
                        "ERP answered with an unreadable header",
                    ));
                }
                continue;
            };
            if name.as_str().eq_ignore_ascii_case("set-cookie") {
                set_cookies.push(value.to_string());
            } else {
                headers.push((name.as_str().to_string(), value.to_string()));
            }
        }
        let mut body: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if body.len().saturating_add(chunk.len()) > body_limit {
                        return Err(TransportError::new(
                            TransportErrorKind::TooLarge,
                            "response body over cap",
                        ));
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(error) => return Err(classify_error(error)),
            }
        }
        Ok(Response {
            status,
            headers,
            set_cookies,
            body,
        })
    }
}

impl Transport for ReqwestTransport {
    async fn send(&self, request: Request, body_limit: usize) -> Result<Response, TransportError> {
        self.send_inner(request, body_limit, None).await
    }

    async fn send_with_timeouts(
        &self,
        request: Request,
        body_limit: usize,
        timeouts: HopTimeouts,
    ) -> Result<Response, TransportError> {
        self.send_inner(request, body_limit, Some(timeouts.whole))
            .await
    }
}

/// reqwest error → gate-relevant kind. Connect/DNS/TLS-handshake
/// failures mean no request bytes left; everything else (timeout
/// waiting, dropped mid-response, decode) is sent-unknown, the
/// conservative side for a login attempt. Messages carry no URL.
fn classify_error(error: reqwest::Error) -> TransportError {
    if error.is_connect() {
        TransportError::never_sent("could not connect to the ERP")
    } else if error.is_builder() {
        TransportError::new(
            TransportErrorKind::InvalidRequest,
            "request could not be built",
        )
    } else if error.is_timeout() {
        TransportError::sent_unknown("ERP did not answer in time")
    } else {
        TransportError::sent_unknown("connection to the ERP failed mid-request")
    }
}
