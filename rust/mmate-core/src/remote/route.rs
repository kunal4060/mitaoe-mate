//! How the app reaches ERP (Settings → Connection):
//! - Direct: the phone signs in and fetches from ERP itself.
//! - Proxy: the same requests through the proxy Worker (`proxy/`, compressed), whose URL the
//!   server hands out (`proxy:info`); [`Routed`] swaps the origin per hop, so cookies, redirects
//!   and the parsers never see the proxy.
//!
//! When the proxy fails it is skipped for [`mmate_domain::policy::route_plan::SKIP_S`] and the
//! request goes straight to ERP; the student never has to change the setting to get their data.
//!
//! The policy itself is [`RoutePlan`], with no I/O; this module keeps the core's instance (in
//! [`Shared`]) and runs it.

use std::sync::{Arc, MutexGuard, PoisonError};

use page_client::client::{Hop, HopFuture, Transport};
use page_client::config::DEFAULT_BASE_URL;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::remote::backend::Kind;
use crate::remote::consent;
use crate::{Core, Shared, traced_sync};
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::route_plan::{Outcome, Route, RoutePlan, RouteStatus};
use mmate_domain::policy::server_code::ServerCode;

pub(crate) const FILE: &str = "route.json";
/// The proxy's URL as the server last gave it ([`ProxyUrl`]).
const PROXY_FILE: &str = "proxy.json";
/// How long the proxy's URL is used before the server is asked again.
const PROXY_KEEP_SECS: i64 = 6 * 3600;

/// [`FILE`] on disk: `{"route":"proxy"}`.
#[derive(Default, Serialize, Deserialize)]
struct Stored {
    route: Route,
}

/// The proxy Worker's origin from `proxy:info`, for the server that gave it: in memory and, as
/// it is, [`PROXY_FILE`] on disk.
#[derive(Clone, Serialize, Deserialize)]
struct ProxyUrl {
    server: String,
    url: String,
    /// Unix seconds.
    fetched: i64,
}

/// Bounded HTTP validator cache for `Route::Proxy` (`X-Mmate-Optimize: 1` +
/// `If-None-Match` / `304 Not Modified`), persisted to `cache/proxy_http.json` so 304 hits
/// survive Android process restarts. Cleared on sign-out (`forget`).
const PROXY_CACHE_FILE: &str = "proxy_http.json";
const PROXY_CACHE_MAX_ENTRIES: usize = 64;
/// Total cached bodies. A sync's working set (calendar, attendance,
/// timetable, marks, course pages…) is several hundred KiB of
/// trimmed HTML: at 512 KiB the FIFO evicted each page before its
/// next revalidation, so no `304` ever landed. 1 MiB holds the set.
const PROXY_CACHE_MAX_BYTES: usize = 1024 * 1024;
/// One page's cap, whatever the total budget: a single huge body
/// must not crowd out every other page.
const PROXY_CACHE_MAX_BODY: usize = 256 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct StoredProxyEntry {
    key: String,
    etag: String,
    /// Trimmed HTML stored as UTF-8 string (compact on disk).
    body: String,
}

#[derive(Default)]
struct ProxyCache {
    entries: std::collections::HashMap<String, (String, Vec<u8>)>,
    order: std::collections::VecDeque<String>,
    total_bytes: usize,
}

impl ProxyCache {
    fn get(&self, key: &str) -> Option<(&str, &[u8])> {
        self.entries
            .get(key)
            .map(|(etag, body)| (etag.as_str(), body.as_slice()))
    }

    /// Marks `key` most-recently used: a page revalidated every sync
    /// must not be evicted ahead of one fetched once, which plain
    /// insertion order did to the hot pages.
    fn touch(&mut self, key: &str) {
        if self.entries.contains_key(key) {
            self.order.retain(|k| k != key);
            self.order.push_back(key.to_owned());
        }
    }

    fn insert(&mut self, key: String, etag: String, body: Vec<u8>) {
        // The body is capped, so the key and validator must be too: a huge
        // `ETag` header or form field would otherwise be kept (and persisted)
        // unbounded beside a bounded body.
        if body.len() > PROXY_CACHE_MAX_BODY || key.len() > 8 * 1024 || etag.len() > 1024 {
            return;
        }
        if let Some((_, old)) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.len());
            self.order.retain(|k| k != &key);
        }
        while self.entries.len() >= PROXY_CACHE_MAX_ENTRIES
            || self.total_bytes.saturating_add(body.len()) > PROXY_CACHE_MAX_BYTES
        {
            let Some(evict) = self.order.pop_front() else {
                break;
            };
            if let Some((_, removed)) = self.entries.remove(&evict) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.len());
            }
        }
        self.total_bytes = self.total_bytes.saturating_add(body.len());
        self.order.push_back(key.clone());
        self.entries.insert(key, (etag, body));
    }

    fn snapshot_stored(&self) -> Vec<StoredProxyEntry> {
        self.order
            .iter()
            .filter_map(|key| {
                let (etag, body) = self.entries.get(key)?;
                let text = std::str::from_utf8(body).ok()?;
                Some(StoredProxyEntry {
                    key: key.clone(),
                    etag: etag.clone(),
                    body: text.to_owned(),
                })
            })
            .collect()
    }

    fn load_stored(&mut self, stored: Vec<StoredProxyEntry>) {
        self.clear();
        for entry in stored {
            self.insert(entry.key, entry.etag, entry.body.into_bytes());
        }
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.total_bytes = 0;
    }
}

/// Whether `url` is a read-only ERP data endpoint safe for `X-Mmate-Optimize: 1` and
/// stateless `ETag`/`304` revalidation. An allowlist, not a denylist: the old
/// denylist (login/content/logout/download) also optimised the outing
/// save/delete forms and the OTP validate/resend endpoints, so a proxy `304`
/// could answer a mutation from cache without ERP ever running it, and its
/// response body was persisted in the ETag cache. A new read page simply
/// misses the optimisation until it is listed here.
fn is_optimizable_erp_url(url: &str) -> bool {
    const READ_ONLY: &[&str] = &[
        "/erp/academics/common/studentcoursepage",
        "/erp/academics/common/studenttimetable",
        "/erp/examinations/dosearchexamscheduleforstudent",
        "/erp/examinations/dostudentmarkview",
        "/erp/examinations/examgradeview/dostudentgradeview",
        "/erp/examinations/examgradeview/getgradeviewdetails",
        "/erp/examinations/examgradeview/studentgradehistory",
        "/erp/getcourseforcoursepage",
        "/erp/getdateforsemesterpreview",
        "/erp/getslotidforcoursepage",
        "/erp/getstudbiohistory",
        "/erp/hostel/studentgeneralouting",
        "/erp/hostel/studentvacationrequest",
        "/erp/hostel/studentweekendouting",
        "/erp/processviewattendancedetail",
        "/erp/processviewcalendar",
        "/erp/processviewstudentattendance",
        "/erp/processviewstudentcoursedetail",
        "/erp/processviewtimetable",
        "/erp/proctor/viewmessagessendbyproctor",
        "/erp/proctor/viewproctordetails",
        "/erp/studentsrecord/studentprofileallview",
    ];
    let path = url
        .strip_prefix(DEFAULT_BASE_URL)
        .unwrap_or(url)
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_ascii_lowercase();
    READ_ONLY.contains(&path.as_str())
}

/// Whether `url` may carry ERP hops (cookies included) as the proxy origin:
/// `https://authority[/path]`, no credentials, query, fragment, whitespace or
/// controls. The URL comes from the server (`proxy:info`) or a restored
/// `proxy.json`; an `http://` or credentialed one would send the session
/// cookie in clear or to whoever the answer named.
fn valid_proxy_url(url: &str) -> bool {
    if url.len() > 2048 || url.chars().any(|ch| ch.is_whitespace() || ch.is_control()) {
        return false;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    if rest.contains(['?', '#']) {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    !authority.is_empty() && !authority.contains('@')
}

/// Canonical cache key for a ERP POST/GET hop: strips volatile `_csrf`, `nocache`, and `x`
/// timestamps so ETags stay valid across session rotations and re-logins.
fn proxy_cache_key(hop: &Hop) -> String {
    // The query is part of the page's identity: dropping it would let one
    // query's ETag/body answer another query of the same path on a 304.
    // Volatile parameters are stripped below like the body's.
    let url = hop.url.strip_prefix(DEFAULT_BASE_URL).unwrap_or(&hop.url);
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let body_str = String::from_utf8_lossy(&hop.body);
    let mut parts: Vec<String> = Vec::new();
    // Multipart is what the header says, never a substring of the body: a
    // urlencoded value containing "Content-Disposition: form-data;" used to
    // switch parsing and drop every field, so different requests shared a
    // key and a 304 could answer one with another's body.
    let content_type = hop
        .headers
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
        .map(|(_, value)| value.as_str())
        .unwrap_or_default();
    if content_type
        .to_ascii_lowercase()
        .starts_with("multipart/form-data")
    {
        match multipart_parts(content_type, &body_str) {
            Some(fields) => parts.extend(fields),
            // No usable boundary: the whole body is the identity. Exact, and
            // the cache's key cap keeps a large one out.
            None => parts.push(format!("m{body_str}")),
        }
    } else {
        for pair in body_str.split('&') {
            if pair.is_empty() {
                continue;
            }
            let name = pair.split_once('=').map_or(pair, |(k, _)| k);
            if matches!(name, "_csrf" | "nocache" | "x") {
                continue;
            }
            parts.push(format!("b{pair}"));
        }
    }
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let name = pair.split_once('=').map_or(pair, |(k, _)| k);
        if matches!(name, "_csrf" | "nocache" | "x") {
            continue;
        }
        parts.push(format!("q{pair}"));
    }
    // Order is kept, not sorted: with a repeated field name the server may
    // take the first, so `sem=A&sem=B` and `sem=B&sem=A` are different
    // requests and must not share an entry. (A reordered form merely
    // misses the cache.)
    // Length-prefixed, source-tagged parts: a plain `&` join let one
    // request's single field (`a=b&c=d`, or a body field spelled like a
    // query pair) collide with another request's two fields, so a 304
    // could answer it with the other request's body.
    let mut key = format!(
        "{}:{}|{}:{}|",
        hop.method.len(),
        hop.method,
        path.len(),
        path
    );
    for part in &parts {
        key.push_str(&format!("{}:{};", part.len(), part));
    }
    key
}

/// A multipart body's non-volatile `name=value` fields, split on the
/// header's own boundary: splitting on `name="`/`\r\n--` instead truncated
/// a value containing those bytes and invented fields from them, so two
/// different bodies could share a key. `None` without a usable boundary.
fn multipart_parts(content_type: &str, body: &str) -> Option<Vec<String>> {
    let boundary = content_type.split(';').skip(1).find_map(|param| {
        let (name, value) = param.split_once('=')?;
        name.trim()
            .eq_ignore_ascii_case("boundary")
            .then(|| value.trim().trim_matches('"'))
    })?;
    if boundary.is_empty() || boundary.len() > 70 {
        return None;
    }
    let delimiter = format!("--{boundary}");
    let mut parts = Vec::new();
    for chunk in body.split(&delimiter).skip(1) {
        // The closing delimiter's chunk starts with `--`; the preamble was
        // skipped above. Each part is `\r\n` headers `\r\n\r\n` value `\r\n`.
        let Some(chunk) = chunk.strip_prefix("\r\n") else {
            continue;
        };
        let Some((headers, value)) = chunk.split_once("\r\n\r\n") else {
            continue;
        };
        let Some(name) = headers.lines().find_map(|line| {
            let (kind, rest) = line.split_once(':')?;
            if !kind.trim().eq_ignore_ascii_case("content-disposition") {
                return None;
            }
            rest.split(';').find_map(|param| {
                let (key, value) = param.split_once('=')?;
                key.trim()
                    .eq_ignore_ascii_case("name")
                    .then(|| value.trim().trim_matches('"'))
            })
        }) else {
            continue;
        };
        if matches!(name, "_csrf" | "nocache" | "x") {
            continue;
        }
        // No trim beyond the delimiter's own CRLF: values differing only in
        // surrounding whitespace are different requests.
        let value = value.strip_suffix("\r\n").unwrap_or(value);
        parts.push(format!("m{name}={value}"));
    }
    Some(parts)
}

/// The core's route state ([`Shared::routes`]).
#[derive(Default)]
pub(crate) struct State {
    plan: RoutePlan,
    proxy: Option<ProxyUrl>,
    /// The span and route of the last "route used" line: one line per call, not per hop.
    logged: Option<(Option<u64>, Route)>,
    /// Bounded ETag validator cache for Proxy conditional requests.
    cache: ProxyCache,
    /// Bumped by [`forget`]: a proxied hop that started before sign-out must
    /// not put the old student's body back into the cleared cache (or file).
    cache_generation: u64,
    /// On-disk persistence path (`cacheDir/proxy_http.json`).
    cache_path: Option<std::path::PathBuf>,
}

impl Shared {
    fn routes(&self) -> MutexGuard<'_, State> {
        self.route.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// [`RoutePlan::active`] now.
    fn active(&self, route: Route) -> bool {
        self.routes().plan.active(route, self.unix_now())
    }

    fn failed(&self, route: Route, reason: &str) {
        warn!(?route, reason, "route failed; skipped for 5 min");
        let outcome = Outcome::Failed(reason.to_string());
        self.routes()
            .plan
            .on_result(route, outcome, self.unix_now());
    }

    fn used(&self, route: Route) {
        let mut state = self.routes();
        let now = self.unix_now();
        state.plan.on_result(route, Outcome::Used, now);
        let span = tracing::Span::current().id().map(|id| id.into_u64());
        if state.logged != Some((span, route)) {
            state.logged = Some((span, route));
            info!(?route, "route used");
        }
    }
    #[cfg(test)]
    pub(crate) fn set_proxy_for_test(&self, url: &str, now: i64) {
        let mut state = self.routes();
        state.plan.choose(Route::Proxy);
        state.proxy = Some(ProxyUrl {
            server: "https://edge.sim".into(),
            url: url.into(),
            fetched: now,
        });
    }
}

/// Loads the saved choice and Proxy ETag validator cache; called when the core opens.
pub(crate) fn load(core: &Core) {
    let chosen = core.read::<Stored>(FILE).unwrap_or_default().route;
    let server = core.forwarding_server();
    info!(?chosen, "route");
    let proxy = core
        .read::<ProxyUrl>(PROXY_FILE)
        .filter(|proxy| proxy.server == server && valid_proxy_url(&proxy.url));
    let cache_path = core.cache.join(PROXY_CACHE_FILE);
    // Capped like the config/settings reads: this file is at most the cache
    // budget plus keys/validators and JSON escaping, so a far larger one is
    // corrupt or tampered and must not be read whole at startup.
    let stored_cache = core
        .shared
        .fs
        .read_capped_with_stamp(&cache_path, 8 * 1024 * 1024)
        .map(|(bytes, _stamp)| bytes)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Vec<StoredProxyEntry>>(&bytes).ok())
        .unwrap_or_default();
    let mut state = core.shared.routes();
    state.plan.choose(chosen);
    state.proxy = proxy;
    state.cache_path = Some(cache_path);
    state.cache.load_stored(stored_cache);
}

/// Back to Direct with nothing skipped (signed out: the next student picks their own).
pub(crate) fn forget(shared: &Shared) {
    let path = {
        let mut state = shared.routes();
        state.plan.forget();
        state.cache.clear();
        state.cache_generation = state.cache_generation.wrapping_add(1);
        state.cache_path.clone()
    };
    if let Some(path) = path {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cache removal on sign-out; file may not exist"
        )]
        let _ = shared.fs.remove_file(&path);
    }
}

/// Back to Direct for good, persisted: sharing the registration number
/// stopped (or the account was deleted), so ERP hops must not keep going
/// through the server's proxy — [`forget`] alone is in-memory and the next
/// start would re-choose the saved Proxy. The proxy's URL and cached page
/// bodies go too.
pub(crate) fn reset_to_direct(core: &Core) {
    core.write_plain(
        FILE,
        &Stored {
            route: Route::Direct,
        },
    );
    core.remove_file(PROXY_FILE);
    forget(&core.shared);
}

impl Core {
    /// With the Proxy route chosen, the proxy's URL from the server when none is kept or it is
    /// [`PROXY_KEEP_SECS`] old; a server without one leaves the route to fail over to Direct.
    pub(crate) async fn ensure_proxy(&self, flow: &str) {
        if !self.feature_flags().proxy {
            return;
        }
        let now = self.shared.unix_now();
        let server = self.forwarding_server();
        {
            let mut state = self.shared.routes();
            // Another server's proxy is not this server's to trust: drop it
            // before asking, so a failed fetch cannot leave `Routed` sending
            // ERP cookies to the old server's proxy. (A stale URL from
            // this same server stays in use until it can be asked again.)
            if state
                .proxy
                .as_ref()
                .is_some_and(|proxy| proxy.server != server)
            {
                state.proxy = None;
            }
            if state.plan.chosen() != Route::Proxy
                || state.proxy.as_ref().is_some_and(|proxy| {
                    proxy.server == server
                        && proxy.fetched <= now
                        && now.saturating_sub(proxy.fetched) < PROXY_KEEP_SECS
                })
            {
                return;
            }
        }
        match self
            .public_call(flow, Kind::Query, "proxy:info", json!({}))
            .await
        {
            Ok(info) => {
                let Some(url) = info
                    .get("url")
                    .and_then(Value::as_str)
                    .map(|url| url.trim_end_matches('/'))
                    .filter(|url| valid_proxy_url(url))
                else {
                    warn!("proxy:info: unexpected answer");
                    return;
                };
                let proxy = ProxyUrl {
                    server,
                    url: url.trim_end_matches('/').to_string(),
                    fetched: now,
                };
                info!(host = consent::host(&proxy.url), "proxy url");
                self.write_plain(PROXY_FILE, &proxy);
                self.shared.routes().proxy = Some(proxy);
            }
            Err(error) if error.is(&ServerCode::ProxyUnavailable) => {
                self.shared
                    .failed(Route::Proxy, "Data saver isn't available right now");
            }
            // A URL kept from before stays in use until the server can be asked.
            Err(error) => info!(code = error.code(), "proxy url not fetched"),
        }
    }

    pub fn route_status(&self, flow: String) -> RouteStatus {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("route_status", &flow, || Ok(()));
        self.shared.routes().plan.status(self.shared.unix_now())
    }

    /// Saves the choice; earlier failures are forgotten so it is tried straight away.
    pub fn set_route(&self, flow: String, route: Route) -> Result<(), CoreError> {
        traced_sync("set_route", &flow, || {
            if route == Route::Proxy && !self.feature_flags().proxy {
                return Err(CoreError::Other {
                    reason: "Data saver isn't available right now.".into(),
                });
            }
            self.try_write(FILE, &Stored { route })?;
            self.shared.routes().plan.choose(route);
            info!(?route, "route chosen");
            Ok(())
        })
    }
}

/// Sends ERP's hops through the proxy while that route is on, else (or when the proxy fails)
/// straight to ERP; downloads always go straight to ERP. Holds its core's [`Shared`], for the
/// plan and the proxy's URL.
pub(crate) struct Routed(pub(crate) Arc<dyn Transport>, pub(crate) Arc<Shared>);

impl std::fmt::Debug for Routed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_tuple("Routed").field(&self.0).finish()
    }
}

/// `hop` again; [`Hop`] isn't `Clone`.
fn copy(hop: &Hop) -> Hop {
    Hop {
        method: hop.method.clone(),
        url: hop.url.clone(),
        headers: hop.headers.clone(),
        body: hop.body.clone(),
        timeout: hop.timeout,
        connect_timeout: hop.connect_timeout,
        download_to: hop.download_to.clone(),
    }
}

/// `value` with origin `from` swapped for `to`.
fn reorigin(value: &str, from: &str, to: &str) -> String {
    // Boundary-checked: a bare prefix match rewrote a redirect to
    // `https://proxy.test.evil.example/…` as
    // `https://erp.mitaoe.ac.in.evil.example/…` — a different host the
    // next hop would then visit directly. Only the origin itself, or a
    // path/query/fragment under it, swaps.
    match value.strip_prefix(from) {
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '?', '#']) => {
            format!("{to}{rest}")
        }
        _ => value.to_string(),
    }
}

/// A gateway/origin outage status: the proxy Worker's own
/// `502`–`504`, or its platform's `520`–`527` origin-error page
/// (Cloudflare-style, HTML). Either way ERP's answer never arrived,
/// so the hop falls back to Direct instead of handing the error
/// page to the ERP parser.
fn is_gateway_outage(status: u16) -> bool {
    matches!(status, 502..=504 | 520..=527)
}

/// Outcome of attempting one hop through the proxy Worker.
enum ProxyTry {
    /// Proxy answered for ERP (including ERP's own HTML 5xx).
    Answered(page_client::client::HopResponse),
    /// Proxy returned a gateway outage status (`erp_unreachable` / `erp_timeout`, or the proxy
    /// platform's own HTML error page), proving the phone has internet. Try Direct in case
    /// only the proxy is blocked; if Direct fails to connect too, keep this outage response
    /// so ERP isn't misreported as "No internet".
    ProxyOutage(page_client::client::HopResponse),
    /// Proxy could not be reached or had a cache miss on `304`; fall back to Direct normally.
    Fallback,
}

impl Routed {
    /// `hop` through the proxy at `proxy`.
    async fn proxied(&self, hop: &Hop, proxy: &str) -> ProxyTry {
        let cache_generation = self.1.routes().cache_generation;
        let optimizable = is_optimizable_erp_url(&hop.url);
        let cache_key = optimizable.then(|| proxy_cache_key(hop));
        let cached_etag = cache_key.as_deref().and_then(|key| {
            let mut state = self.1.routes();
            state.cache.touch(key);
            state.cache.get(key).map(|(etag, _)| etag.to_owned())
        });

        let mut proxied = copy(hop);
        proxied.url = reorigin(&hop.url, DEFAULT_BASE_URL, proxy);
        for (name, value) in &mut proxied.headers {
            if name.eq_ignore_ascii_case("origin") || name.eq_ignore_ascii_case("referer") {
                *value = reorigin(value, DEFAULT_BASE_URL, proxy);
            }
        }
        if optimizable {
            proxied
                .headers
                .push(("x-mmate-optimize".to_owned(), "1".to_owned()));
            if let Some(ref etag) = cached_etag {
                proxied
                    .headers
                    .push(("if-none-match".to_owned(), etag.clone()));
            }
        }
        match self.0.send(proxied).await {
            // A gateway status is an outage whoever minted it: the proxy's
            // JSON, its platform's HTML error page, or ERP's own 502
            // relayed. Direct settles which — and only a Direct success
            // skips the proxy, so a ERP outage benches nothing.
            Ok(mut response) if is_gateway_outage(response.status) => {
                response.url = reorigin(&response.url, proxy, DEFAULT_BASE_URL);
                warn!(status = response.status, "proxy returned error");
                ProxyTry::ProxyOutage(response)
            }
            Ok(mut response) if response.status == 304 => {
                response.url = reorigin(&response.url, proxy, DEFAULT_BASE_URL);
                let cached_body = cache_key.as_deref().and_then(|key| {
                    let mut state = self.1.routes();
                    state.cache.touch(key);
                    state.cache.get(key).map(|(_, body)| body.to_vec())
                });
                if let Some(body) = cached_body {
                    self.1.used(Route::Proxy);
                    return ProxyTry::Answered(page_client::client::HopResponse::whole(
                        200,
                        response.headers,
                        response.url,
                        body,
                    ));
                }
                // Evicted between send and 304: fall through to a fresh Direct/unconditional fetch.
                ProxyTry::Fallback
            }
            Ok(mut response) => {
                response.url = reorigin(&response.url, proxy, DEFAULT_BASE_URL);
                for (name, value) in &mut response.headers {
                    if name.eq_ignore_ascii_case("location") {
                        *value = reorigin(value, proxy, DEFAULT_BASE_URL);
                    }
                }
                if optimizable
                    && response.status == 200
                    && let Some(key) = cache_key
                    && let Some(etag) = response.header("etag").map(str::to_owned)
                {
                    let status = response.status;
                    let headers = response.headers.clone();
                    let url = response.url.clone();
                    if let Ok(body) = response.bytes().await {
                        // Insert and persist under the routes lock, only in
                        // the generation this hop started in: a sign-out in
                        // between cleared the cache and its file, and this
                        // body must not resurrect either. The snapshot is
                        // small (<=512 KiB); holding the lock for its write
                        // also stops an older snapshot overwriting a newer.
                        let mut state = self.1.routes();
                        if state.cache_generation == cache_generation {
                            state.cache.insert(key, etag, body.clone());
                            if let Some(path) = state.cache_path.clone()
                                && let Ok(bytes) =
                                    serde_json::to_vec(&state.cache.snapshot_stored())
                            {
                                #[expect(
                                    clippy::let_underscore_must_use,
                                    reason = "best-effort cache persistence; in-memory cache still holds the entry"
                                )]
                                let _ = self.1.fs.write_atomic(&path, &bytes);
                            }
                        }
                        drop(state);
                        self.1.used(Route::Proxy);
                        return ProxyTry::Answered(page_client::client::HopResponse::whole(
                            status, headers, url, body,
                        ));
                    }
                    return ProxyTry::Fallback;
                }
                self.1.used(Route::Proxy);
                ProxyTry::Answered(response)
            }
            Err(error) => {
                warn!(%error, "proxy transport failed");
                self.1.failed(
                    Route::Proxy,
                    "Couldn't reach Data saver — switched to Direct",
                );
                ProxyTry::Fallback
            }
        }
    }
}

impl Transport for Routed {
    fn send(&self, hop: Hop) -> HopFuture<'_> {
        Box::pin(async move {
            if !hop.url.starts_with(&format!("{DEFAULT_BASE_URL}/")) {
                return self.0.send(hop).await;
            }
            // Downloads go straight to ERP, as Android's DownloadManager does.
            let download = hop.method == "HEAD" || hop.download_to.is_some();
            let mut proxy_outage = None;
            if !download && self.1.features.load().proxy && self.1.active(Route::Proxy) {
                let proxy = self
                    .1
                    .routes()
                    .proxy
                    .as_ref()
                    .map(|proxy| proxy.url.clone());
                if let Some(proxy) = proxy {
                    match self.proxied(&hop, &proxy).await {
                        ProxyTry::Answered(response) => return Ok(response),
                        ProxyTry::ProxyOutage(response) => proxy_outage = Some(response),
                        ProxyTry::Fallback => {}
                    }
                }
            }
            match self.0.send(hop).await {
                Ok(response) => {
                    if proxy_outage.is_some() && !is_gateway_outage(response.status) {
                        self.1.failed(
                            Route::Proxy,
                            "Data saver returned an error — switched to Direct",
                        );
                    }
                    self.1.used(Route::Direct);
                    Ok(response)
                }
                Err(error) if !error.is_timeout() => match proxy_outage {
                    Some(outage) => Ok(outage),
                    None => Err(error),
                },
                Err(error) => Err(error),
            }
        })
    }

    fn pause(
        &self,
        duration: std::time::Duration,
    ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        self.0.pause(duration)
    }
}

#[cfg(test)]
mod tests;
