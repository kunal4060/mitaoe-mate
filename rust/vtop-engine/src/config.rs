//! Engine settings, read from the environment.

use std::net::SocketAddr;
use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD};
pub use vmate_server::ConfigError;
use vmate_server::EnvConfig;

/// No `Debug`: it holds the vault key and the shared secret.
#[derive(Clone)]
pub struct Config {
    pub vault_key: [u8; 32],
    /// Where the engine reports and checks keys: Convex's HTTP actions (`CONVEX_URL`).
    pub edge_url: String,
    /// The bearer token shared with Convex, both ways (`INTERNAL_TOKEN`).
    pub internal_token: String,
    /// How long a sign-in waits for the forwarded OTP mail.
    pub otp_wait: Duration,
    pub listen: SocketAddr,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_config(&EnvConfig::from_env())
    }

    /// Reads settings through `lookup`, so tests need not touch the process
    /// environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        Self::from_env_config(&EnvConfig::from_lookup(lookup))
    }

    fn from_env_config<F: Fn(&str) -> Option<String>>(
        env: &EnvConfig<F>,
    ) -> Result<Self, ConfigError> {
        let vault_key = STANDARD
            .decode(env.required("VAULT_KEY")?)
            .ok()
            .and_then(|bytes| <[u8; 32]>::try_from(bytes).ok())
            .ok_or_else(|| ConfigError("VAULT_KEY must be 32 bytes, base64".into()))?;
        // A patterned key is a test/example value, not a generated one:
        // deploying it would let anyone who has seen the fixtures open
        // every sealed vault. That covers the all-zero key and the
        // sequential `0..32` key the test fixtures used, a short pattern
        // repeated (`abcdabcd…`), and any constant-step run. A generated
        // key matching one of these by chance is negligible (~2^-128 for
        // the widest pattern admitted here).
        if weak_vault_key(&vault_key) {
            return Err(ConfigError(
                "VAULT_KEY must be a generated random key, not a patterned one".into(),
            ));
        }

        // Bounded: 0 would never wait for the Gmail OTP, and an unbounded
        // value stretches the outer request timeout (and the in-flight
        // permit it holds) just as far.
        let otp_wait_secs: u64 = env.parse("OTP_WAIT_SECS")?;
        if !(1..=300).contains(&otp_wait_secs) {
            return Err(ConfigError(
                "OTP_WAIT_SECS must be between 1 and 300".into(),
            ));
        }

        // The bridge client (`vtop-mcp`) refuses a non-loopback `http://`
        // edge and any userinfo at call time — the requests carry the
        // internal token and live sessions — so accepting one here only
        // starts a healthy-looking engine whose MCP calls all fail.
        // Refuse at start-up instead, with the same rule.
        let edge_url = env.http_url("CONVEX_URL")?;
        if !edge_url_ok(&edge_url) {
            return Err(ConfigError(
                "CONVEX_URL must be https, or http to loopback, without userinfo".into(),
            ));
        }

        Ok(Self {
            vault_key,
            edge_url,
            internal_token: env.token("INTERNAL_TOKEN")?,
            otp_wait: Duration::from_secs(otp_wait_secs),
            listen: env.listen_port("PORT")?,
        })
    }
}

/// Whether the bridge may be spoken to at `url` (already through
/// `EnvConfig::http_url`): HTTPS, or plain HTTP only to loopback, and
/// no userinfo in the authority. Mirrors `vtop-mcp`'s bridge rule so a
/// misconfiguration fails at start-up, not per MCP call.
fn edge_url_ok(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    if scheme.eq_ignore_ascii_case("https") {
        return true;
    }
    if !scheme.eq_ignore_ascii_case("http") {
        return false;
    }
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Whether `key` is a patterned test/example value rather than a
/// generated one: a pattern of at most 16 bytes repeated to fill the
/// key, or a constant-step run (`0, 1, 2, …`, `255, 254, …`, step
/// taken modulo 256; step 0 is the all-equal key).
fn weak_vault_key(key: &[u8; 32]) -> bool {
    let periodic =
        (1..=16).any(|period| key.iter().enumerate().all(|(i, b)| *b == key[i % period]));
    let step = key[1].wrapping_sub(key[0]);
    let arithmetic = key
        .windows(2)
        .all(|pair| pair[1].wrapping_sub(pair[0]) == step);
    periodic || arithmetic
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const KEY: &str = "OpEHxF4i+G0Qq3Q54VgM1ocvtUlj+h6QNcwIe6JU3mk=";
    const SECRET: &str = "internal-token-internal-token-internal";
    const ALL: [(&str, &str); 5] = [
        ("VAULT_KEY", KEY),
        ("CONVEX_URL", "https://convex.example/"),
        ("INTERNAL_TOKEN", SECRET),
        ("OTP_WAIT_SECS", "45"),
        ("PORT", "8080"),
    ];

    fn config(extra: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let mut vars: HashMap<&str, &str> = HashMap::from(ALL);
        vars.extend(extra.iter().copied());
        Config::from_lookup(|name| vars.get(name).map(|value| value.to_string()))
    }

    #[test]
    fn reads_every_setting() {
        let c = config(&[]).unwrap();
        assert_eq!(c.edge_url, "https://convex.example");
        assert_eq!(c.otp_wait, Duration::from_secs(45));
        assert_eq!(c.listen.port(), 8080);
    }

    #[test]
    fn rejects_bad_values() {
        assert!(config(&[("VAULT_KEY", "short")]).is_err());
        // Patterned fixture keys must never be deployable: all-zero, the
        // sequential `0..32` key, a repeated short pattern, a descending
        // run and a constant-step run.
        for patterned in [
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
            "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=",
            "YWJjZGFiY2RhYmNkYWJjZGFiY2RhYmNkYWJjZGFiY2Q=",
            "//79/Pv6+fj39vX08/Lx8O/u7ezr6uno5+bl5OPi4eA=",
            "AAcOFRwjKjE4P0ZNVFtiaXB3foWMk5qhqK+2vcTL0tk=",
        ] {
            assert!(config(&[("VAULT_KEY", patterned)]).is_err(), "{patterned}");
        }
        assert!(config(&[("CONVEX_URL", "convex.example")]).is_err());
        // The bridge refuses these per MCP call; start-up must refuse
        // them first. Loopback http (local Convex) stays allowed.
        for bad_edge in [
            "http://convex.example",
            "http://192.168.1.10:3211",
            "https://user@convex.example",
            "https://user:pass@convex.example",
        ] {
            assert!(config(&[("CONVEX_URL", bad_edge)]).is_err(), "{bad_edge}");
        }
        for good_edge in [
            "http://localhost:3211",
            "http://127.0.0.1:3211",
            "http://[::1]:3211",
            "https://convex.example",
        ] {
            assert!(config(&[("CONVEX_URL", good_edge)]).is_ok(), "{good_edge}");
        }
        assert!(config(&[("INTERNAL_TOKEN", "short")]).is_err());
        assert!(config(&[("OTP_WAIT_SECS", "x")]).is_err());
        assert!(config(&[("OTP_WAIT_SECS", "0")]).is_err());
        assert!(config(&[("OTP_WAIT_SECS", "301")]).is_err());
        assert!(config(&[("OTP_WAIT_SECS", "300")]).is_ok());
    }

    #[test]
    fn requires_every_setting() {
        for (missing, _) in ALL {
            let vars: HashMap<&str, &str> = ALL
                .into_iter()
                .filter(|(name, _)| *name != missing)
                .collect();
            let error = Config::from_lookup(|name| vars.get(name).map(|v| v.to_string()))
                .err()
                .unwrap();
            assert_eq!(error.0, format!("{missing} is required"));
        }
    }
}
