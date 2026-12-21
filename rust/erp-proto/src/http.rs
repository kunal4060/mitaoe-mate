//! The request a page asks a transport to send and the response it gets
//! back — shapes only, no I/O (same contract as `vtop-proto::http`).
//!
//! Transports never follow redirects: a 3xx comes back as is, with its
//! `Location` and every `Set-Cookie`, so the session machine sees each step
//! of the login dance. The cookie jar itself lives in the transport/host
//! layer, sealed at rest; this crate only ever sees header strings.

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

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Scheme + host only: path segments can be session-encrypted hrefs,
        // and userinfo/query/fragment can carry secrets.
        let origin = match self.url.split_once("://") {
            Some((scheme, rest)) => {
                let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
                let host = authority.rsplit('@').next().unwrap_or_default();
                format!("{scheme}://{host}")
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

    /// Body as text, lossy: ERP pages are HTML/JSON, and a stray byte must
    /// not fail a whole page parse.
    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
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
}
