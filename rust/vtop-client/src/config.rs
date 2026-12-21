use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = vtop_proto::VTOP_ORIGIN;

/// Where the client talks to and how patient it is.
#[derive(Debug, Clone)]
pub struct VtopConfig {
    /// VTOP origin, without a trailing slash.
    pub base_url: String,
    /// Upper bound for a single HTTP request to VTOP, redirects included.
    pub request_timeout: Duration,
    pub connect_timeout: Duration,
}

impl Default for VtopConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            request_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
        }
    }
}

impl VtopConfig {
    pub(crate) fn url(&self, path: &str) -> String {
        format!("{}{path}", self.base_url.trim_end_matches('/'))
    }

    /// The config with any trailing slash on `base_url` removed, or why it
    /// cannot be used: a non-HTTP(S) or hostless origin would send the
    /// session cookies somewhere unintended, and a zero timeout is an
    /// immediate failure (reqwest) rather than "no timeout".
    pub(crate) fn validated(mut self) -> Result<Self, String> {
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();
        let (scheme, host, path) = vtop_proto::http::url_parts(&self.base_url)
            .ok_or_else(|| format!("invalid base URL: {}", self.base_url))?;
        // `url_parts` alone accepts authorities no HTTP stack will dial
        // (`host:99999`, `host:abc`, a space or backslash in the host):
        // fail at build time instead of on every request, and never let a
        // backslash be reinterpreted as a path separator downstream.
        let authority = self
            .base_url
            .split_once("://")
            .map(|(_, rest)| rest.split('/').next().unwrap_or_default())
            .unwrap_or_default();
        let port_ok = match authority.strip_prefix('[') {
            Some(v6) => match v6.split_once(']') {
                Some((_, "")) => true,
                Some((_, rest)) => rest.strip_prefix(':').is_some_and(valid_port),
                None => false,
            },
            None => match authority.rsplit_once(':') {
                Some((name, port)) => !name.contains(':') && valid_port(port),
                None => true,
            },
        };
        let host_ok = if authority.starts_with('[') {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'))
        } else {
            // A numeric host must be a canonical dotted quad: a WHATWG
            // transport reads `2130706433`, `0177.0.0.1` (octal) and
            // `0x7f000001` as 127.0.0.1, so the origin string compared
            // against redirect/response URLs would never match the host
            // actually dialled; `999.1.1.1` dials nothing at all.
            let numeric = host
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
                || host.to_ascii_lowercase().starts_with("0x");
            let canonical_quad = {
                let parts: Vec<&str> = host.split('.').collect();
                parts.len() == 4
                    && parts.iter().all(|part| {
                        !part.is_empty()
                            && part.len() <= 3
                            && part.bytes().all(|byte| byte.is_ascii_digit())
                            && (part.len() == 1 || !part.starts_with('0'))
                            && part.parse::<u32>().is_ok_and(|octet| octet <= 255)
                    })
            };
            !host.starts_with(['.', '-'])
                && !host.ends_with(['.', '-'])
                && !host.contains("..")
                && host.len() <= 253
                && host.split('.').all(|label| label.len() <= 63)
                && (!numeric || canonical_quad)
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
        };
        // Plain HTTP only to loopback (a local mock): this origin receives
        // the password, OTP and session cookies, so a non-loopback
        // `http://` base would send all three in cleartext.
        let host_lower = host.to_ascii_lowercase();
        // `127.` alone is not loopback: `127.evil.example` is a DNS name.
        let loopback = matches!(host_lower.as_str(), "localhost" | "::1")
            || (host_lower.starts_with("127.")
                && host_lower.split('.').count() == 4
                && host_lower
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || byte == b'.'));
        if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
            || (scheme.eq_ignore_ascii_case("http") && !loopback)
            || host.is_empty()
            || !host_ok
            || !port_ok
            || path != "/"
            || self.base_url.contains(['?', '#', '@', '\\'])
            || self
                .base_url
                .bytes()
                .any(|byte| byte <= b' ' || byte == 0x7f)
        {
            return Err(format!("invalid base URL: {}", self.base_url));
        }
        if self.request_timeout.is_zero() || self.connect_timeout.is_zero() {
            return Err("request and connect timeouts must not be zero".to_string());
        }
        Ok(self)
    }
}

fn valid_port(port: &str) -> bool {
    !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && port
            .parse::<u32>()
            .is_ok_and(|port| (1..=65_535).contains(&port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn validated(base_url: &str) -> Result<VtopConfig, String> {
        VtopConfig {
            base_url: base_url.to_string(),
            ..VtopConfig::default()
        }
        .validated()
    }

    #[test]
    fn base_url_must_be_a_dialable_origin() {
        for ok in [
            "https://portal.example",
            "https://portal.example/",
            "http://127.0.0.1:8080",
            "https://[::1]:8443",
        ] {
            assert!(validated(ok).is_ok(), "{ok}");
        }
        for bad in [
            "https://portal.example:99999",
            "https://portal.example:abc",
            "https://portal.example:0",
            "https://portal .example",
            "https://portal.example\\@evil.example",
            "https://portal.example.",
            "https://.portal.example",
            "ftp://portal.example",
            "https://portal.example/vtop",
            "http://portal.example",
            "http://999.1.1.1",
            "http://0177.0.0.1",
            "http://2130706433",
            "http://0x7f000001",
        ] {
            assert!(validated(bad).is_err(), "{bad}");
        }
    }
}
