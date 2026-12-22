//! Shared boilerplate for server crates (`vtop-engine`, `vtop-verifier`, `vtop-mcp`). Never
//! depended on by phone/Android crates.

#![forbid(unsafe_code)]

#[cfg(feature = "http")]
pub mod http;

#[cfg(feature = "http")]
pub use http::{bearer_token, healthz};

use std::io::IsTerminal;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::str::FromStr;

use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

/// Initializes structured tracing from `RUST_LOG` (defaulting to `info`), disabling ANSI escape
/// sequences when stdout is not a terminal (e.g. Docker / Railway log collectors).
pub fn init_tracing() {
    // `try_init`, not `init`: a second call (or a host that already set a
    // subscriber) must not panic the server at start-up.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "already-initialized tracing is fine; keep the existing subscriber"
    )]
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with_ansi(std::io::stdout().is_terminal())
        .try_init();
}

/// Configuration validation error returned by [`EnvConfig`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Strict environment reader where every requested setting is required and validated.
pub struct EnvConfig<F> {
    lookup: F,
}

impl EnvConfig<fn(&str) -> Option<String>> {
    /// Reads settings from the process environment, treating empty values as absent.
    pub fn from_env() -> Self {
        Self {
            lookup: |name| std::env::var(name).ok().filter(|value| !value.is_empty()),
        }
    }
}

impl<F: Fn(&str) -> Option<String>> EnvConfig<F> {
    /// Reads settings through `lookup`, so tests need not mutate the process environment.
    pub fn from_lookup(lookup: F) -> Self {
        Self { lookup }
    }

    /// Reads a required non-empty setting, trimmed of surrounding whitespace.
    pub fn required(&self, name: &str) -> Result<String, ConfigError> {
        (self.lookup)(name)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| ConfigError(format!("{name} is required")))
    }

    /// Reads and parses a required setting via [`FromStr`].
    pub fn parse<T: FromStr>(&self, name: &str) -> Result<T, ConfigError> {
        self.required(name)?
            .parse()
            .map_err(|_| ConfigError(format!("{name} has an invalid value")))
    }

    /// Reads a required positive `usize` (`>= 1`).
    pub fn at_least_one(&self, name: &str) -> Result<usize, ConfigError> {
        match self.parse::<usize>(name)? {
            0 => Err(ConfigError(format!("{name} must be at least 1"))),
            value => Ok(value),
        }
    }

    /// Reads a required `http://` or `https://` base URL, stripping
    /// trailing slashes. Callers append paths (`{base}{path}`), so the
    /// value must have a real host and no query/fragment for the path to
    /// land in: `https://?x=1`, `https://host?x=1/path` and
    /// `https://exa mple` all passed the old prefix check and only
    /// failed later, per request, inside the HTTP client.
    pub fn http_url(&self, name: &str) -> Result<String, ConfigError> {
        let url = self.required(name)?.trim_end_matches('/').to_string();
        let invalid = || ConfigError(format!("{name} must be an HTTP(S) URL"));
        if url
            .bytes()
            .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
            || url.contains(['#', '?'])
            // A backslash is a slash to the URL parser for http(s), so
            // `https://example.test\@evil.test/` has host example.test
            // there and evil.test here: refuse the ambiguous spelling.
            || url.contains('\\')
        {
            return Err(invalid());
        }
        let Some((scheme, rest)) = url.split_once("://") else {
            return Err(invalid());
        };
        if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
            return Err(invalid());
        }
        let authority = rest.split('/').next().unwrap_or_default();
        // Empty userinfo (`https://@host`) is a typo, not a credential.
        if authority.starts_with('@') {
            return Err(invalid());
        }
        let host_port = authority.rsplit('@').next().unwrap_or_default();
        let valid_port = |digits: &str| {
            // Leading zeros carry no value (`:00080` is port 80 to the
            // URL parser); parsing them as u16 overflowed on a long
            // run of zeros and refused a usable URL at start-up.
            let significant = digits.trim_start_matches('0');
            !significant.is_empty()
                && significant.len() <= 5
                && digits.bytes().all(|byte| byte.is_ascii_digit())
                && significant.parse::<u16>().is_ok_and(|port| port != 0)
        };
        let host = if let Some(v6) = host_port.strip_prefix('[') {
            match v6.split_once(']') {
                Some((host, "")) => host,
                Some((host, port)) if port.strip_prefix(':').is_some_and(valid_port) => host,
                _ => return Err(invalid()),
            }
        } else {
            match host_port.split_once(':') {
                Some((host, port)) if valid_port(port) => host,
                Some(_) => return Err(invalid()),
                None => host_port,
            }
        };
        if host.is_empty() || host.contains(['[', ']']) {
            return Err(invalid());
        }
        // Dot segments (`.` / `..`, including the `%2e` spellings the
        // URL parser also treats as dots) are normalised away when a
        // caller appends its path, so the request would land outside
        // the base as written: `https://host/api/..` + `/seal`
        // resolves to `/seal`, not `/api/../seal`.
        if let Some((_, path)) = rest.split_once('/') {
            let dot_segment = path.split('/').any(|segment| {
                matches!(
                    segment.to_ascii_lowercase().replace("%2e", ".").as_str(),
                    "." | ".."
                )
            });
            if dot_segment {
                return Err(invalid());
            }
        }
        if host_port.starts_with('[') {
            // Bracketed means an IPv6 literal: `[not-an-ip]` passed the
            // old non-empty check and only failed per request.
            if host.parse::<Ipv6Addr>().is_err() {
                return Err(invalid());
            }
        } else {
            // A reg-name the URL parser reads as written: ASCII only
            // (a Unicode host is IDNA/punycode-converted into a
            // different host than the one written, and lookalike
            // letters pass `is_alphanumeric`), no percent
            // escapes it would decode into a different host, no empty
            // labels, and nothing it would reinterpret as an IPv4
            // address in a spelling Rust rejects (`999.1.1.1`,
            // `0177.0.0.1`, `0x7f000001`, a bare integer).
            let labels: Vec<&str> = host.split('.').collect();
            // A single trailing dot is the root label, as accepted for
            // reg-names below: `127.0.0.1.` is the same IPv4 host, not
            // a malformed one. The octal/hex spellings stay refused
            // (`0177.0.0.1.` still does not parse as IPv4 here).
            let host_no_dot = host.strip_suffix('.').unwrap_or(host);
            let numeric = host_no_dot
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.');
            let hex_label = labels.iter().any(|label| {
                label
                    .strip_prefix("0x")
                    .or_else(|| label.strip_prefix("0X"))
                    .is_some_and(|digits| {
                        !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_hexdigit())
                    })
            });
            if !host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
                || host.starts_with('.')
                || host.contains("..")
                // DNS limits the URL parser does not enforce: a label
                // over 63 bytes or a host over 253 only fails later,
                // per request, in the resolver. A single trailing dot
                // (the root label) is not an empty label.
                || host.strip_suffix('.').unwrap_or(host).len() > 253
                || host
                    .strip_suffix('.')
                    .unwrap_or(host)
                    .split('.')
                    .any(|label| label.is_empty() || label.len() > 63)
                || hex_label
                || (numeric && host_no_dot.parse::<Ipv4Addr>().is_err())
            {
                return Err(invalid());
            }
        }
        Ok(url)
    }

    /// Reads a required shared bearer token of at least 32 characters.
    pub fn token(&self, name: &str) -> Result<String, ConfigError> {
        let value = self.required(name)?;
        // Characters, as documented: byte length let a 16-character
        // multibyte token pass a 32-character floor.
        if value.chars().count() < 32 {
            return Err(ConfigError(format!(
                "{name} must be at least 32 characters"
            )));
        }
        // A token with whitespace, control or non-ASCII inside can
        // never be presented as one `Authorization: Bearer` value
        // (header values are visible ASCII; `bearer_token`'s `to_str`
        // and reqwest's `bearer_auth` both refuse the rest, including
        // zero-width format characters `is_whitespace` misses), so
        // the server would start healthy and refuse every caller.
        // Fail at start-up instead: printable ASCII, no spaces.
        if !value.bytes().all(|byte| byte.is_ascii_graphic()) {
            return Err(ConfigError(format!(
                "{name} must be printable ASCII without whitespace"
            )));
        }
        Ok(value)
    }

    /// Reads a required port number as `[::]:<port>` for [`bind_dual_stack`].
    /// Port 0 is refused: it binds an ephemeral port nothing can route
    /// to, so a platform that failed to assign `PORT` would look healthy
    /// while unreachable.
    pub fn listen_port(&self, name: &str) -> Result<SocketAddr, ConfigError> {
        let port: u16 = self.parse(name)?;
        if port == 0 {
            return Err(ConfigError(format!("{name} must be at least 1")));
        }
        Ok(SocketAddr::from((Ipv6Addr::UNSPECIFIED, port)))
    }
}

/// Binds `listen`, falling back to `0.0.0.0:<port>` only when an
/// unspecified IPv6 bind fails because IPv6 is unavailable on the host
/// (IPv4-only). Every other failure is returned as-is: falling back on
/// `AddrInUse` masks a port conflict by serving on the other stack, and
/// falling back from a specific address (e.g. `[::1]`) to `0.0.0.0`
/// would silently widen a loopback-only bind to every interface.
pub async fn bind_dual_stack(listen: SocketAddr) -> std::io::Result<TcpListener> {
    match TcpListener::bind(listen).await {
        Err(error)
            if listen.is_ipv6()
                && listen.ip().is_unspecified()
                && matches!(
                    error.kind(),
                    std::io::ErrorKind::AddrNotAvailable | std::io::ErrorKind::Unsupported
                ) =>
        {
            let ipv4 = SocketAddr::from((Ipv4Addr::UNSPECIFIED, listen.port()));
            tracing::info!("cannot bind {listen} ({error}); using {ipv4}");
            TcpListener::bind(ipv4).await
        }
        bound => bound,
    }
}

/// Completes on SIGINT (Ctrl-C) or SIGTERM (Unix) for graceful server shutdown.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        // A registration error is not a shutdown request: treating it
        // as one would exit a healthy server at start-up. Wait
        // forever instead, as the SIGTERM branch below does, and let
        // the other signal (or the platform) end the process.
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn env_config_validates_fields() {
        let vars = HashMap::from([
            ("URL", "  https://example.test/// "),
            ("BAD_URL", "example.test"),
            ("TOKEN", "abcdefghijklmnopqrstuvwxyz012345"),
            ("SHORT_TOKEN", "too-short"),
            ("COUNT", "4"),
            ("ZERO", "0"),
            ("PORT", "8080"),
            ("BLANK", "   "),
            ("NO_HOST_URL", "https://?x=1"),
            ("QUERY_URL", "https://example.test?x=1"),
            ("FRAGMENT_URL", "https://example.test#frag"),
            ("SPACE_URL", "https://exa mple.test"),
            ("BAD_PORT_URL", "https://example.test:99999"),
            ("ZERO_PORT_URL", "https://example.test:0"),
            ("UPPER_URL", "HTTPS://example.test/"),
            ("V6_URL", "http://[::1]:8080/"),
            ("IPV4_DOT_URL", "http://127.0.0.1.:8080/"),
            // 16 characters, 32 bytes: under the character floor.
            ("MULTIBYTE_TOKEN", "éééééééééééééééé"),
        ]);
        let env = EnvConfig::from_lookup(|name| vars.get(name).map(|v| (*v).to_string()));

        assert_eq!(env.http_url("URL").unwrap(), "https://example.test");
        assert_eq!(
            env.http_url("BAD_URL").unwrap_err().0,
            "BAD_URL must be an HTTP(S) URL"
        );
        assert_eq!(
            env.token("TOKEN").unwrap(),
            "abcdefghijklmnopqrstuvwxyz012345"
        );
        assert_eq!(
            env.token("SHORT_TOKEN").unwrap_err().0,
            "SHORT_TOKEN must be at least 32 characters"
        );
        assert_eq!(env.at_least_one("COUNT").unwrap(), 4);
        assert_eq!(
            env.at_least_one("ZERO").unwrap_err().0,
            "ZERO must be at least 1"
        );
        for bad in [
            "NO_HOST_URL",
            "QUERY_URL",
            "FRAGMENT_URL",
            "SPACE_URL",
            "BAD_PORT_URL",
            "ZERO_PORT_URL",
        ] {
            assert_eq!(
                env.http_url(bad).unwrap_err().0,
                format!("{bad} must be an HTTP(S) URL"),
                "{bad}"
            );
        }
        assert_eq!(env.http_url("UPPER_URL").unwrap(), "HTTPS://example.test");
        assert_eq!(env.http_url("V6_URL").unwrap(), "http://[::1]:8080");
        // The root-label dot accepted on a reg-name is accepted on an
        // IPv4 host too.
        assert_eq!(
            env.http_url("IPV4_DOT_URL").unwrap(),
            "http://127.0.0.1.:8080"
        );
        assert_eq!(
            env.token("MULTIBYTE_TOKEN").unwrap_err().0,
            "MULTIBYTE_TOKEN must be at least 32 characters"
        );
        assert_eq!(env.listen_port("PORT").unwrap().port(), 8080);
        assert_eq!(
            env.listen_port("ZERO").unwrap_err().0,
            "ZERO must be at least 1"
        );
        assert_eq!(env.required("BLANK").unwrap_err().0, "BLANK is required");
        assert_eq!(
            env.required("MISSING").unwrap_err().0,
            "MISSING is required"
        );
    }

    /// The edges `env_config_validates_fields` does not reach: trimming,
    /// `parse` failures, userinfo/IPv6 authorities, and the exact
    /// 32-character token floor (counted in characters, not bytes).
    #[test]
    fn env_config_trims_and_rejects_malformed_values() {
        let vars = HashMap::from([
            ("PADDED", "  value  "),
            ("PADDED_COUNT", " 7 "),
            ("NOT_A_NUMBER", "seven"),
            ("NEGATIVE", "-1"),
            ("USERINFO_URL", "https://user@example.test/base/"),
            ("V6_BAD_PORT_URL", "http://[::1]:0/"),
            ("V6_UNCLOSED_URL", "http://[::1/"),
            ("EMPTY_HOST_PORT_URL", "https://:8080/"),
            ("PORT_TOO_BIG", "65536"),
            ("V6_GARBAGE_URL", "http://[not-an-ip]/"),
            ("BACKSLASH_URL", "https://example.test\\@evil.test/"),
            ("BAD_IPV4_URL", "https://999.999.999.999/"),
            ("OCTAL_IPV4_URL", "https://0177.0.0.1/"),
            ("HEX_IPV4_URL", "https://0x7f000001/"),
            ("PERCENT_HOST_URL", "https://exa%6dple.test/"),
            ("EMPTY_USERINFO_URL", "https://@example.test/"),
            ("EMPTY_LABEL_URL", "https://example..test/"),
            ("SPACE_TOKEN", "abcd efgh ijkl mnop qrst uvwx yz01 2345"),
            // Cyrillic lookalike and a superscript: alphanumeric, but
            // the URL parser IDNA-converts them to a different host.
            ("UNICODE_HOST_URL", "https://\u{0435}xample.test/"),
            ("SUPERSCRIPT_HOST_URL", "https://example\u{00b2}.test/"),
            ("DOT_SEGMENT_URL", "https://example.test/api/../admin"),
            ("ENCODED_DOT_URL", "https://example.test/%2e%2e/admin"),
            (
                "LEADING_ZERO_PORT_URL",
                "https://example.test:00000000000000000080/",
            ),
        ]);
        let exact_token = "a".repeat(32);
        let non_ascii_token = "é".repeat(32);
        let zero_width_token = format!("{}\u{200b}", "a".repeat(32));
        let long_label_url = format!("https://{}.test/", "a".repeat(64));
        let long_host_url = format!("https://{}/", vec!["a".repeat(63); 4].join("."));
        let env = EnvConfig::from_lookup(|name| match name {
            "LONG_LABEL_URL" => Some(long_label_url.clone()),
            "LONG_HOST_URL" => Some(long_host_url.clone()),
            "EXACT_TOKEN" => Some(exact_token.clone()),
            "NON_ASCII_TOKEN" => Some(non_ascii_token.clone()),
            "ZERO_WIDTH_TOKEN" => Some(zero_width_token.clone()),
            _ => vars.get(name).map(|v| (*v).to_string()),
        });

        assert_eq!(env.required("PADDED").unwrap(), "value");
        assert_eq!(env.parse::<usize>("PADDED_COUNT").unwrap(), 7);
        assert_eq!(
            env.parse::<usize>("NOT_A_NUMBER").unwrap_err().0,
            "NOT_A_NUMBER has an invalid value"
        );
        assert_eq!(
            env.at_least_one("NEGATIVE").unwrap_err().0,
            "NEGATIVE has an invalid value"
        );
        assert_eq!(
            env.http_url("USERINFO_URL").unwrap(),
            "https://user@example.test/base"
        );
        for bad in [
            "V6_BAD_PORT_URL",
            "V6_UNCLOSED_URL",
            "EMPTY_HOST_PORT_URL",
            "V6_GARBAGE_URL",
            "BACKSLASH_URL",
            "BAD_IPV4_URL",
            "OCTAL_IPV4_URL",
            "HEX_IPV4_URL",
            "PERCENT_HOST_URL",
            "EMPTY_USERINFO_URL",
            "EMPTY_LABEL_URL",
            "UNICODE_HOST_URL",
            "SUPERSCRIPT_HOST_URL",
            "DOT_SEGMENT_URL",
            "ENCODED_DOT_URL",
            "LONG_LABEL_URL",
            "LONG_HOST_URL",
        ] {
            assert_eq!(
                env.http_url(bad).unwrap_err().0,
                format!("{bad} must be an HTTP(S) URL"),
                "{bad}"
            );
        }
        // A long run of leading zeros is still port 80.
        assert_eq!(
            env.http_url("LEADING_ZERO_PORT_URL").unwrap(),
            "https://example.test:00000000000000000080"
        );
        // 32 printable ASCII characters meet the floor exactly.
        assert_eq!(env.token("EXACT_TOKEN").unwrap().chars().count(), 32);
        // Long enough, but whitespace, non-ASCII or a zero-width
        // format character inside can never be presented as one
        // bearer token (header values are visible ASCII).
        for bad in ["SPACE_TOKEN", "NON_ASCII_TOKEN", "ZERO_WIDTH_TOKEN"] {
            assert_eq!(
                env.token(bad).unwrap_err().0,
                format!("{bad} must be printable ASCII without whitespace"),
                "{bad}"
            );
        }
        assert_eq!(
            env.listen_port("PORT_TOO_BIG").unwrap_err().0,
            "PORT_TOO_BIG has an invalid value"
        );
        // ConfigError is a real error carrying its message.
        let error = env.required("MISSING").unwrap_err();
        assert_eq!(error.to_string(), "MISSING is required");
        assert!(std::error::Error::source(&error).is_none());
    }

    #[tokio::test]
    async fn bind_dual_stack_binds_ephemeral_port() {
        let listener = bind_dual_stack(SocketAddr::from((Ipv6Addr::UNSPECIFIED, 0)))
            .await
            .unwrap();
        assert_ne!(listener.local_addr().unwrap().port(), 0);
    }

    /// A taken loopback port is an error, never a fallback to `0.0.0.0`
    /// on the same port (which would widen the bind to all interfaces).
    #[tokio::test]
    async fn bind_dual_stack_never_widens_a_specific_bind() {
        let Ok(first) = TcpListener::bind(SocketAddr::from((Ipv6Addr::LOCALHOST, 0))).await else {
            return; // No IPv6 on this host; nothing to widen from.
        };
        let port = first.local_addr().unwrap().port();
        let second = bind_dual_stack(SocketAddr::from((Ipv6Addr::LOCALHOST, port))).await;
        assert!(second.is_err(), "expected AddrInUse, got {second:?}");
    }
}
