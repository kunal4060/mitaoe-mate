//! Origin pinning and URL resolution.
//!
//! Credentials and session cookies may only ever travel to the ERP
//! origin (`https://mitaoe.mastersofterp.in`). That is enforced by
//! construction: an [`Origin`] can only be the ERP origin or a
//! loopback mock origin for tests, and every URL the client sends
//! to — login page, form action, captcha image, redirect hop,
//! discovered menu href — is resolved and checked against the pin
//! before any bytes leave. An off-pin target is drift, never a hop
//! to follow (PHASE-F §8.3).
//!
//! Hand-rolled on purpose: the client needs scheme/host/port/path
//! splitting and relative resolution, not a general URL library,
//! and a small auditable parser beats a dependency for the one
//! check that keeps credentials on-host. Userinfo, control bytes
//! and non-http(s) schemes (`javascript:`, `data:`, …) are refused
//! outright.

use erp_proto::{ERP_HOST, ERP_ORIGIN};

/// The one origin this client may talk to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    scheme: String,
    host: String,
    port: Option<u16>,
    /// `scheme://host[:port]`, no trailing slash.
    base: String,
    loopback_mock: bool,
}

impl Origin {
    /// The production ERP origin.
    pub fn erp() -> Self {
        Self {
            scheme: "https".to_string(),
            host: ERP_HOST.to_string(),
            port: None,
            base: ERP_ORIGIN.to_string(),
            loopback_mock: false,
        }
    }

    /// Parse and validate an origin string. Only the ERP origin and
    /// loopback mock origins (`http://127.0.0.1[:port]`,
    /// `http://localhost[:port]`, `http://[::1][:port]`) are
    /// accepted — there is no constructor for "some other host", so
    /// no configuration mistake can point credentials elsewhere.
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.contains('#') {
            return Err("origin must not carry a fragment".to_string());
        }
        let parts = split_url(raw).ok_or_else(|| "malformed origin".to_string())?;
        if !parts.path.is_empty() && parts.path != "/" {
            return Err("origin must not carry a path".to_string());
        }
        if parts.query.is_some() {
            return Err("origin must not carry a query".to_string());
        }
        let is_erp = parts.scheme == "https" && parts.host == ERP_HOST && parts.port.is_none();
        let is_loopback = parts.scheme == "http"
            && matches!(parts.host.as_str(), "127.0.0.1" | "localhost" | "::1");
        if !is_erp && !is_loopback {
            return Err("origin is neither the ERP origin nor a loopback mock origin".to_string());
        }
        let base = match parts.port {
            Some(port) if parts.host.contains(':') => {
                format!("{}://[{}]:{}", parts.scheme, parts.host, port)
            }
            Some(port) => format!("{}://{}:{}", parts.scheme, parts.host, port),
            None if parts.host.contains(':') => format!("{}://[{}]", parts.scheme, parts.host),
            None => format!("{}://{}", parts.scheme, parts.host),
        };
        Ok(Self {
            scheme: parts.scheme,
            host: parts.host,
            port: parts.port,
            base,
            loopback_mock: is_loopback,
        })
    }

    pub fn scheme(&self) -> &str {
        &self.scheme
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    /// True for a loopback mock origin (tests only; production
    /// construction is [`Origin::erp`]).
    pub fn is_loopback_mock(&self) -> bool {
        self.loopback_mock
    }

    /// Absolute URL for an absolute path on this origin.
    pub fn url_for_path(&self, path: &str) -> String {
        if path.starts_with('/') {
            format!("{}{}", self.base, path)
        } else {
            format!("{}/{}", self.base, path)
        }
    }

    /// Resolve `href` (as found in served HTML or a `Location`
    /// header) against `page_url`, then check the pin. Returns the
    /// absolute URL to send to, or `None` when the target is
    /// off-pin, non-http(s), carries userinfo/control bytes, or is
    /// otherwise not a URL this client will ever request.
    pub fn resolve(&self, page_url: &str, href: &str) -> Option<String> {
        let href = href.trim();
        if href.is_empty() || href.bytes().any(|b| b.is_ascii_control() || b == b'\\') {
            return None;
        }
        // Fragment never travels.
        let href = href.split('#').next().unwrap_or_default();
        if href.is_empty() {
            return None;
        }
        let absolute = if let Some(rest) = href.strip_prefix("//") {
            format!("{}://{}", self.scheme, rest)
        } else if has_scheme(href) {
            href.to_string()
        } else if let Some(path) = href.strip_prefix('/') {
            self.url_for_path(&format!("/{path}"))
        } else if let Some(query) = href.strip_prefix('?') {
            let page = split_url(page_url)?;
            format!("{}?{}", self.url_for_path(&page.path), query)
        } else {
            // Relative to the page's directory.
            let page = split_url(page_url)?;
            let dir = match page.path.rfind('/') {
                Some(idx) => page.path.get(..=idx).unwrap_or("/"),
                None => "/",
            };
            self.url_for_path(&format!("{dir}{href}"))
        };
        let parts = split_url(&absolute)?;
        if parts.scheme != self.scheme || parts.host != self.host || parts.port != self.port {
            return None;
        }
        // Normalise dot segments so "/a/../b" cannot smuggle a
        // different path past path-scoped cookies than the one the
        // jar checked.
        let path = normalise_path(&parts.path);
        let mut url = self.url_for_path(&path);
        if let Some(query) = parts.query.filter(|q| !q.is_empty()) {
            url.push('?');
            url.push_str(&encode_spaces(&query));
        }
        Some(url)
    }

    /// Path component of an on-pin URL (for cookie path matching).
    pub fn path_of(&self, url: &str) -> String {
        // Normalised, matching `resolve`: cookie path checks must
        // see the same path that will actually be sent, dot
        // segments included.
        split_url(url).map_or_else(|| "/".to_string(), |parts| normalise_path(&parts.path))
    }
}

struct UrlParts {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
}

fn has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        && scheme
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_alphabetic())
}

/// Split an absolute http(s) URL. Refuses userinfo, control bytes,
/// spaces in the authority, and non-http(s) schemes.
fn split_url(url: &str) -> Option<UrlParts> {
    if url.bytes().any(|b| b.is_ascii_control()) {
        return None;
    }
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or_default();
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path_query) = (
        rest.get(..authority_end).unwrap_or_default(),
        rest.get(authority_end..).unwrap_or_default(),
    );
    if authority.is_empty() || authority.contains('@') || authority.contains(' ') {
        return None;
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        let (host, tail) = stripped.split_once(']')?;
        let port = match tail.strip_prefix(':') {
            Some(p) => Some(p.parse::<u16>().ok()?),
            None if tail.is_empty() => None,
            None => return None,
        };
        (host.to_ascii_lowercase(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((host, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
                (host.to_ascii_lowercase(), Some(p.parse::<u16>().ok()?))
            }
            _ => (authority.to_ascii_lowercase(), None),
        }
    };
    if host.is_empty() {
        return None;
    }
    // Default ports normalise away so ":443" still matches the pin.
    let port = match (scheme.as_str(), port) {
        ("https", Some(443)) | ("http", Some(80)) => None,
        (_, port) => port,
    };
    let (path, query) = match path_query.split_once('?') {
        Some((path, query)) => (path.to_string(), Some(query.to_string())),
        None => (path_query.to_string(), None),
    };
    let path = if path.is_empty() {
        "/".to_string()
    } else {
        encode_spaces(&path)
    };
    Some(UrlParts {
        scheme,
        host,
        port,
        path,
        query,
    })
}

fn encode_spaces(text: &str) -> String {
    text.replace(' ', "%20")
}

/// Resolve `.`/`..` segments without ever escaping the root.
fn normalise_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        // Percent-encoded dots are dot segments to many servers;
        // normalise them too so the checked path is the sent path.
        let lower = segment.to_ascii_lowercase();
        match lower.as_str() {
            "" | "." | "%2e" => {}
            ".." | ".%2e" | "%2e." | "%2e%2e" => {
                segments.pop();
            }
            _ => segments.push(segment),
        }
    }
    let mut out = String::from("/");
    out.push_str(&segments.join("/"));
    if path.ends_with('/') && !out.ends_with('/') {
        out.push('/');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_erp_and_loopback_origins_exist() {
        assert!(Origin::parse("https://mitaoe.mastersofterp.in").is_ok());
        assert!(Origin::parse("https://mitaoe.mastersofterp.in:443/").is_ok());
        assert!(Origin::parse("http://127.0.0.1:8123").is_ok());
        assert!(Origin::parse("http://localhost:8123").is_ok());
        for raw in [
            "https://other.mastersofterp.in",
            "https://mastersofterp.in",
            "http://mitaoe.mastersofterp.in",
            "https://mitaoe.mastersofterp.in.evil.example",
            "https://evil.example",
            "https://mitaoe.mastersofterp.in/login",
            "javascript:alert(1)",
        ] {
            assert!(Origin::parse(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn resolve_pins_every_target() {
        let origin = Origin::erp();
        let page = "https://mitaoe.mastersofterp.in/enc123/home";
        assert_eq!(
            origin.resolve(page, "/enc456/od").as_deref(),
            Some("https://mitaoe.mastersofterp.in/enc456/od")
        );
        assert_eq!(
            origin.resolve(page, "sibling").as_deref(),
            Some("https://mitaoe.mastersofterp.in/enc123/sibling")
        );
        assert_eq!(
            origin
                .resolve(page, "https://mitaoe.mastersofterp.in/a?b=c#frag")
                .as_deref(),
            Some("https://mitaoe.mastersofterp.in/a?b=c")
        );
        assert_eq!(
            origin
                .resolve(page, "https://mitaoe.mastersofterp.in?x=1")
                .as_deref(),
            Some("https://mitaoe.mastersofterp.in/?x=1")
        );
        assert_eq!(
            origin.resolve(page, "/a/%2e%2e/b").as_deref(),
            Some("https://mitaoe.mastersofterp.in/b")
        );
        for href in [
            "https://other.mastersofterp.in/enc",
            "https://evil.example/enc",
            "//evil.example/enc",
            "http://mitaoe.mastersofterp.in/enc",
            "javascript:void(0)",
            "data:text/html,hi",
            "https://user:pass@mitaoe.mastersofterp.in/enc",
            "",
            "#section",
        ] {
            assert_eq!(origin.resolve(page, href), None, "{href}");
        }
    }
}
