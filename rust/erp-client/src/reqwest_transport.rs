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

use erp_proto::http::{
    MAX_HEADER_VALUE_BYTES, MAX_LOCATION_VALUE_BYTES, MAX_RESPONSE_HEADERS, MAX_SET_COOKIE_BYTES,
    Method, Request, Response,
};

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

        let status = response.status().as_u16();
        // Cap up front when the server declares a length, then
        // enforce while streaming regardless.
        if let Some(len) = response
            .content_length()
            .filter(|len| *len > body_limit as u64)
        {
            return Err(TransportError::too_large(format!(
                "kind=oversize stack=reqwest exc=ContentLength bytes={len} status={status}"
            )));
        }
        // Header caps are non-fatal here too: a header flood or an
        // oversized junk header must not turn an answered hop —
        // above all a successful login — into outcome-unknown.
        // Essentials are collected wherever they sit in the block
        // (first valid `Location` up to its larger bound, first
        // `Content-Type`, valid `Set-Cookie` values up to theirs);
        // other headers are kept in order up to the count cap and
        // dropped past it or past the generic value cap, so what
        // we clone stays bounded however much the server sent.
        // The client's hop sanitizes again before classifying.
        let mut headers: Vec<(String, String)> = Vec::new();
        let mut set_cookies: Vec<String> = Vec::new();
        let mut seen_location = false;
        let mut seen_content_type = false;
        for (name, value) in response.headers() {
            let name = name.as_str();
            let is_cookie = name.eq_ignore_ascii_case("set-cookie");
            let is_location = name.eq_ignore_ascii_case("location");
            let is_content_type = name.eq_ignore_ascii_case("content-type");
            let Ok(value) = value.to_str() else {
                // A non-UTF8 Location/Set-Cookie cannot be read
                // faithfully; dropping it would misread the hop
                // (lost session cookie, lost redirect). Other
                // headers are diagnostics and may be skipped.
                if is_cookie || is_location {
                    return Err(TransportError::sent_unknown(
                        "ERP answered with an unreadable header",
                    ));
                }
                continue;
            };
            if is_cookie {
                if value.len() <= MAX_SET_COOKIE_BYTES && set_cookies.len() < MAX_RESPONSE_HEADERS {
                    set_cookies.push(value.to_string());
                }
            } else if is_location && !seen_location {
                if value.len() <= MAX_LOCATION_VALUE_BYTES {
                    headers.push((name.to_string(), value.to_string()));
                    seen_location = true;
                }
            } else if is_content_type && !seen_content_type {
                if value.len() <= MAX_HEADER_VALUE_BYTES {
                    headers.push((name.to_string(), value.to_string()));
                    seen_content_type = true;
                }
            } else if value.len() <= MAX_HEADER_VALUE_BYTES && headers.len() < MAX_RESPONSE_HEADERS
            {
                headers.push((name.to_string(), value.to_string()));
            }
        }
        let mut body: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if body.len().saturating_add(chunk.len()) > body_limit {
                        return Err(TransportError::too_large(format!(
                            "kind=oversize stack=reqwest exc=ResponseTooLarge bytes={} status={status}",
                            body.len().saturating_add(chunk.len())
                        )));
                    }
                    body.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(error) => return Err(classify_error_at(error, body.len() as u64, status)),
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
    classify_error_at(error, 0, 0)
}

/// As [`classify_error`], with the bytes read and status when the
/// failure landed mid-body (0 = not known yet). The message is the
/// same sanitized slug the Android stacks emit
/// (`kind=… stack=reqwest exc=… bytes=… status=…`): timeout,
/// connect and mid-body io stay distinct in logs instead of
/// collapsing into one sent-unknown line, and reqwest's own error
/// text (which can quote the URL) never rides along.
fn classify_error_at(error: reqwest::Error, bytes_read: u64, status: u16) -> TransportError {
    let bytes = if bytes_read == 0 && status == 0 {
        "-".to_string()
    } else {
        bytes_read.to_string()
    };
    let status = if (100..=999).contains(&status) {
        status.to_string()
    } else {
        "-".to_string()
    };
    let slug = |kind: &str| {
        format!("kind={kind} stack=reqwest exc=ReqwestError bytes={bytes} status={status}")
    };
    if error.is_connect() {
        TransportError::never_sent(slug("connect"))
    } else if error.is_builder() {
        TransportError::new(TransportErrorKind::InvalidRequest, slug("other"))
    } else if error.is_timeout() {
        TransportError::sent_unknown(slug("timeout"))
    } else {
        TransportError::sent_unknown(slug("io"))
    }
}
