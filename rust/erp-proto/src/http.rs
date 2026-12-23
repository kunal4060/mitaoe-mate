//! The request a page asks a transport to send and the response it gets
//! back — shapes only, no I/O (same contract as `page-proto::http`).
//!
//! Transports never follow redirects: a 3xx comes back as is, with its
//! `Location` and every `Set-Cookie`, so the session machine sees each step
//! of the login dance. The cookie jar itself lives in the transport/host
//! layer, sealed at rest; this crate only ever sees header strings.
//!
//! **Body caps are a transport contract, enforced while streaming.**
//! A parser-side cap is useless if the transport has already buffered
//! an unbounded body into memory: the transport must reject an
//! over-cap `Content-Length` up front and abort the read as soon as
//! the streamed bytes pass the cap for the kind of fetch (page,
//! download, captcha image), never `read_to_end` first and check
//! later. The constants below are those caps; [`Response::within_caps`]
//! is the belt-and-braces check on an already-built response.

use std::fmt;

/// The two methods ERP portals of this family use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// One request. `Debug` shows only the method, scheme and host: the body can
/// carry a password, the headers a session cookie, and the URL path can carry
/// a session-scoped encrypted href, which must never be logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Whether the transport may send it again after a failed attempt.
    /// False for actions (a form submitted twice is two submissions).
    /// Read pages are idempotent and keep this true.
    pub retry: bool,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
            retry: true,
        }
    }

    /// A `POST` with an `application/x-www-form-urlencoded` body. Not
    /// retryable by default: a form submitted twice is two submissions
    /// (login attempts count). Read-only form posts opt in with
    /// [`Request::retryable`].
    pub fn form(url: impl Into<String>, pairs: &[(&str, &str)]) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers: vec![(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            )],
            body: form_encode(pairs).into_bytes(),
            retry: false,
        }
    }

    /// Sent at most once: see [`Request::retry`].
    pub fn once(mut self) -> Self {
        self.retry = false;
        self
    }

    /// The transport may send this again after a failed attempt. Only for
    /// idempotent reads; never for actions or login.
    pub fn retryable(mut self) -> Self {
        self.retry = true;
        self
    }

    /// Adds a header. An invalid name (empty / non-token) or a value
    /// carrying control bytes (CR/LF above all) is dropped, never
    /// stored: header values here are partly server-derived
    /// (Referer/page URLs), and re-emitting a CRLF-bearing value at
    /// the transport is header injection (or a transport panic).
    /// Same syntax rule as [`Response::within_caps`].
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let (name, value) = (name.into(), value.into());
        let valid_name = valid_header_name(&name);
        let valid_value =
            value.len() <= MAX_HEADER_VALUE_BYTES && valid_header_value_syntax(&value);
        // Count cap as well as syntax: server-derived header lists
        // (e.g. forwarding a response's headers) must not grow a
        // request without bound. Same ceiling as responses.
        if valid_name && valid_value && self.headers.len() < MAX_RESPONSE_HEADERS {
            self.headers.push((name, value));
        }
        self
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Scheme + host only: path segments can be session-encrypted hrefs,
        // and userinfo/query/fragment can carry secrets.
        let origin = match self.url.split_once("://") {
            Some((scheme, rest)) => {
                // Only a well-formed scheme is shown: anything else in
                // that position is caller-controlled text that could be
                // a secret pasted into a URL-shaped string.
                // Allowlist, not shape: a secret pasted before `://`
                // is usually a syntactically valid scheme too. Only
                // http/https origins are ever shown.
                let scheme_ok =
                    scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http");
                if !scheme_ok {
                    "<redacted>".to_string()
                } else {
                    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
                    let host = authority.rsplit('@').next().unwrap_or_default();
                    // Hosts are shown, but never raw control/space bytes
                    // (log forging) — a host carrying those is not a host.
                    if host.chars().any(|c| c.is_control() || c.is_whitespace()) {
                        format!("{}://<redacted>", scheme.to_ascii_lowercase())
                    } else {
                        format!("{}://{host}", scheme.to_ascii_lowercase())
                    }
                }
            }
            None => "<relative>".to_string(),
        };
        f.debug_struct("Request")
            .field("method", &self.method)
            .field("origin", &origin)
            .field("retry", &self.retry)
            .finish_non_exhaustive()
    }
}

/// Largest ERP page body a transport may buffer. Matches the Android
/// host's in-memory buffer (`MAX_IN_MEMORY_BODY_BYTES` in
/// `AndroidHttp.kt`): the post-login dashboard can exceed the old
/// 4 MiB cap, and rejecting it discarded the session cookies with
/// the body, surfacing as a login outcome-unknown after a long wait.
/// The parser cap (`parsers::mock_html::MAX_BODY_BYTES`) is this
/// same constant: a smaller parse bound would reject, after login,
/// the dashboard this cap was raised to accept.
pub const MAX_RESPONSE_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Largest host download (admit-card / registration-slip PDF, notice
/// attachment) a transport may buffer in memory. Larger files must
/// stream to disk under the same abort-past-the-cap rule, not into a
/// `Vec`.
pub const MAX_DOWNLOAD_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Largest captcha image a transport may buffer. A captcha is a small
/// rendered image; anything near this size is not one, and decoding
/// dimensions from an uncapped image is how a tiny compressed payload
/// becomes a multi-gigabyte pixel allocation.
pub const MAX_CAPTCHA_IMAGE_BYTES: usize = 512 * 1024;
/// Most response headers / `Set-Cookie` values kept, and the longest
/// single header name/value. Header blocks are server-controlled too.
pub const MAX_RESPONSE_HEADERS: usize = 128;
pub const MAX_HEADER_NAME_BYTES: usize = 256;
pub const MAX_HEADER_VALUE_BYTES: usize = 8 * 1024;
/// Longest `Location` value kept. A redirect target is essential —
/// dropping it loses the post-login dashboard hop — and an ERP
/// session-scoped URL can legitimately run past the generic header
/// cap, so `Location` gets its own, larger bound. Still bounded: a
/// value past this is dropped by
/// [`Response::drop_oversized_nonessential_headers`], never followed.
pub const MAX_LOCATION_VALUE_BYTES: usize = 64 * 1024;
/// Longest single `Set-Cookie` value kept. A session cookie is
/// essential — dropping it loses the login the body just proved —
/// and an ASP.NET auth cookie can run past the generic header cap,
/// so cookies get the same larger bound as `Location`. The cookie
/// jar enforces this same constant when storing.
pub const MAX_SET_COOKIE_BYTES: usize = 64 * 1024;

/// RFC 9110 token characters for a field name.
fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_HEADER_NAME_BYTES
        && name.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'!' | b'#'
                        | b'$'
                        | b'%'
                        | b'&'
                        | b'\''
                        | b'*'
                        | b'+'
                        | b'-'
                        | b'.'
                        | b'^'
                        | b'_'
                        | b'`'
                        | b'|'
                        | b'~'
                )
        })
}

/// Field-value syntax, length aside: HTAB and visible/obs-text
/// bytes, never other controls (CR/LF above all).
fn valid_header_value_syntax(value: &str) -> bool {
    value
        .bytes()
        .all(|b| b == b'\t' || (0x20..=0x7e).contains(&b) || b >= 0x80)
}

/// The value-length cap for a response header: `Location` is
/// essential and gets its larger bound, everything else the
/// generic one.
fn header_value_cap(name: &str) -> usize {
    if name.eq_ignore_ascii_case("location") {
        MAX_LOCATION_VALUE_BYTES
    } else {
        MAX_HEADER_VALUE_BYTES
    }
}

/// One response, redirects unfollowed. `set_cookies` carries each raw
/// `Set-Cookie` header value for the host's cookie jar to store.
#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub set_cookies: Vec<String>,
    pub body: Vec<u8>,
}

impl Response {
    /// Case-insensitive header lookup (first match).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// True when this response is inside the caps for a fetch whose
    /// body limit is `body_limit` (one of the `MAX_*_BYTES`
    /// constants): body size, header/cookie counts, header
    /// name/value lengths, and header syntax. A name carrying
    /// whitespace/control bytes (or a value/cookie carrying CR/LF)
    /// is not a header a transport may hand onward — re-emitting it
    /// anywhere would be header injection — so it fails the check
    /// like an oversized one. `Location` and `Set-Cookie` are
    /// essential and get their larger bounds
    /// ([`MAX_LOCATION_VALUE_BYTES`], [`MAX_SET_COOKIE_BYTES`]).
    /// Transports enforce the same limits while streaming; this
    /// catches a transport that did not.
    pub fn within_caps(&self, body_limit: usize) -> bool {
        self.body.len() <= body_limit
            && self.headers.len() <= MAX_RESPONSE_HEADERS
            && self.set_cookies.len() <= MAX_RESPONSE_HEADERS
            && self.headers.iter().all(|(name, value)| {
                valid_header_name(name)
                    && value.len() <= header_value_cap(name)
                    && valid_header_value_syntax(value)
            })
            && self.set_cookies.iter().all(|cookie| {
                cookie.len() <= MAX_SET_COOKIE_BYTES && valid_header_value_syntax(cookie)
            })
    }

    /// Drop headers/cookies that are oversized or syntactically
    /// invalid instead of letting them fail the whole response.
    ///
    /// A header block is server-controlled decoration around the
    /// answer that matters — status, body and session cookies. An
    /// ERP (or a proxy in front of it) answering a successful login
    /// with more than [`MAX_RESPONSE_HEADERS`] headers, or one
    /// junk header past [`MAX_HEADER_VALUE_BYTES`], must not turn
    /// that success into an outcome-unknown: the nonessential
    /// headers are dropped and classification proceeds on
    /// status/body exactly as if they had never been sent.
    ///
    /// What is preserved, in priority order:
    /// - the first syntactically valid `Location` (up to
    ///   [`MAX_LOCATION_VALUE_BYTES`]) and first valid
    ///   `Content-Type`, wherever they sit in the block — junk
    ///   headers ahead of them cannot push them past the count cap;
    /// - every other valid, in-cap header, in order, up to
    ///   [`MAX_RESPONSE_HEADERS`] total;
    /// - syntactically valid `Set-Cookie` values up to
    ///   [`MAX_SET_COOKIE_BYTES`] each, scanning the whole list so
    ///   invalid/oversized entries ahead of the session cookie do
    ///   not consume its slot, up to [`MAX_RESPONSE_HEADERS`].
    ///
    /// Status and body are untouched: an over-cap *body* stays
    /// fatal at the caller, exactly as before. After this call the
    /// response satisfies [`Response::within_caps`] for any body
    /// limit the body itself satisfies.
    pub fn drop_oversized_nonessential_headers(&mut self) {
        let mut keep = vec![false; self.headers.len()];
        let mut kept = 0usize;
        // Essential headers first, regardless of position.
        for essential in ["location", "content-type"] {
            for (flag, (name, value)) in keep.iter_mut().zip(self.headers.iter()) {
                if name.eq_ignore_ascii_case(essential)
                    && valid_header_name(name)
                    && value.len() <= header_value_cap(name)
                    && valid_header_value_syntax(value)
                {
                    *flag = true;
                    kept += 1;
                    break;
                }
            }
        }
        for (flag, (name, value)) in keep.iter_mut().zip(self.headers.iter()) {
            if kept >= MAX_RESPONSE_HEADERS {
                break;
            }
            if !*flag
                && valid_header_name(name)
                && value.len() <= header_value_cap(name)
                && valid_header_value_syntax(value)
            {
                *flag = true;
                kept += 1;
            }
        }
        let mut flags = keep.into_iter();
        self.headers.retain(|_| flags.next().unwrap_or(false));
        self.set_cookies.retain(|cookie| {
            cookie.len() <= MAX_SET_COOKIE_BYTES && valid_header_value_syntax(cookie)
        });
        self.set_cookies.truncate(MAX_RESPONSE_HEADERS);
    }

    /// Body as text, lossy: ERP pages are HTML/JSON, and a stray byte must
    /// not fail a whole page parse. `None` when the body is over the
    /// page cap — converting first would allocate a second full copy
    /// of an already-oversized body before any parser cap could run.
    pub fn body_text(&self) -> Option<String> {
        if self.body.len() > MAX_RESPONSE_BODY_BYTES {
            return None;
        }
        Some(String::from_utf8_lossy(&self.body).into_owned())
    }
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish_non_exhaustive()
    }
}

/// `application/x-www-form-urlencoded` encoding (RFC 3986 unreserved set
/// plus `*`, space as `+`), matching what browser form posts send.
pub fn form_encode(pairs: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (i, (key, value)) in pairs.iter().enumerate() {
        if i > 0 {
            out.push('&');
        }
        encode_into(&mut out, key);
        out.push('=');
        encode_into(&mut out, value);
    }
    out
}

fn encode_into(out: &mut String, text: &str) {
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn form_encoding_escapes_reserved_bytes() {
        assert_eq!(
            form_encode(&[("user id", "a+b@c"), ("next", "/home?x=1")]),
            "user+id=a%2Bb%40c&next=%2Fhome%3Fx%3D1"
        );
    }

    #[test]
    fn response_caps_reject_oversized_bodies_and_headers() {
        let ok = Response {
            status: 200,
            headers: vec![("Content-Type".into(), "text/html".into())],
            set_cookies: vec!["sid=abc".into()],
            body: b"<html></html>".to_vec(),
        };
        assert!(ok.within_caps(MAX_RESPONSE_BODY_BYTES));
        assert_eq!(ok.body_text().as_deref(), Some("<html></html>"));

        // The page cap matches the Android host's 16 MiB in-memory
        // buffer, so a dashboard between the old 4 MiB cap and this
        // one is accepted whole instead of discarded with its
        // session cookies.
        assert_eq!(MAX_RESPONSE_BODY_BYTES, 16 * 1024 * 1024);
        let mut at_cap = ok.clone();
        at_cap.body = vec![b'x'; MAX_RESPONSE_BODY_BYTES];
        assert!(at_cap.within_caps(MAX_RESPONSE_BODY_BYTES));
        assert!(at_cap.body_text().is_some());

        let mut big_body = ok.clone();
        big_body.body = vec![b'x'; MAX_RESPONSE_BODY_BYTES + 1];
        assert!(!big_body.within_caps(MAX_RESPONSE_BODY_BYTES));
        assert_eq!(big_body.body_text(), None);
        // The limit is per fetch kind, not one global number: a
        // body over the page cap can still be inside a larger
        // caller-supplied limit, and the download cap is its own
        // bound.
        assert!(big_body.within_caps(MAX_RESPONSE_BODY_BYTES + 1));
        assert_eq!(MAX_DOWNLOAD_BODY_BYTES, 16 * 1024 * 1024);

        let mut many_headers = ok.clone();
        many_headers.headers = (0..=MAX_RESPONSE_HEADERS)
            .map(|i| (format!("x-{i}"), "v".into()))
            .collect();
        assert!(!many_headers.within_caps(MAX_RESPONSE_BODY_BYTES));

        // Essential headers get their larger bounds: a session
        // cookie or redirect target past the generic 8 KiB cap is
        // still inside caps, past its own bound it is not.
        let mut long_cookie = ok.clone();
        long_cookie.set_cookies = vec!["x".repeat(MAX_HEADER_VALUE_BYTES + 1)];
        assert!(long_cookie.within_caps(MAX_RESPONSE_BODY_BYTES));
        long_cookie.set_cookies = vec!["x".repeat(MAX_SET_COOKIE_BYTES + 1)];
        assert!(!long_cookie.within_caps(MAX_RESPONSE_BODY_BYTES));

        let mut long_location = ok.clone();
        long_location.headers = vec![(
            "Location".into(),
            format!("/home?{}", "x".repeat(MAX_HEADER_VALUE_BYTES)),
        )];
        assert!(long_location.within_caps(MAX_RESPONSE_BODY_BYTES));
        long_location.headers = vec![(
            "Location".into(),
            format!("/home?{}", "x".repeat(MAX_LOCATION_VALUE_BYTES)),
        )];
        assert!(!long_location.within_caps(MAX_RESPONSE_BODY_BYTES));

        // A nonessential header past the generic cap still fails.
        let mut long_junk = ok.clone();
        long_junk.headers = vec![("X-Junk".into(), "x".repeat(MAX_HEADER_VALUE_BYTES + 1))];
        assert!(!long_junk.within_caps(MAX_RESPONSE_BODY_BYTES));

        // Header injection shapes fail the cap check too: a name or
        // value carrying CR/LF (or a name with whitespace) is not a
        // header any layer may re-emit.
        for (name, value) in [
            ("X-Test\r\nInjected", "v"),
            ("X Test", "v"),
            ("", "v"),
            ("X-Test", "v\r\nInjected: 1"),
            ("X-Test", "v\u{0007}"),
        ] {
            let mut bad = ok.clone();
            bad.headers = vec![(name.into(), value.into())];
            assert!(
                !bad.within_caps(MAX_RESPONSE_BODY_BYTES),
                "header {name:?}: {value:?} must fail caps"
            );
        }
        let mut bad_cookie = ok;
        bad_cookie.set_cookies = vec!["sid=abc\r\nInjected: 1".into()];
        assert!(!bad_cookie.within_caps(MAX_RESPONSE_BODY_BYTES));
    }

    #[test]
    fn dropping_oversized_headers_preserves_essentials_and_body() {
        // A successful-login-shaped answer buried in junk: more
        // than the count cap of headers ahead of the essentials,
        // oversized and injection-shaped nonessential headers, an
        // oversized-but-essential Location and session cookie, and
        // invalid cookies ahead of the real one.
        let location = format!("/home?{}", "x".repeat(MAX_HEADER_VALUE_BYTES));
        let session_cookie = format!("sid={}; Path=/", "y".repeat(MAX_HEADER_VALUE_BYTES));
        let mut headers: Vec<(String, String)> = (0..MAX_RESPONSE_HEADERS + 50)
            .map(|i| (format!("x-junk-{i}"), "v".into()))
            .collect();
        headers.push(("X-Huge".into(), "z".repeat(MAX_HEADER_VALUE_BYTES + 1)));
        headers.push(("Bad Name".into(), "v".into()));
        headers.push(("X-Injected".into(), "v\r\nInjected: 1".into()));
        headers.push(("Location".into(), location.clone()));
        headers.push(("Content-Type".into(), "text/html".into()));
        let mut set_cookies = vec![
            "bad=1\r\nInjected: 1".to_string(),
            "x".repeat(MAX_SET_COOKIE_BYTES + 1),
        ];
        set_cookies.push(session_cookie.clone());
        let mut response = Response {
            status: 302,
            headers,
            set_cookies,
            body: b"dashboard".to_vec(),
        };
        assert!(!response.within_caps(MAX_RESPONSE_BODY_BYTES));

        response.drop_oversized_nonessential_headers();

        assert_eq!(response.status, 302);
        assert_eq!(response.body, b"dashboard".to_vec());
        assert!(response.headers.len() <= MAX_RESPONSE_HEADERS);
        assert_eq!(response.header("location"), Some(location.as_str()));
        assert_eq!(response.header("content-type"), Some("text/html"));
        assert_eq!(response.header("x-huge"), None);
        assert_eq!(response.header("x-injected"), None);
        assert_eq!(response.set_cookies, vec![session_cookie]);
        assert!(response.within_caps(MAX_RESPONSE_BODY_BYTES));

        // A Location past even its essential bound is dropped,
        // not followed; the rest of the answer survives.
        let mut response = Response {
            status: 302,
            headers: vec![(
                "Location".into(),
                format!("/home?{}", "x".repeat(MAX_LOCATION_VALUE_BYTES)),
            )],
            set_cookies: Vec::new(),
            body: Vec::new(),
        };
        response.drop_oversized_nonessential_headers();
        assert_eq!(response.header("location"), None);
        assert!(response.within_caps(MAX_RESPONSE_BODY_BYTES));

        // The body is never sanitized away: an over-cap body
        // still fails caps after header dropping, so the caller
        // keeps its fatal-body verdict.
        let mut response = Response {
            status: 200,
            headers: vec![("X-Huge".into(), "z".repeat(MAX_HEADER_VALUE_BYTES + 1))],
            set_cookies: Vec::new(),
            body: vec![b'x'; MAX_RESPONSE_BODY_BYTES + 1],
        };
        response.drop_oversized_nonessential_headers();
        assert!(response.headers.is_empty());
        assert!(!response.within_caps(MAX_RESPONSE_BODY_BYTES));
    }

    #[test]
    fn request_debug_hides_query_and_body() {
        let req = Request::form(
            "https://user:pw@example.invalid/enc-href-abc/login?tok=secret#frag",
            &[("pw", "hunter2")],
        );
        let shown = format!("{req:?}");
        assert!(shown.contains("https://example.invalid"), "{shown}");
        for secret in ["secret", "hunter2", "enc-href-abc", "user:pw", "frag"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
        // Form posts are not retryable unless explicitly opted in.
        assert!(!req.retry);
        assert!(req.retryable().retry);
        assert!(Request::get("https://example.invalid/").retry);
    }

    #[test]
    fn request_header_drops_injection_shapes() {
        let req = Request::get("https://example.invalid/")
            .header("Referer", "https://example.invalid/ok")
            .header("Referer", "https://example.invalid/\r\nCookie: injected")
            .header("Bad Name", "v")
            .header("", "v");
        assert_eq!(
            req.headers,
            vec![(
                "Referer".to_string(),
                "https://example.invalid/ok".to_string()
            )]
        );
        // Header count is capped too, not just syntax/length.
        let mut req = Request::get("https://example.invalid/");
        for i in 0..(MAX_RESPONSE_HEADERS + 50) {
            req = req.header(format!("X-{i}"), "v");
        }
        assert_eq!(req.headers.len(), MAX_RESPONSE_HEADERS);
    }
}
