//! Host-pinned session cookie jar.
//!
//! MasterSoft is multi-tenant: every college lives on
//! `*.mastersofterp.in`, so a cookie accepted with
//! `Domain=mastersofterp.in` would ride to every other tenant. The
//! jar therefore pins to exactly one host (the ERP host in
//! production, `mitaoe.mastersofterp.in` — the same serving pin the
//! Android custody layer enforces, PHASE-F §2.3; that jar still
//! rejects a parent `Domain` outright where this one accepts and
//! pins it, see below):
//!
//! - Only cookies set by the pinned host are stored. A `Domain`
//!   attribute is accepted only when it names the pinned host
//!   itself or its immediate parent domain
//!   (`mastersofterp.in` for `mitaoe.mastersofterp.in`, with or
//!   without the legacy leading dot): ASP.NET apps commonly scope
//!   a post-login cookie to the parent domain, and dropping it
//!   silently would lose the session. Either way the cookie is
//!   stored host-only and served back only to the pinned host —
//!   never to the parent or a sibling tenant — so accepting the
//!   parent domain cannot leak it across tenants. Sibling-tenant,
//!   child, grandparent/public-suffix and foreign domains are
//!   rejected.
//! - Cookies are served back only to the pinned host, only on a
//!   matching path, and `Secure` cookies only over https.
//! - Session cookies (no server expiry) are bounded to
//!   [`SESSION_COOKIE_TTL_SECS`] from when they were set, so nothing
//!   persists indefinitely. This is a custody cap, not a freshness
//!   promise — measured session lifetime is still [O]
//!   (docs/ERP-MECHANICS.md §1.7).
//! - Values never appear in `Debug`. Persistence is the host's job
//!   (sealed at rest, e.g. Android Keystore AES-GCM): the jar
//!   exports/imports a plain [`PersistedJar`] for the host to seal,
//!   and import re-validates the pin, dropping anything foreign.

use std::fmt;

use erp_proto::http::{MAX_HEADER_VALUE_BYTES, MAX_SET_COOKIE_BYTES};
use serde::{Deserialize, Serialize};

/// Custody cap for cookies the server gave no expiry: 7 days from
/// set, matching the Android jar (`ErpCookies.kt` SESSION_TTL_MS).
pub const SESSION_COOKIE_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Most cookies kept. A login dance sets a handful; a flood is a
/// broken or hostile server, and the jar must not grow unbounded.
pub const MAX_COOKIES: usize = 64;

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Cookie {
    name: String,
    value: String,
    /// Path prefix the cookie is served on (RFC 6265 path-match).
    path: String,
    secure: bool,
    /// Unix seconds after which the cookie is dead. Always set:
    /// server expiry when given, else set-time + session TTL cap.
    expires_unix: u64,
}

/// The jar as the host persists it (sealed). Contains cookie values
/// — treat like a credential: seal at rest, never log, never back
/// up. `Debug` shows names only.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedJar {
    /// Host the jar was pinned to; import refuses a mismatch.
    pub host: String,
    cookies: Vec<Cookie>,
}

impl fmt::Debug for PersistedJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PersistedJar")
            .field("host", &self.host)
            .field(
                "cookie_names",
                &self
                    .cookies
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

/// Session cookies for one pinned host. See module docs.
#[derive(Clone, PartialEq, Eq)]
pub struct CookieJar {
    host: String,
    cookies: Vec<Cookie>,
}

impl fmt::Debug for CookieJar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CookieJar")
            .field("host", &self.host)
            .field(
                "cookie_names",
                &self
                    .cookies
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl CookieJar {
    /// An empty jar pinned to `host` (lowercased; no scheme/port).
    pub fn new(host: &str) -> Self {
        Self {
            host: host.trim().to_ascii_lowercase(),
            cookies: Vec::new(),
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    pub fn len(&self) -> usize {
        self.cookies.len()
    }

    /// Drop every cookie (sign-out). The pin itself stays.
    pub fn clear(&mut self) {
        self.cookies.clear();
    }

    /// Store the `Set-Cookie` values from a response that came from
    /// `response_host` at `request_path`, observed at `now_unix`.
    /// Anything not from the pinned host, or claiming another
    /// domain, is rejected silently — a rejected cookie is the
    /// normal multi-tenant case, not an error.
    pub fn store_from_response(
        &mut self,
        response_host: &str,
        request_path: &str,
        set_cookies: &[String],
        now_unix: u64,
    ) {
        if !response_host.eq_ignore_ascii_case(&self.host) {
            return;
        }
        for raw in set_cookies {
            self.store_one(raw, request_path, now_unix);
        }
    }

    fn store_one(&mut self, raw: &str, request_path: &str, now_unix: u64) {
        // A session cookie may run past the generic header cap;
        // its own bound is the one `Response` sanitizing keeps.
        if raw.len() > MAX_SET_COOKIE_BYTES {
            return;
        }
        let mut parts = raw.split(';');
        let Some(pair) = parts.next() else { return };
        let Some((name, value)) = pair.split_once('=') else {
            return;
        };
        let name = name.trim();
        let value = value.trim();
        // Cookie names are tokens; a name with separators/control
        // bytes could smuggle a second cookie into the header we
        // later build. Values likewise must not carry ';' or
        // control bytes (the split above already cut at ';').
        if !valid_cookie_name(name) || !valid_cookie_value(value) {
            return;
        }

        let mut path: Option<String> = None;
        let mut secure = false;
        let mut domain_named = false;
        let mut max_age: Option<i64> = None;
        let mut expires: Option<u64> = None;
        for attr in parts {
            let attr = attr.trim();
            let (key, val) = match attr.split_once('=') {
                Some((k, v)) => (k.trim(), Some(v.trim())),
                None => (attr, None),
            };
            if key.eq_ignore_ascii_case("domain") {
                // The pin: only the pinned host itself or its
                // immediate parent may be named (module docs).
                // The cookie is stored host-only either way, so a
                // parent-scoped cookie is never served to the
                // parent or a sibling tenant. Sibling, child,
                // grandparent or any other domain rejects the
                // whole cookie.
                domain_named = true;
                let domain = val.unwrap_or_default();
                let domain = domain.strip_prefix('.').unwrap_or(domain);
                if !domain_accepted(&self.host, domain) {
                    return;
                }
            } else if key.eq_ignore_ascii_case("path") {
                if let Some(p) =
                    val.filter(|p| p.starts_with('/') && !p.bytes().any(|b| b.is_ascii_control()))
                {
                    path = Some(p.to_string());
                }
            } else if key.eq_ignore_ascii_case("secure") {
                secure = true;
            } else if key.eq_ignore_ascii_case("max-age") {
                max_age = val.and_then(|v| v.parse::<i64>().ok());
            } else if key.eq_ignore_ascii_case("expires") {
                expires = val.and_then(parse_expires);
            }
            // HttpOnly / SameSite / unknown attributes: noted by
            // nobody — this jar is not a browser; HttpOnly cookies
            // are exactly the session cookies we must carry.
        }

        let path = path.unwrap_or_else(|| default_cookie_path(request_path));
        // Cookie prefixes are a server promise this jar enforces:
        // `__Secure-` needs Secure, `__Host-` needs Secure, Path=/
        // and no Domain. Accepting a weaker cookie under a prefix
        // name would let a later reader trust a guarantee the
        // cookie never had.
        if name.starts_with("__Secure-") && !secure {
            return;
        }
        if name.starts_with("__Host-") && (!secure || domain_named || path != "/") {
            return;
        }
        // Max-Age wins over Expires (RFC 6265 §5.3).
        let expires_unix = match max_age {
            Some(secs) if secs <= 0 => {
                self.remove(name, &path);
                return;
            }
            Some(secs) => now_unix.saturating_add(secs as u64),
            None => expires.unwrap_or_else(|| now_unix.saturating_add(SESSION_COOKIE_TTL_SECS)),
        };
        // The custody cap binds server-set expiries too: a
        // Max-Age of years must not keep a session cookie alive
        // in the sealed jar indefinitely (module docs: nothing
        // persists indefinitely).
        let expires_unix = expires_unix.min(now_unix.saturating_add(SESSION_COOKIE_TTL_SECS));
        if expires_unix <= now_unix {
            self.remove(name, &path);
            return;
        }

        self.remove(name, &path);
        if self.cookies.len() >= MAX_COOKIES {
            // Evict the soonest-to-expire rather than refusing the
            // fresh session cookie the login dance just set.
            if let Some((idx, _)) = self
                .cookies
                .iter()
                .enumerate()
                .min_by_key(|(_, c)| c.expires_unix)
            {
                self.cookies.remove(idx);
            }
        }
        self.cookies.push(Cookie {
            name: name.to_string(),
            value: value.to_string(),
            path,
            secure,
            expires_unix,
        });
    }

    fn remove(&mut self, name: &str, path: &str) {
        self.cookies.retain(|c| !(c.name == name && c.path == path));
    }

    /// The `Cookie` header value for a request to `host`/`path`
    /// over `scheme` at `now_unix`, or `None` when nothing may be
    /// sent. Expired cookies are pruned as a side effect.
    pub fn cookie_header(
        &mut self,
        scheme: &str,
        host: &str,
        path: &str,
        now_unix: u64,
    ) -> Option<String> {
        if !host.eq_ignore_ascii_case(&self.host) {
            return None;
        }
        self.cookies.retain(|c| c.expires_unix > now_unix);
        let https = scheme.eq_ignore_ascii_case("https");
        // RFC 6265bis order: longer paths first, so when one name
        // exists at `/` and at `/app`, the `/app` value is the one
        // a server reading the first occurrence sees. The sort is
        // stable, keeping set order among equal-length paths.
        let mut sendable: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|c| (!c.secure || https) && path_matches(&c.path, path))
            .collect();
        sendable.sort_by_key(|c| std::cmp::Reverse(c.path.len()));
        let pairs: Vec<String> = sendable
            .iter()
            .map(|c| format!("{}={}", c.name, c.value))
            .collect();
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// Export for the host to seal at rest. Expired cookies are
    /// pruned first so a restored jar never revives a dead session.
    pub fn export(&mut self, now_unix: u64) -> PersistedJar {
        self.cookies.retain(|c| c.expires_unix > now_unix);
        PersistedJar {
            host: self.host.clone(),
            cookies: self.cookies.clone(),
        }
    }

    /// Restore a jar the host unsealed. Refuses a host mismatch
    /// (returns an empty jar pinned to `host`): a jar sealed for
    /// another tenant must never be served to this one. Individual
    /// malformed/expired entries are dropped.
    pub fn import(host: &str, persisted: PersistedJar, now_unix: u64) -> Self {
        let mut jar = Self::new(host);
        if !persisted.host.eq_ignore_ascii_case(&jar.host) {
            return jar;
        }
        // Import re-validates exactly what `store_one` enforces:
        // a persisted entry is untrusted input (a corrupted or
        // hand-edited sealed blob must not smuggle a second cookie
        // into the header via `;` in a name/value, or a path with
        // controls). Duplicated name+path pairs collapse to the
        // last one, as a re-set would.
        for mut cookie in persisted.cookies {
            // Same custody cap as on store: a persisted expiry
            // years out is clamped, not honoured.
            cookie.expires_unix = cookie
                .expires_unix
                .min(now_unix.saturating_add(SESSION_COOKIE_TTL_SECS));
            if cookie.expires_unix <= now_unix
                || !valid_cookie_name(&cookie.name)
                || !valid_cookie_value(&cookie.value)
                || !cookie.path.starts_with('/')
                || cookie.path.len() > MAX_HEADER_VALUE_BYTES
                || cookie.path.bytes().any(|b| b.is_ascii_control())
            {
                continue;
            }
            jar.remove(&cookie.name, &cookie.path);
            if jar.cookies.len() >= MAX_COOKIES {
                break;
            }
            jar.cookies.push(cookie);
        }
        jar
    }
}

/// Cookie names are RFC 7230 tokens: separators (`;`, `=`, spaces,
/// quotes, brackets…) could smuggle a second cookie into the
/// header this jar later builds.
fn valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 256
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

/// Whether a `Domain` attribute (leading dot already stripped)
/// may name a cookie for the pinned `host`: the host itself, or
/// its immediate parent domain. The parent must itself contain a
/// dot, so a pinned `example.com` never accepts `Domain=com`
/// (a public suffix) and `mitaoe.mastersofterp.in` never accepts
/// `Domain=in`. Grandparents are rejected too — only the one
/// parent ASP.NET-style scoping actually uses is let through,
/// and the cookie is stored host-only regardless.
fn domain_accepted(host: &str, domain: &str) -> bool {
    if domain.eq_ignore_ascii_case(host) {
        return true;
    }
    match host.split_once('.') {
        Some((_, parent)) => parent.contains('.') && domain.eq_ignore_ascii_case(parent),
        None => false,
    }
}

/// Values must not carry `;` (a second cookie), controls,
/// backslash, or be implausibly long. Commas and internal spaces
/// are accepted and echoed as-is: the `Cookie` header separates
/// pairs with `;`, so neither can smuggle or swallow another
/// cookie, and ASP.NET values in the wild carry both. A value
/// wrapped in a balanced pair of double quotes (the RFC 6265bis
/// quoted form, e.g. `"hello world, again"`) is likewise stored
/// and echoed verbatim. An unbalanced or inner double quote is
/// rejected: echoed into the header it could make a
/// quoted-string parser swallow the `;` separator and every
/// cookie after it, so it is not safely round-trippable.
/// Leading/trailing spaces on an unquoted value are rejected for
/// the same reason (`store_one` trims them before this check, so
/// only a hand-edited persisted blob can present one).
fn valid_cookie_value(value: &str) -> bool {
    if value.len() > MAX_SET_COOKIE_BYTES {
        return false;
    }
    let inner = match value
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(inner) => inner,
        None if value.contains('"') || value.starts_with(' ') || value.ends_with(' ') => {
            return false;
        }
        None => value,
    };
    !inner
        .bytes()
        .any(|b| b.is_ascii_control() || matches!(b, b';' | b'"' | b'\\' | 0x7f))
}

/// RFC 6265 default-path: the request path's directory.
fn default_cookie_path(request_path: &str) -> String {
    if !request_path.starts_with('/') {
        return "/".to_string();
    }
    match request_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(idx) => request_path.get(..idx).unwrap_or("/").to_string(),
    }
}

/// RFC 6265 §5.1.4 path-match.
fn path_matches(cookie_path: &str, request_path: &str) -> bool {
    if request_path == cookie_path {
        return true;
    }
    if !request_path.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/')
        || request_path
            .as_bytes()
            .get(cookie_path.len())
            .is_some_and(|b| *b == b'/')
}

fn parse_expires(value: &str) -> Option<u64> {
    let time = httpdate::parse_http_date(value).ok()?;
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "mitaoe.mastersofterp.in";
    const NOW: u64 = 1_800_000_000;

    fn jar_with(raw: &str) -> CookieJar {
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(HOST, "/", &[raw.to_string()], NOW);
        jar
    }

    #[test]
    fn oversized_session_cookie_is_stored_up_to_its_own_bound() {
        // Past the generic 8 KiB header cap but inside the
        // Set-Cookie bound: stored, served, and survives
        // export/import — dropping it would lose the session the
        // login body just proved.
        let value = "y".repeat(MAX_HEADER_VALUE_BYTES + 1024);
        let mut jar = jar_with(&format!("sid={value}; Path=/; Secure; HttpOnly"));
        let header = jar
            .cookie_header("https", HOST, "/", NOW)
            .expect("oversized session cookie stored");
        assert_eq!(header, format!("sid={value}"));
        let persisted = jar.export(NOW);
        let mut restored = CookieJar::import(HOST, persisted, NOW);
        assert_eq!(
            restored.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some(header.as_str())
        );

        // Past the Set-Cookie bound itself: still rejected.
        let jar = jar_with(&format!(
            "sid={}; Path=/",
            "y".repeat(MAX_SET_COOKIE_BYTES + 1)
        ));
        assert!(jar.is_empty(), "cookie past its bound is rejected");
    }

    #[test]
    fn parent_domain_cookies_are_stored_host_only() {
        // The pinned host, its immediate parent (ASP.NET-style
        // post-login scoping), each with or without the legacy
        // leading dot and in any case, and no Domain at all are
        // all stored — host-only.
        for raw in [
            "sid=abc; Domain=mastersofterp.in; Path=/",
            "sid=abc; Domain=.mastersofterp.in; Path=/",
            "sid=abc; Domain=.MASTERSOFTERP.IN; Path=/",
            "sid=abc; Domain=mitaoe.mastersofterp.in; Path=/",
            "sid=abc; Domain=.mitaoe.mastersofterp.in; Path=/",
            "sid=abc; Path=/",
        ] {
            let mut jar = jar_with(raw);
            assert_eq!(
                jar.cookie_header("https", HOST, "/", NOW).as_deref(),
                Some("sid=abc"),
                "{raw}"
            );
            // Never served to a sibling tenant or the parent,
            // even when the server scoped it to the parent.
            assert_eq!(
                jar.cookie_header("https", "other.mastersofterp.in", "/", NOW),
                None,
                "{raw}"
            );
            assert_eq!(
                jar.cookie_header("https", "mastersofterp.in", "/", NOW),
                None,
                "{raw}"
            );
        }

        // A parent-scoped deletion still deletes the host-only
        // cookie (logout must work), and a parent-scoped cookie
        // survives export/import without widening its audience.
        let mut jar = jar_with("sid=abc; Domain=.mastersofterp.in; Path=/");
        let persisted = jar.export(NOW);
        let mut restored = CookieJar::import(HOST, persisted, NOW);
        assert_eq!(
            restored.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("sid=abc")
        );
        assert_eq!(
            restored.cookie_header("https", "other.mastersofterp.in", "/", NOW),
            None
        );
        jar.store_from_response(
            HOST,
            "/",
            &["sid=; Domain=mastersofterp.in; Path=/; Max-Age=0".to_string()],
            NOW,
        );
        assert!(jar.is_empty(), "parent-scoped Max-Age=0 deletes");

        // `__Host-` still forbids any Domain, parent included.
        let jar = jar_with("__Host-sid=abc; Domain=mastersofterp.in; Path=/; Secure");
        assert!(jar.is_empty(), "__Host- with a parent Domain is rejected");
        let mut jar = jar_with("__Host-sid=abc; Path=/; Secure");
        assert_eq!(
            jar.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("__Host-sid=abc")
        );
    }

    #[test]
    fn sibling_and_unrelated_domains_are_rejected() {
        for raw in [
            "sid=abc; Domain=other.mastersofterp.in; Path=/",
            "sid=abc; Domain=.other.mastersofterp.in; Path=/",
            "sid=abc; Domain=sub.mitaoe.mastersofterp.in; Path=/",
            "sid=abc; Domain=in; Path=/",
            "sid=abc; Domain=evil.example; Path=/",
            "sid=abc; Domain=mastersofterp.in.evil.example; Path=/",
            "sid=abc; Domain=notmastersofterp.in; Path=/",
            "sid=abc; Domain=..mastersofterp.in; Path=/",
            "sid=abc; Domain=; Path=/",
        ] {
            let mut jar = jar_with(raw);
            assert!(jar.is_empty(), "{raw}");
            assert_eq!(jar.cookie_header("https", HOST, "/", NOW), None);
        }
    }

    #[test]
    fn comma_space_and_quoted_values_round_trip() {
        // Commas and internal spaces echo verbatim and cannot
        // swallow the following cookie: `;` is the separator.
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(
            HOST,
            "/",
            &[
                "pref=hello world, again; Path=/".to_string(),
                "sid=abc; Path=/".to_string(),
            ],
            NOW,
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("pref=hello world, again; sid=abc")
        );

        // Balanced quoted form, spaces/commas inside included.
        let mut jar = jar_with("pref=\"hello world, again\"; Path=/");
        assert_eq!(
            jar.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("pref=\"hello world, again\"")
        );

        // Such values also survive export/import re-validation.
        let persisted = jar.export(NOW);
        let mut restored = CookieJar::import(HOST, persisted, NOW);
        assert_eq!(
            restored.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("pref=\"hello world, again\"")
        );

        // Unbalanced/inner quotes and backslashes are not safely
        // round-trippable and are dropped.
        for raw in [
            "pref=\"hello; Path=/",
            "pref=hello\"; Path=/",
            "pref=he\"llo; Path=/",
            "pref=\"he\"llo\"; Path=/",
            "pref=he\\llo; Path=/",
        ] {
            let jar = jar_with(raw);
            assert!(jar.is_empty(), "{raw}");
        }
    }

    #[test]
    fn cookies_from_another_host_are_never_stored() {
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(
            "other.mastersofterp.in",
            "/",
            &["sid=abc; Path=/".to_string()],
            NOW,
        );
        assert!(jar.is_empty());
    }

    #[test]
    fn secure_cookies_need_https_and_paths_must_match() {
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(
            HOST,
            "/app/login",
            &[
                "sid=abc; Path=/app; Secure; HttpOnly".to_string(),
                "pref=x; Path=/".to_string(),
            ],
            NOW,
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/app/home", NOW)
                .as_deref(),
            Some("sid=abc; pref=x")
        );
        assert_eq!(
            jar.cookie_header("http", HOST, "/app/home", NOW).as_deref(),
            Some("pref=x"),
            "Secure cookie withheld over http"
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/other", NOW).as_deref(),
            Some("pref=x")
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/apple", NOW).as_deref(),
            Some("pref=x"),
            "/app must not prefix-match /apple"
        );
    }

    #[test]
    fn expiry_deletion_and_session_cap() {
        let mut jar = jar_with("sid=abc; Path=/; Max-Age=60");
        assert!(jar.cookie_header("https", HOST, "/", NOW + 59).is_some());
        assert_eq!(jar.cookie_header("https", HOST, "/", NOW + 60), None);
        assert!(jar.is_empty(), "expired cookie pruned");

        let mut jar = jar_with("sid=abc; Path=/");
        jar.store_from_response(HOST, "/", &["sid=; Path=/; Max-Age=0".to_string()], NOW);
        assert!(jar.is_empty(), "Max-Age=0 deletes");

        // No server expiry: the 7-day custody cap applies.
        let mut jar = jar_with("sid=abc; Path=/");
        assert!(
            jar.cookie_header("https", HOST, "/", NOW + SESSION_COOKIE_TTL_SECS - 1)
                .is_some()
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/", NOW + SESSION_COOKIE_TTL_SECS),
            None
        );

        // Expires in the past deletes; Max-Age beats Expires.
        let jar = jar_with("sid=abc; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT");
        assert!(jar.is_empty());
        let mut jar =
            jar_with("sid=abc; Path=/; Max-Age=3600; Expires=Thu, 01 Jan 1970 00:00:00 GMT");
        assert!(jar.cookie_header("https", HOST, "/", NOW + 60).is_some());
    }

    #[test]
    fn export_import_round_trip_and_host_mismatch() {
        let mut jar = jar_with("sid=secret-value; Path=/; Secure");
        let persisted = jar.export(NOW);
        let shown = format!("{persisted:?} {jar:?}");
        assert!(!shown.contains("secret-value"), "{shown}");

        let mut restored = CookieJar::import(HOST, persisted.clone(), NOW);
        assert_eq!(
            restored.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("sid=secret-value")
        );
        let foreign = CookieJar::import("other.mastersofterp.in", persisted, NOW);
        assert!(foreign.is_empty(), "another tenant's jar is refused whole");
    }

    #[test]
    fn longer_paths_come_first_and_import_revalidates() {
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(
            HOST,
            "/",
            &[
                "sid=root; Path=/".to_string(),
                "sid=app; Path=/app".to_string(),
            ],
            NOW,
        );
        assert_eq!(
            jar.cookie_header("https", HOST, "/app/home", NOW)
                .as_deref(),
            Some("sid=app; sid=root"),
            "the /app value must be the first a server reads"
        );

        // A persisted blob is untrusted: `;` in a name/value (a
        // smuggled second cookie) and duplicate pairs are refused /
        // collapsed on import, exactly as on store.
        let persisted = PersistedJar {
            host: HOST.to_string(),
            cookies: vec![
                Cookie {
                    name: "sid; evil=1".to_string(),
                    value: "x".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    expires_unix: NOW + 60,
                },
                Cookie {
                    name: "sid".to_string(),
                    value: "x; evil=1".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    expires_unix: NOW + 60,
                },
                Cookie {
                    name: "sid".to_string(),
                    value: "first".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    expires_unix: NOW + 60,
                },
                Cookie {
                    name: "sid".to_string(),
                    value: "last".to_string(),
                    path: "/".to_string(),
                    secure: false,
                    expires_unix: NOW + 60,
                },
            ],
        };
        let mut restored = CookieJar::import(HOST, persisted, NOW);
        assert_eq!(
            restored.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("sid=last")
        );
    }

    #[test]
    fn malformed_cookies_are_dropped() {
        let mut jar = CookieJar::new(HOST);
        jar.store_from_response(
            HOST,
            "/",
            &[
                "no-equals-sign".to_string(),
                "=value; Path=/".to_string(),
                "bad name=value; Path=/".to_string(),
                "ok=fine; Path=/".to_string(),
            ],
            NOW,
        );
        assert_eq!(jar.len(), 1);
        assert_eq!(
            jar.cookie_header("https", HOST, "/", NOW).as_deref(),
            Some("ok=fine")
        );
    }
}
