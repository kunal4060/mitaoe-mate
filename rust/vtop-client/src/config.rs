use std::time::Duration;

pub const DEFAULT_BASE_URL: &str = vtop_proto::VTOP_ORIGIN;

/// Where the client talks to and how patient it is.
#[derive(Clone)]
pub struct VtopConfig {
    /// VTOP origin, without a trailing slash.
    pub base_url: String,
    /// Upper bound for a single HTTP request to VTOP, redirects included.
    pub request_timeout: Duration,
    pub connect_timeout: Duration,
}

impl std::fmt::Debug for VtopConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Scheme and host only: a not-yet-validated `base_url` may carry
        // userinfo or a query token, and configs get logged.
        let origin = vtop_proto::http::url_parts(&self.base_url)
            .map(|(scheme, host, _)| format!("{scheme}://{host}"))
            .unwrap_or_else(|| "<invalid>".to_string());
        formatter
            .debug_struct("VtopConfig")
            .field("base_url", &origin)
            .field("request_timeout", &self.request_timeout)
            .field("connect_timeout", &self.connect_timeout)
            .finish()
    }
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
        // The error never echoes the URL: a rejected one may carry
        // userinfo (`https://user:pass@host`) or a query token, and
        // callers log configuration errors.
        let (scheme, host, path) = vtop_proto::http::url_parts(&self.base_url)
            .ok_or_else(|| "invalid base URL".to_string())?;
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
            // Bracketed means an IPv6 literal: `[12345::]` or nine groups
            // pass a hex/colon/dot character check and only fail when the
            // transport parses the URL, on every request.
            host.parse::<std::net::Ipv6Addr>().is_ok()
        } else {
            // A numeric host must be a canonical dotted quad: a WHATWG
            // transport reads `2130706433`, `0177.0.0.1` (octal) and
            // `0x7f000001` as 127.0.0.1, so the origin string compared
            // against redirect/response URLs would never match the host
            // actually dialled; `999.1.1.1` dials nothing at all.
            // A host *ending* in a number (`portal.123`, `a.0x7f`) is an
            // IPv4 attempt to a WHATWG transport too, and one that fails
            // to parse there however dialable it looks here.
            let last_label = host.rsplit('.').next().unwrap_or_default();
            let ends_in_number = (!last_label.is_empty()
                && last_label.bytes().all(|byte| byte.is_ascii_digit()))
                || last_label
                    .strip_prefix("0x")
                    .or_else(|| last_label.strip_prefix("0X"))
                    .is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()));
            let numeric = host
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
                || host.to_ascii_lowercase().starts_with("0x")
                || ends_in_number;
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
                && host.split('.').all(|label| {
                    !label.is_empty()
                        && label.len() <= 63
                        && !label.starts_with('-')
                        && !label.ends_with('-')
                })
                && (!numeric || canonical_quad)
                && host
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_'))
        };
        // Plain HTTP only to loopback (a local mock): this origin receives
        // the password, OTP and session cookies, so a non-loopback
        // `http://` base would send all three in cleartext.
        let host_lower = host.to_ascii_lowercase();
        // `127.` alone is not loopback: `127.evil.example` is a DNS name,
        // so only a parsed address counts (`host_ok` has already refused
        // non-canonical numeric spellings). Parsing also admits the
        // expanded IPv6 loopback (`0:0:0:0:0:0:0:1`), not just `::1`.
        let loopback = host_lower == "localhost"
            || host_lower
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback());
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
            return Err("invalid base URL".to_string());
        }
        if self.request_timeout.is_zero() || self.connect_timeout.is_zero() {
            return Err("request and connect timeouts must not be zero".to_string());
        }
        Ok(self)
    }
}

fn valid_port(port: &str) -> bool {
    // Leading zeros carry no value (`:000443` is port 443 to the URL
    // parser); parsing them as `u32` overflowed on a long run of zeros
    // and refused a usable origin at build time.
    let significant = port.trim_start_matches('0');
    !significant.is_empty()
        && significant.len() <= 5
        && port.bytes().all(|byte| byte.is_ascii_digit())
        && significant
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
            "http://[0:0:0:0:0:0:0:1]:8080",
            "https://[::1]:8443",
            "https://portal.example:000000000000443",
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
            "https://portal.123",
            "https://a.0x7f",
            "https://[12345::]",
            "https://[1:2:3:4:5:6:7:8:9]",
            "https://a.-b.example",
            "https://a.b-.example",
        ] {
            assert!(validated(bad).is_err(), "{bad}");
        }
        // A rejected URL is not echoed: it may carry a password.
        let error = validated("https://user:secret@portal.example").unwrap_err();
        assert!(!error.contains("secret"), "{error}");
        let shown = format!(
            "{:?}",
            VtopConfig {
                base_url: "https://user:secret@portal.example/?token=secret".to_string(),
                ..VtopConfig::default()
            }
        );
        assert!(!shown.contains("secret"), "{shown}");
    }
}
