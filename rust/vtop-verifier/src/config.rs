//! Verifier settings, read from the environment.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

pub use vmate_server::ConfigError;
use vmate_server::EnvConfig;

/// Default concurrent proofs (`MAX_PROOFS` when unset): Burn-After-Proving holds only a small
/// TLS transcript (~264 KiB max) and verifies in <1 ms with no MPC memory bottleneck.
pub const DEFAULT_MAX_CONCURRENT: usize = 64;
/// Upper bounds on the numeric settings. Without them a typo such as
/// `MAX_PROOFS=99999999999999999999` reaches `Semaphore::new` and panics at
/// startup instead of failing as a config error, and merely-large values
/// silently defeat the queue's memory bound (each proof holds ~264 KiB of
/// transcript plus its sockets).
pub const MAX_PROOFS_CAP: usize = 1024;
pub const MAX_QUEUE_CAP: usize = 8192;
pub const QUEUE_WAIT_SECS_CAP: u64 = 600;
pub const PROXY_HOPS_CAP: usize = 16;

fn capped_usize(name: &str, value: usize, cap: usize) -> Result<usize, ConfigError> {
    if value > cap {
        return Err(ConfigError(format!("{name} must be at most {cap}")));
    }
    Ok(value)
}

/// `CONVEX_URL` carries the bearer token, tickets and proved regnos, so plain
/// HTTP is only acceptable to a loopback Convex (local development); a remote
/// `http://` URL would send all three in cleartext. Userinfo is refused too:
/// credentials do not belong in a URL that may be logged or redirected.
fn convex_url(env: &EnvConfig<impl Fn(&str) -> Option<String>>) -> Result<String, ConfigError> {
    let url = env.http_url("CONVEX_URL")?;
    let invalid = || {
        ConfigError(
            "CONVEX_URL must be https:// (http:// only for a loopback host) without userinfo"
                .into(),
        )
    };
    let Some((scheme, rest)) = url.split_once("://") else {
        return Err(invalid());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return Err(invalid());
    }
    if scheme.eq_ignore_ascii_case("https") {
        return Ok(url);
    }
    let host = authority
        .strip_prefix('[')
        .and_then(|s| s.split_once(']'))
        .map(|(host, _)| host)
        .unwrap_or_else(|| {
            authority
                .rsplit_once(':')
                .map_or(authority, |(host, _)| host)
        });
    let loopback = host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    if scheme.eq_ignore_ascii_case("http") && loopback {
        Ok(url)
    } else {
        Err(invalid())
    }
}

/// No `Debug`: it holds the token.
#[derive(Clone)]
pub struct Config {
    /// Convex, which holds the tickets and takes the verdicts (`CONVEX_URL`).
    pub convex_url: String,
    /// The bearer token Convex takes on its two proof routes only (`VERIFIER_TOKEN`).
    pub token: String,
    /// Proofs running at once (`MAX_PROOFS`, defaults to [`DEFAULT_MAX_CONCURRENT`]): each holds
    /// a short-lived TLS 1.2 TCP relay to VTOP and verifies the revealed scalar in <1 ms.
    pub max_proofs: usize,
    /// Sockets that may wait for a slot (`MAX_QUEUE`); past it, `503 proof_busy`.
    pub max_queue: usize,
    /// How long a socket waits for a slot (`QUEUE_WAIT_SECS`) before `proof_busy`.
    pub queue_wait: Duration,
    /// Proxies in front that each append the address they saw to `X-Forwarded-For`
    /// (`PROXY_HOPS`): 1 for hawk's Caddy alone, 0 when phones connect directly (the
    /// header is then ignored, so it cannot be spoofed to dodge the per-address gate).
    /// The phone's address is that many entries from the end; earlier ones it may
    /// have made up.
    pub proxy_hops: usize,
    pub listen: SocketAddr,
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
    }

    /// Reads settings through `lookup`, so tests need not touch the process environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let max_proofs = match lookup("MAX_PROOFS")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            Some(raw) => match raw.parse::<usize>() {
                Ok(0) => return Err(ConfigError("MAX_PROOFS must be at least 1".into())),
                Ok(value) => capped_usize("MAX_PROOFS", value, MAX_PROOFS_CAP)?,
                Err(_) => return Err(ConfigError("MAX_PROOFS has an invalid value".into())),
            },
            None => DEFAULT_MAX_CONCURRENT,
        };
        let env = EnvConfig::from_lookup(lookup);
        let max_queue = capped_usize("MAX_QUEUE", env.parse("MAX_QUEUE")?, MAX_QUEUE_CAP)?;
        let queue_wait_secs: u64 = env.parse("QUEUE_WAIT_SECS")?;
        if queue_wait_secs > QUEUE_WAIT_SECS_CAP {
            return Err(ConfigError(format!(
                "QUEUE_WAIT_SECS must be at most {QUEUE_WAIT_SECS_CAP}"
            )));
        }
        // 0 is a real setting (direct connections, ignore X-Forwarded-For),
        // not a typo: `client_address` implements it and its tests cover it.
        let proxy_hops = capped_usize("PROXY_HOPS", env.parse("PROXY_HOPS")?, PROXY_HOPS_CAP)?;
        Ok(Self {
            convex_url: convex_url(&env)?,
            token: env.token("VERIFIER_TOKEN")?,
            max_proofs,
            max_queue,
            queue_wait: Duration::from_secs(queue_wait_secs),
            proxy_hops,
            listen: env.listen_port("PORT")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const TOKEN: &str = "verifier-token-verifier-token-verifier";

    const REQUIRED: [(&str, &str); 6] = [
        ("CONVEX_URL", "https://convex.example/"),
        ("VERIFIER_TOKEN", TOKEN),
        ("MAX_QUEUE", "64"),
        ("QUEUE_WAIT_SECS", "60"),
        ("PROXY_HOPS", "1"),
        ("PORT", "8080"),
    ];

    fn config(extra: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let mut vars = HashMap::from(REQUIRED);
        vars.extend(extra.iter().copied());
        Config::from_lookup(|name| vars.get(name).map(|v| (*v).to_string()))
    }

    #[test]
    fn reads_every_setting_and_defaults_max_proofs() {
        let c = config(&[]).unwrap();
        assert_eq!(c.convex_url, "https://convex.example");
        assert_eq!(c.token, TOKEN);
        assert_eq!(
            (c.max_proofs, c.max_queue, c.proxy_hops),
            (DEFAULT_MAX_CONCURRENT, 64, 1)
        );
        assert_eq!(c.queue_wait, Duration::from_secs(60));
        assert_eq!(c.listen.port(), 8080);

        let c = config(&[
            ("MAX_PROOFS", "16"),
            ("MAX_QUEUE", "0"),
            ("QUEUE_WAIT_SECS", "5"),
            ("PROXY_HOPS", "0"),
            ("CONVEX_URL", "http://127.0.0.1:3210/"),
        ])
        .unwrap();
        assert_eq!((c.max_proofs, c.max_queue), (16, 0));
        assert_eq!(c.queue_wait, Duration::from_secs(5));
        // Direct deployment: no proxy to trust, and a loopback Convex may be http.
        assert_eq!(c.proxy_hops, 0);
        assert_eq!(c.convex_url, "http://127.0.0.1:3210");
    }

    #[test]
    fn refuses_bad_values() {
        for (name, value) in [
            ("CONVEX_URL", "convex.example"),
            // The bearer token must not travel in cleartext to a remote host,
            // and credentials must not ride in the URL at all.
            ("CONVEX_URL", "http://convex.example/"),
            ("CONVEX_URL", "http://0.0.0.0:3210/"),
            ("CONVEX_URL", "https://user:pass@convex.example/"),
            ("VERIFIER_TOKEN", "short"),
            ("MAX_PROOFS", "0"),
            ("MAX_PROOFS", "many"),
            ("QUEUE_WAIT_SECS", "soon"),
            ("MAX_PROOFS", "1025"),
            ("MAX_QUEUE", "8193"),
            ("QUEUE_WAIT_SECS", "601"),
            ("PROXY_HOPS", "17"),
        ] {
            assert!(config(&[(name, value)]).is_err(), "{name}={value}");
        }
        for (missing, _) in REQUIRED {
            let vars: HashMap<&str, &str> = REQUIRED
                .into_iter()
                .filter(|(name, _)| *name != missing)
                .collect();
            let error = Config::from_lookup(|name| vars.get(name).map(|v| (*v).to_string()))
                .err()
                .unwrap();
            assert_eq!(error.0, format!("{missing} is required"));
        }
    }
}
