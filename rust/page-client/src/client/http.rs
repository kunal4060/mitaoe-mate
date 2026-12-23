//! What every ERP request carries, and (feature `reqwest`) the server's
//! shared HTTP clients.

#[cfg(feature = "reqwest")]
use std::{
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

#[cfg(feature = "reqwest")]
use reqwest::{Client, ClientBuilder};
#[cfg(feature = "reqwest")]
use rustls::pki_types::{CertificateDer, pem::PemObject};

#[cfg(feature = "reqwest")]
use crate::config::ErpConfig;
#[cfg(feature = "reqwest")]
use crate::error::{ErpError, ErpResult};

/// Intermediate CA ERP sometimes fails to send in its chain.
pub use page_proto::INTERMEDIATE_CA_PEM;

/// Headers every ERP request carries, names in lower case. Desktop
/// Firefox on Linux, so ERP serves the layout the parser expects; bump
/// with Firefox.
pub(super) const DEFAULT_HEADERS: &[(&str, &str)] = &[
    (
        "user-agent",
        "Mozilla/5.0 (X11; Linux x86_64; rv:157.0) Gecko/20100101 Firefox/157.0",
    ),
    (
        "accept",
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
    ),
    ("accept-language", "en-US,en;q=0.5"),
    ("content-type", "application/x-www-form-urlencoded"),
    ("upgrade-insecure-requests", "1"),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-site", "same-origin"),
    ("sec-fetch-user", "?1"),
    ("priority", "u=0, i"),
];

/// Clients that share a connection pool, one per timeout setting. Cookies
/// are never stored here: each [`super::PageClient`] adds its own to every
/// request (see [`super::PageClient::send_request`]), so many sessions can
/// reuse the same warm TLS connections to ERP without seeing each other's
/// cookies.
#[cfg(feature = "reqwest")]
static SHARED: OnceLock<Mutex<Vec<(TimeoutKey, Client)>>> = OnceLock::new();

#[cfg(feature = "reqwest")]
type TimeoutKey = (Duration, Duration);

/// The shared client for `config`'s timeouts, built on first use.
#[cfg(feature = "reqwest")]
pub(super) fn shared_client(config: &ErpConfig) -> ErpResult<Client> {
    let key = (config.request_timeout, config.connect_timeout);
    let clients = SHARED.get_or_init(|| Mutex::new(Vec::new()));
    let lock = || {
        clients
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    };
    {
        let mut clients = lock();
        if let Some(at) = clients.iter().position(|(existing, _)| *existing == key) {
            // Least-recently-used eviction below: a hit makes this the newest,
            // so the cap cannot evict the pool every caller is actually using.
            let entry = clients.remove(at);
            let client = entry.1.clone();
            clients.push(entry);
            return Ok(client);
        }
    }
    // Building parses the root store; doing it under the lock would stall
    // every other session's client lookup behind it. A racing builder for
    // the same key loses and its client is dropped.
    let client = build_client(config)?;
    let mut clients = lock();
    if let Some(at) = clients.iter().position(|(existing, _)| *existing == key) {
        let entry = clients.remove(at);
        let existing = entry.1.clone();
        clients.push(entry);
        return Ok(existing);
    }
    // One entry per timeout pair a caller invents must not grow forever;
    // evicted clients stay alive in whoever cloned them.
    if clients.len() >= 8 {
        clients.remove(0);
    }
    clients.push((key, client.clone()));
    Ok(client)
}

/// A client builder on rustls with ring, trusting at runtime the bundled
/// webpki roots and `extra_roots` (PEM), as reqwest 0.12's
/// `rustls-tls-webpki-roots` did, via a preconfigured TLS config. The
/// server images carry no system certificates, so reqwest 0.13's own
/// platform verifier must not be the runtime verifier — but it is still
/// in the dependency graph: `rustls-no-provider` pulls
/// `rustls-platform-verifier` (with its native-certs/Android/Apple
/// helpers) in regardless, and preconfiguring is what keeps it unused.
/// `reqwest`-feature code only (server/desktop/tests): the shipped
/// Android build enables no `reqwest` feature, so neither reqwest nor
/// the verifier crates are in the phone library. Every server client
/// starts here.
///
/// # Panics
/// If ring cannot offer the safe default TLS versions. That fails
/// loudly rather than falling back to a plain `Client::builder()`:
/// with no crypto provider installed (nothing here installs one) that
/// builder panics inside reqwest at `.build()` anyway, and were a
/// provider installed it would silently verify against the platform
/// store, dropping the bundled and extra roots. `erp-client`'s
/// transport returns an error for the same failure; this
/// builder-returning API has no error channel, so a panic at the point
/// of failure is the loud equivalent.
#[cfg(feature = "reqwest")]
pub fn https_client(extra_roots: &[&str]) -> ClientBuilder {
    let mut roots = rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    };
    for pem in extra_roots {
        // Every certificate in the PEM, not only the first: a bundle
        // silently truncated to one root surfaces later as an
        // unexplained TLS failure. Dropping the bundled intermediate
        // CA likewise, whether the PEM or a certificate inside it is
        // the unparsable part, so each failure is logged.
        let mut added = false;
        for cert in CertificateDer::pem_slice_iter(pem.as_bytes()) {
            match cert
                .map_err(|_| ())
                .and_then(|cert| roots.add(cert).map_err(|_| ()))
            {
                Ok(()) => added = true,
                Err(()) => {
                    log::warn!(target: "rust.network", "ignoring unparsable extra root certificate");
                }
            }
        }
        if !added {
            log::warn!(target: "rust.network", "extra root PEM held no usable certificate");
        }
    }
    let tls = match rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    {
        Ok(tls) => tls,
        // ring supports TLS 1.2 and 1.3, so this does not happen; were
        // it to, there is no safe fallback (see the Panics note above),
        // so fail here with the cause named.
        #[expect(
            clippy::panic,
            reason = "TLS setup failure must fail loudly, never fall back to a plain builder"
        )]
        Err(error) => panic!(
            "ring TLS setup failed ({error}); refusing to fall back to \
             reqwest default TLS without the bundled/extra roots"
        ),
    };
    let mut tls = tls.with_root_certificates(roots).with_no_client_auth();
    // What reqwest offers by itself with `http2` on.
    tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Client::builder().tls_backend_preconfigured(tls)
}

#[cfg(feature = "reqwest")]
fn build_client(config: &ErpConfig) -> ErpResult<Client> {
    https_client(&[INTERMEDIATE_CA_PEM])
        // Redirects are followed by PageClient so it can collect the
        // Set-Cookie headers of every hop into its own jar.
        .redirect(reqwest::redirect::Policy::none())
        .pool_max_idle_per_host(32)
        .pool_idle_timeout(Duration::from_secs(90))
        .tcp_keepalive(Duration::from_secs(60))
        .tcp_nodelay(true)
        .connect_timeout(config.connect_timeout)
        .timeout(config.request_timeout)
        .build()
        .map_err(|error| ErpError::ConfigurationError(format!("HTTP client setup failed: {error}")))
}
