//! Cookie jar and CSRF/auth state for one VTOP session.

use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::clock::{SystemClock, VtopClock};
use crate::inputs::RegistrationNumber;
use crate::types::CookieNames;
pub(crate) use vtop_proto::http::cookie_pairs as parse_cookie_pairs;
use vtop_proto::http::url_parts;

/// Longest cookie lifetime kept: 400 days, the RFC 6265bis / browser cap.
/// Without it a huge Max-Age saturates the expiry to `u64::MAX` (never
/// expires, and `set_cookie_lines` re-emits it as an overflowing Max-Age),
/// and one past `i64` range fails to parse and is ignored altogether,
/// leaving a session cookie.
const MAX_COOKIE_AGE_SECS: u64 = 400 * 86_400;

/// Most cookies kept, and the largest name+value kept (the browser caps).
/// Without them a server can grow the jar (and every `Cookie` header) without
/// bound by setting endless distinct cookies.
const MAX_COOKIES: usize = 128;
const MAX_COOKIE_BYTES: usize = 4096;

/// A Max-Age value in seconds, clamped to `0..=MAX_COOKIE_AGE_SECS`.
/// `None` when it is not a number, so the attribute is ignored as before.
fn parse_max_age(value: &str) -> Option<u64> {
    let (negative, digits) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value.strip_prefix('+').unwrap_or(value)),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let digits = digits.trim_start_matches('0');
    // MAX_COOKIE_AGE_SECS has 8 digits; anything longer is past the cap
    // however many leading zeros the sender padded it with. An all-zeros
    // value trims to "" and parses as the 0 it is.
    let seconds = if digits.len() > 8 {
        u64::MAX
    } else {
        digits.parse().unwrap_or(0)
    };
    Some(if negative {
        0
    } else {
        seconds.min(MAX_COOKIE_AGE_SECS)
    })
}

/// Whether `host` (lower case, from `url_parts`) is loopback: a secure
/// context even over plain HTTP, as in browsers.
fn is_loopback_host(host: &str) -> bool {
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// One stored cookie. `Debug` hides the value, so the jar's `Debug` is safe too.
#[derive(Clone)]
struct Cookie {
    name: String,
    value: String,
    /// Lower case, without a leading dot.
    domain: String,
    /// No `Domain` attribute: only `domain` itself gets it.
    host_only: bool,
    path: String,
    secure: bool,
    /// Unix seconds; `None` for a session cookie.
    expires: Option<u64>,
}

impl std::fmt::Debug for Cookie {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Cookie")
            .field("name", &self.name)
            .field("value", &"<redacted>")
            .field("domain", &self.domain)
            .field("host_only", &self.host_only)
            .field("path", &self.path)
            .field("secure", &self.secure)
            .field("expires", &self.expires)
            .finish()
    }
}

impl Cookie {
    /// A `Set-Cookie` value received from `host` at `path`, as RFC 6265
    /// reads it. `None` when it is malformed or names another domain.
    fn parse(set_cookie: &str, host: &str, path: &str, now: u64, https: bool) -> Option<Self> {
        let mut parts = set_cookie.split(';');
        let (name, value) = parts.next()?.split_once('=')?;
        let name = name.trim();
        // A token name and a value free of controls: anything else could
        // smuggle a second header/cookie into the `Cookie` header we build.
        let value = value.trim();
        if name.is_empty()
            || name.len() + value.len() > MAX_COOKIE_BYTES
            || !name.bytes().all(|byte| {
                byte.is_ascii_alphanumeric()
                    || matches!(
                        byte,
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
            || value.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
        {
            return None;
        }
        let mut cookie = Self {
            name: name.to_string(),
            value: value.to_string(),
            domain: host.to_string(),
            host_only: true,
            path: default_path(path).to_string(),
            secure: false,
            expires: None,
        };
        let mut max_age = None;
        for attribute in parts {
            let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
            let value = value.trim();
            match key.trim().to_ascii_lowercase().as_str() {
                "domain" if !value.is_empty() => {
                    let domain = value
                        .trim_start_matches('.')
                        .trim_end_matches('.')
                        .to_ascii_lowercase();
                    // A single-label domain (`Domain=in`, `Domain=ac`) is a
                    // public suffix: accepting it would send this cookie to
                    // every host under it. The host itself may be one label
                    // (a local test server), which stays allowed.
                    if domain.is_empty()
                        || (domain != host && !domain.contains('.'))
                        // An IP literal has no subdomains: `Domain=0.0.1`
                        // from 127.0.0.1 suffix-matches 10.0.0.1, and
                        // `Domain=127.0.0.1` from a name ending in that
                        // literal would be sent to the loopback address
                        // itself. Either side being an IP means exact.
                        || ((host.parse::<std::net::IpAddr>().is_ok()
                            || domain.parse::<std::net::IpAddr>().is_ok())
                            && domain != host)
                        || (host != domain && !host.ends_with(&format!(".{domain}")))
                        // India's second-level public suffixes: `Domain=ac.in`
                        // from `vtop.vitap.ac.in` would otherwise be sent to
                        // every institution under ac.in once the jar is
                        // exported (a full public-suffix list is the wider
                        // fix; this covers the suffix this client lives on).
                        || (domain != host
                            && matches!(
                                domain.as_str(),
                                "ac.in" | "co.in" | "edu.in" | "firm.in" | "gen.in"
                                    | "gov.in" | "ind.in" | "mil.in" | "net.in"
                                    | "nic.in" | "org.in" | "res.in"
                            ))
                    {
                        return None;
                    }
                    // An exact IP `Domain` stays host-only, or suffix
                    // matching would send it to names under the literal
                    // (`sub.127.0.0.1`) as if they were subdomains.
                    cookie.host_only = domain.parse::<std::net::IpAddr>().is_ok();
                    cookie.domain = domain;
                }
                "path"
                    if value.starts_with('/')
                        && !value.bytes().any(|byte| byte < 0x20 || byte == 0x7f) =>
                {
                    cookie.path = value.to_string()
                }
                "secure" => cookie.secure = true,
                "max-age" => {
                    // An invalid value is ignored, as an invalid
                    // `Expires` is: overwriting with `None` would let
                    // `Max-Age=0; Max-Age=soon` resurrect a cookie the
                    // server just deleted.
                    if let Some(seconds) = parse_max_age(value) {
                        max_age = Some(now.saturating_add(seconds));
                    }
                }
                "expires" => {
                    if let Some(at) = parse_cookie_date(value) {
                        cookie.expires = Some(at);
                    }
                }
                _ => {}
            }
        }
        // Max-Age wins over Expires; either way the lifetime is capped, so a
        // far-future Expires cannot outlive the cap either.
        cookie.expires = max_age
            .or(cookie.expires)
            .map(|at| at.min(now.saturating_add(MAX_COOKIE_AGE_SECS)));
        // A plain-HTTP answer may not plant a `Secure` cookie (session
        // fixation on the later HTTPS origin; loopback is a secure
        // context, as in browsers), and the `__Secure-`/`__Host-` prefixes
        // keep their RFC 6265bis meaning instead of being mere names.
        let loopback = is_loopback_host(host);
        if cookie.secure && !https && !loopback {
            return None;
        }
        // Prefixes match case-insensitively (RFC 6265bis): `__host-sid`
        // planted over HTTP must not slip past as a mere name.
        let lower_name = cookie.name.to_ascii_lowercase();
        if lower_name.starts_with("__secure-") && !(cookie.secure && (https || loopback)) {
            return None;
        }
        if lower_name.starts_with("__host-")
            && !(cookie.secure && (https || loopback) && cookie.host_only && cookie.path == "/")
        {
            return None;
        }
        // The path is stored and re-emitted verbatim; cap it like the
        // name+value, or one `Set-Cookie` grows the jar without bound.
        if cookie.path.len() > MAX_COOKIE_BYTES {
            return None;
        }
        Some(cookie)
    }

    fn expired(&self, now: u64) -> bool {
        self.expires.is_some_and(|at| at <= now)
    }

    fn matches(&self, https: bool, host: &str, path: &str, now: u64) -> bool {
        let domain = host == self.domain
            || (!self.host_only && host.ends_with(&format!(".{}", self.domain)));
        let path = path == self.path
            || path
                .strip_prefix(self.path.as_str())
                .is_some_and(|rest| self.path.ends_with('/') || rest.starts_with('/'));
        // Loopback is a secure context, as in browsers: a `Secure`
        // cookie planted over `http://127.0.0.1` (allowed above) must
        // also be sent back there, or a local mock's session cookie
        // is stored and then never presented.
        domain && path && (https || !self.secure || is_loopback_host(host)) && !self.expired(now)
    }
}

/// The directory of `path`, as RFC 6265 defaults a cookie's path.
fn default_path(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(at) => path.get(..at).unwrap_or("/"),
    }
}

/// An `Expires` date (`Wed, 21 Oct 2015 07:28:00 GMT`, or with dashes) as
/// unix seconds.
fn parse_cookie_date(text: &str) -> Option<u64> {
    let (mut day, mut month, mut year, mut time) = (None, None, None, None);
    for token in text
        .split([' ', '-', ','])
        .filter(|token| !token.is_empty())
    {
        if token.contains(':') && time.is_none() {
            let mut fields = token.split(':').map(|field| field.parse::<u64>().ok());
            time = Some((fields.next()??, fields.next()??, fields.next()??));
        } else if let Some(parsed) = vtop_proto::dates::parse_month_prefix_ci(token) {
            month = Some(i64::from(parsed));
        } else if let Ok(number) = token.parse::<i64>() {
            match (token.len(), day) {
                (1 | 2, None) => day = Some(number),
                (2, Some(_)) => year = Some(number + if number < 70 { 2000 } else { 1900 }),
                (4, _) => year = Some(number),
                _ => {}
            }
        }
    }
    let (day, month, year, (hours, minutes, seconds)) = (day?, month?, year?, time?);
    // Range-check before any arithmetic: a hostile `Expires` with a huge
    // hour must be ignored, not overflow (a panic in debug builds), and an
    // impossible day must not roll over into the next month.
    if !(1601..=9999).contains(&year)
        || hours > 23
        || minutes > 59
        || seconds > 60
        || !(1..=vtop_proto::dates::days_in_month(year, month)?).contains(&day)
    {
        return None;
    }
    let days = vtop_proto::dates::day_number(day, month, year);
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(i64::try_from(hours * 3600 + minutes * 60 + seconds).ok()?)?;
    Some(seconds.max(0) as u64)
}

/// The cookie name a `Set-Cookie` value deletes at `now` (`Max-Age` at or
/// below zero, or an `Expires` already past; `Max-Age` wins, as in
/// [`Cookie::parse`]), or `None` when it stores a live cookie. Name-only,
/// like the explicit-header merge it feeds: a deletion scoped to another
/// path still retires the explicit copy, and the jar supplies whatever
/// live cookie actually applies to the next hop.
pub(crate) fn deleted_cookie_name(set_cookie: &str, now: u64) -> Option<&str> {
    let mut parts = set_cookie.split(';');
    let (name, _) = parts.next()?.split_once('=')?;
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let mut max_age = None;
    let mut expires = None;
    for attribute in parts {
        let (key, value) = attribute.split_once('=').unwrap_or((attribute, ""));
        match key.trim().to_ascii_lowercase().as_str() {
            // Invalid values are ignored, not clearing an earlier
            // valid one (see `Cookie::parse`).
            "max-age" => {
                if let Some(seconds) = parse_max_age(value.trim()) {
                    max_age = Some(seconds);
                }
            }
            "expires" => {
                if let Some(at) = parse_cookie_date(value.trim()) {
                    expires = Some(at);
                }
            }
            _ => {}
        }
    }
    let deleted = match max_age {
        Some(seconds) => seconds == 0,
        None => expires.is_some_and(|at| at <= now),
    };
    deleted.then_some(name)
}

/// Where a client keeps its session's cookies: a [`ResettableJar`] unless
/// the caller passes another (the app: Android's `CookieManager`, shared
/// with its web view). Values are never logged.
pub trait CookieStore: Send + Sync + std::fmt::Debug {
    /// The `Cookie` header for a request to `url`, if any cookie matches.
    fn header_for(&self, url: &str) -> Option<String>;
    /// Stores the `Set-Cookie` values `url` answered with.
    fn set_cookies(&self, url: &str, set_cookies: &[&str]);
    /// Forgets every cookie.
    fn clear(&self);
}

impl CookieStore for ResettableJar {
    fn header_for(&self, url: &str) -> Option<String> {
        ResettableJar::header_for(self, url)
    }

    fn set_cookies(&self, url: &str, set_cookies: &[&str]) {
        ResettableJar::set_cookies(self, set_cookies.iter().copied(), url);
    }

    fn clear(&self) {
        ResettableJar::clear(self);
    }
}

/// The session's cookies: name and value per domain and path, with
/// `Secure`, `Max-Age` and `Expires` honoured. Emptied in place on a reset.
pub struct ResettableJar {
    cookies: Mutex<Vec<Cookie>>,
    clock: Mutex<Arc<dyn VtopClock>>,
}

impl std::fmt::Debug for ResettableJar {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResettableJar")
            .field("cookies", &self.cookies)
            .finish_non_exhaustive()
    }
}

impl Default for ResettableJar {
    fn default() -> Self {
        Self::with_clock(Arc::new(SystemClock))
    }
}

impl ResettableJar {
    /// A jar whose cookie expiry (`Max-Age` / `Expires`) reads time from `clock`.
    pub fn with_clock(clock: Arc<dyn VtopClock>) -> Self {
        Self {
            cookies: Mutex::new(Vec::new()),
            clock: Mutex::new(clock),
        }
    }

    pub(crate) fn set_clock(&self, clock: Arc<dyn VtopClock>) {
        *self
            .clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner()) = clock;
    }

    fn now_unix(&self) -> u64 {
        self.clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .now_unix()
    }

    fn cookies(&self) -> MutexGuard<'_, Vec<Cookie>> {
        self.cookies
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn clear(&self) {
        self.cookies().clear();
    }

    /// Stores one `Set-Cookie` value as if `url` had sent it.
    pub fn add_cookie_str(&self, cookie: &str, url: &str) {
        self.set_cookies([cookie], url);
    }

    /// Stores the `Set-Cookie` values `url` answered with. A cookie with
    /// the same name, domain and path is replaced in place; an expired one
    /// removes it.
    pub fn set_cookies<'a>(&self, set_cookies: impl IntoIterator<Item = &'a str>, url: &str) {
        let Some((scheme, host, path)) = url_parts(url) else {
            return;
        };
        let https = scheme.eq_ignore_ascii_case("https");
        let now = self.now_unix();
        let mut cookies = self.cookies();
        cookies.retain(|cookie| !cookie.expired(now));
        for cookie in set_cookies
            .into_iter()
            .filter_map(|set_cookie| Cookie::parse(set_cookie, &host, path, now, https))
        {
            let same = cookies.iter().position(|old| {
                old.name == cookie.name && old.domain == cookie.domain && old.path == cookie.path
            });
            // A plain-HTTP answer must not overwrite (or delete) a `Secure`
            // cookie: that is how a downgrade would fixate the session.
            // Nor may it plant a same-named cookie at a longer path: the
            // jar sends longer paths first, so the insecure cookie would
            // shadow the secure one at the server.
            if !https
                && cookies
                    .iter()
                    .any(|old| old.secure && old.name == cookie.name && old.domain == cookie.domain)
            {
                continue;
            }
            match (same, cookie.expired(now)) {
                (Some(at), true) => {
                    cookies.remove(at);
                }
                (Some(at), false) => {
                    if let Some(old) = cookies.get_mut(at) {
                        *old = cookie;
                    }
                }
                (None, true) => {}
                (None, false) => {
                    if cookies.len() >= MAX_COOKIES {
                        cookies.remove(0);
                    }
                    cookies.push(cookie);
                }
            }
        }
    }

    /// The `Cookie` header for a request to `url`, if any cookie matches.
    pub fn header_for(&self, url: &str) -> Option<String> {
        let (scheme, host, path) = url_parts(url)?;
        let https = scheme.eq_ignore_ascii_case("https");
        let now = self.now_unix();
        let mut jar = self.cookies();
        jar.retain(|cookie| !cookie.expired(now));
        let mut matching: Vec<&Cookie> = jar
            .iter()
            .filter(|cookie| cookie.matches(https, &host, path, now))
            .collect();
        // RFC 6265: longer paths first, so a `/vtop` cookie wins over a
        // same-named `/` one at the server, which takes the first it sees.
        matching.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));
        let header = matching
            .iter()
            .map(|cookie| format!("{}={}", cookie.name, cookie.value))
            .collect::<Vec<_>>()
            .join("; ");
        (!header.is_empty()).then_some(header)
    }

    /// Every live cookie as a URL and the `Set-Cookie` value that stores it
    /// there again, to move the cookies into another [`CookieStore`].
    pub fn set_cookie_lines(&self) -> Vec<(String, String)> {
        let now = self.now_unix();
        self.cookies()
            .iter()
            .filter(|cookie| !cookie.expired(now))
            .map(|cookie| {
                let mut line = format!("{}={}; Path={}", cookie.name, cookie.value, cookie.path);
                if !cookie.host_only {
                    line.push_str(&format!("; Domain={}", cookie.domain));
                }
                if cookie.secure {
                    line.push_str("; Secure");
                }
                if let Some(at) = cookie.expires {
                    line.push_str(&format!("; Max-Age={}", at.saturating_sub(now)));
                }
                // An IPv6 domain needs its brackets back, or the URL the
                // receiving store parses names no host at all.
                let host = if cookie.domain.contains(':') {
                    format!("[{}]", cookie.domain)
                } else {
                    cookie.domain.clone()
                };
                (format!("https://{host}{}", cookie.path), line)
            })
            .collect()
    }
}

/// `Debug` shows only whether a CSRF token is held, never the token.
#[derive(Clone, PartialEq, Eq)]
enum AuthState {
    Anonymous {
        csrf_token: Option<String>,
    },
    /// Cookies came from outside (saved session, WebView, server request)
    /// and have not been checked against VTOP yet.
    Restored {
        csrf_token: Option<String>,
    },
    Authenticated {
        csrf_token: String,
    },
}

impl std::fmt::Debug for AuthState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (name, has_csrf_token) = match self {
            Self::Anonymous { csrf_token } => ("Anonymous", csrf_token.is_some()),
            Self::Restored { csrf_token } => ("Restored", csrf_token.is_some()),
            Self::Authenticated { .. } => ("Authenticated", true),
        };
        formatter
            .debug_struct(name)
            .field("csrf_token", &has_csrf_token)
            .finish()
    }
}

impl AuthState {
    fn csrf_token(&self) -> Option<&str> {
        match self {
            Self::Anonymous { csrf_token } | Self::Restored { csrf_token } => csrf_token.as_deref(),
            Self::Authenticated { csrf_token } => Some(csrf_token),
        }
    }
}

/// Auth state, CSRF token and registration number for one VTOP session.
/// The cookies themselves live in the shared [`ResettableJar`]. `Debug`
/// hides the external cookie values and the registration number.
pub struct SessionManager {
    state: AuthState,
    external_cookie_header: Option<String>,
    registration_number: Option<RegistrationNumber>,
}

impl std::fmt::Debug for SessionManager {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SessionManager")
            .field("state", &self.state)
            .field(
                "external_cookie_header",
                &self.external_cookie_header.as_deref().map(CookieNames),
            )
            .field("registration_number", &self.registration_number.is_some())
            .finish()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            state: AuthState::Anonymous { csrf_token: None },
            external_cookie_header: None,
            registration_number: None,
        }
    }

    pub fn set_csrf_token(&mut self, token: String) {
        // A token is one opaque value: surrounding whitespace is page
        // noise, and whitespace/controls inside it could smuggle a second
        // field/header wherever the token is later interpolated.
        let token = token.trim().to_string();
        if token.is_empty() || token.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
            return;
        }
        self.state =
            match std::mem::replace(&mut self.state, AuthState::Anonymous { csrf_token: None }) {
                AuthState::Anonymous { .. } => AuthState::Anonymous {
                    csrf_token: Some(token),
                },
                AuthState::Restored { .. } => AuthState::Restored {
                    csrf_token: Some(token),
                },
                AuthState::Authenticated { .. } => AuthState::Authenticated { csrf_token: token },
            };
    }

    pub fn csrf_token(&self) -> Option<String> {
        self.state.csrf_token().map(str::to_owned)
    }

    /// Marks the session signed in. Without a CSRF token that is impossible,
    /// so the session falls back to anonymous.
    pub fn set_authenticated(&mut self, authenticated: bool) {
        self.external_cookie_header = None;
        if !authenticated {
            // The registration number belongs to the signed-in session:
            // keeping it would pair the previous student with whatever
            // cookies/CSRF a later sign-in or OTP challenge holds (a
            // snapshot taken then would resurrect them).
            self.registration_number = None;
        }
        let csrf_token = self.csrf_token();
        self.state = match (authenticated, csrf_token) {
            (true, Some(csrf_token)) => AuthState::Authenticated { csrf_token },
            (true, None) => AuthState::Anonymous { csrf_token: None },
            (false, csrf_token) => AuthState::Anonymous { csrf_token },
        };
    }

    pub fn is_authenticated(&self) -> bool {
        matches!(self.state, AuthState::Authenticated { .. })
    }

    pub fn is_cookie_external(&self) -> bool {
        matches!(self.state, AuthState::Restored { .. })
    }

    pub fn set_cookie_external(&mut self, external: bool) {
        if !external {
            self.external_cookie_header = None;
        }
        let csrf_token = self.csrf_token();
        self.state = match (external, &self.state, csrf_token) {
            (true, _, csrf_token) => AuthState::Restored { csrf_token },
            (false, AuthState::Authenticated { .. }, Some(csrf_token)) => {
                AuthState::Authenticated { csrf_token }
            }
            (false, _, csrf_token) => AuthState::Anonymous { csrf_token },
        };
    }

    pub fn clear(&mut self) {
        self.state = AuthState::Anonymous { csrf_token: None };
        self.external_cookie_header = None;
        self.registration_number = None;
    }

    /// Remembers the raw header and marks the session restored. The caller
    /// adds the cookie pairs to the jar.
    pub fn set_external_cookie_header(&mut self, cookie: String) {
        self.external_cookie_header = Some(cookie);
        // These cookies are unchecked and may be another student's: the
        // previous session's CSRF token and registration number must not
        // ride along, or a snapshot would pair them with these cookies
        // and a resume would trust it as that student signed in.
        // Callers that hold a checked token/number set them after this.
        self.registration_number = None;
        self.state = AuthState::Restored { csrf_token: None };
    }

    pub fn external_cookie_header(&self) -> Option<&str> {
        self.external_cookie_header.as_deref()
    }

    pub fn set_registration_number(&mut self, registration_number: RegistrationNumber) {
        self.registration_number = Some(registration_number);
    }

    pub fn registration_number(&self) -> Option<&RegistrationNumber> {
        self.registration_number.as_ref()
    }
}

/// Everything needed to resume a signed-in (or OTP-pending) session in a
/// fresh process. The server hands this to its caller instead of storing it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionState {
    /// `Cookie` header value for `{base_url}/vtop`.
    pub cookies: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub csrf_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_number: Option<String>,
    /// Unix seconds at which a security OTP was issued, when a login is
    /// waiting for one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otp_issued_at: Option<u64>,
    /// Unix seconds of the last real login, for callers that re-login after
    /// a fixed session age.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logged_in_at: Option<u64>,
}

impl std::fmt::Debug for SessionState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never the cookie values or the CSRF token.
        formatter
            .debug_struct("SessionState")
            .field("cookies", &CookieNames(&self.cookies))
            .field("csrf_token", &self.csrf_token.is_some())
            .field("registration_number", &self.registration_number.is_some())
            .field("otp_issued_at", &self.otp_issued_at)
            .field("logged_in_at", &self.logged_in_at)
            .finish()
    }
}

impl std::fmt::Display for SessionState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never print cookie or CSRF values.
        write!(
            formatter,
            "SessionState(cookies={}B, csrf={}, regno={}, otp_pending={})",
            self.cookies.len(),
            self.csrf_token.is_some(),
            self.registration_number.is_some(),
            self.otp_issued_at.is_some()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PersistedVtopSession;

    #[test]
    fn authentication_requires_a_csrf_token() {
        let mut session = SessionManager::new();
        session.set_authenticated(true);
        assert!(!session.is_authenticated());

        session.set_csrf_token("csrf".to_string());
        session.set_authenticated(true);
        assert!(session.is_authenticated());
    }

    #[test]
    fn csrf_token_is_trimmed_and_controls_are_refused() {
        let mut session = SessionManager::new();
        session.set_csrf_token("  csrf-1  ".to_string());
        assert_eq!(session.csrf_token().as_deref(), Some("csrf-1"));
        session.set_csrf_token("csrf-2\r\nX-Injected: 1".to_string());
        assert_eq!(session.csrf_token().as_deref(), Some("csrf-1"));
        session.set_csrf_token("two words".to_string());
        assert_eq!(session.csrf_token().as_deref(), Some("csrf-1"));
    }

    #[test]
    fn restored_and_authenticated_are_distinct_states() {
        let mut session = SessionManager::new();
        session.set_cookie_external(true);
        assert!(session.is_cookie_external());
        assert!(!session.is_authenticated());

        session.set_csrf_token("csrf".to_string());
        session.set_authenticated(true);
        assert!(session.is_authenticated());
        assert!(!session.is_cookie_external());
    }

    #[test]
    fn leaving_external_mode_keeps_an_authenticated_session() {
        let mut session = SessionManager::new();
        session.set_external_cookie_header("JSESSIONID=stale".to_string());
        assert_eq!(session.external_cookie_header(), Some("JSESSIONID=stale"));
        session.set_csrf_token("csrf".to_string());
        session.set_authenticated(true);
        assert_eq!(session.external_cookie_header(), None);
        session.set_cookie_external(false);
        assert!(session.is_authenticated());
        assert_eq!(session.external_cookie_header(), None);
    }

    #[test]
    fn signing_out_or_importing_cookies_drops_the_previous_student() {
        let mut session = SessionManager::new();
        session.set_csrf_token("csrf-a".to_string());
        session.set_registration_number(
            crate::inputs::RegistrationNumber::parse("22BCE0001").unwrap(),
        );
        session.set_authenticated(true);
        assert!(session.registration_number().is_some());
        // Sign-out / an OTP challenge for whoever signs in next must not
        // keep naming the previous student.
        session.set_authenticated(false);
        assert!(session.registration_number().is_none());

        session.set_registration_number(
            crate::inputs::RegistrationNumber::parse("22BCE0001").unwrap(),
        );
        session.set_authenticated(true);
        // Unchecked external cookies may be another student's: neither
        // the old number nor the old CSRF token pairs with them.
        session.set_external_cookie_header("JSESSIONID=other".to_string());
        assert!(session.is_cookie_external());
        assert!(session.registration_number().is_none());
        assert!(session.csrf_token().is_none());
    }

    #[test]
    fn resettable_jar_clears_in_place() {
        let jar = ResettableJar::default();
        let url = "https://vtop.example/vtop";
        jar.add_cookie_str("JSESSIONID=abc", url);
        assert_eq!(jar.header_for(url).as_deref(), Some("JSESSIONID=abc"));
        jar.clear();
        assert_eq!(jar.header_for(url), None);
    }

    #[test]
    fn jar_follows_domain_path_secure_and_expiry() {
        let jar = ResettableJar::default();
        jar.set_cookies(
            [
                "JSESSIONID=a; Path=/vtop; Secure; HttpOnly",
                "SERVERID=s1; Path=/",
                "WIDE=w; Domain=.example.in; Path=/",
                "OTHER=o; Domain=elsewhere.in",
                "GONE=g; Max-Age=0",
                "OLD=o; Expires=Thu, 01-Jan-1970 00:00:01 GMT",
                "LATER=l; Expires=Fri, 31 Dec 2100 23:59:59 GMT; Path=/vtop",
            ],
            "https://vtop.example.in/vtop/login",
        );
        assert_eq!(
            jar.header_for("https://vtop.example.in/vtop/content?x=1")
                .as_deref(),
            Some("JSESSIONID=a; LATER=l; SERVERID=s1; WIDE=w")
        );
        assert_eq!(
            jar.header_for("http://vtop.example.in/vtop").as_deref(),
            Some("LATER=l; SERVERID=s1; WIDE=w")
        );
        assert_eq!(
            jar.header_for("https://vtop.example.in/vtopx").as_deref(),
            Some("SERVERID=s1; WIDE=w")
        );
        assert_eq!(
            jar.header_for("https://mail.example.in/").as_deref(),
            Some("WIDE=w")
        );
        // Replaced in place, then deleted by an expired one.
        jar.add_cookie_str("SERVERID=s2; Path=/", "https://vtop.example.in/");
        assert!(
            jar.header_for("https://vtop.example.in/")
                .unwrap()
                .starts_with("SERVERID=s2")
        );
        jar.add_cookie_str(
            "SERVERID=x; Path=/; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
            "https://vtop.example.in/",
        );
        assert_eq!(
            jar.header_for("https://vtop.example.in/").as_deref(),
            Some("WIDE=w")
        );
    }

    #[test]
    fn set_cookie_lines_store_the_same_cookies_again() {
        let jar = ResettableJar::default();
        let url = "https://vtop.example.in/vtop/login";
        jar.set_cookies(
            [
                "JSESSIONID=a; Path=/vtop; Secure; HttpOnly",
                "WIDE=w; Domain=.example.in; Path=/",
                "LATER=l; Expires=Fri, 31 Dec 2100 23:59:59 GMT; Path=/vtop",
                "GONE=g; Max-Age=0",
            ],
            url,
        );
        let copy = ResettableJar::default();
        for (url, line) in jar.set_cookie_lines() {
            copy.add_cookie_str(&line, &url);
        }
        for url in [
            "https://vtop.example.in/vtop/content",
            "http://vtop.example.in/vtop",
            "https://mail.example.in/",
        ] {
            assert_eq!(copy.header_for(url), jar.header_for(url), "{url}");
        }
    }

    #[test]
    fn cookie_dates_parse() {
        assert_eq!(parse_cookie_date("Thu, 01 Jan 1970 00:00:00 GMT"), Some(0));
        assert_eq!(
            parse_cookie_date("Wed, 21-Oct-15 07:28:00 GMT"),
            Some(1_445_412_480)
        );
        assert_eq!(
            parse_cookie_date("Mon, 09 Nov 2026 01:02:03 GMT"),
            Some(1_794_186_123)
        );
        assert_eq!(parse_cookie_date("soon"), None);
    }

    #[test]
    fn huge_max_age_is_capped_instead_of_never_expiring() {
        let now = 1_800_000_000;
        let cap = now + MAX_COOKIE_AGE_SECS;
        for (header, expires) in [
            ("a=1; Max-Age=60", Some(now + 60)),
            ("a=1; Max-Age=9223372036854775807", Some(cap)),
            ("a=1; Max-Age=99999999999999999999999999", Some(cap)),
            ("a=1; Max-Age=-99999999999999999999999999", Some(now)),
            ("a=1; Expires=Fri, 31 Dec 2100 23:59:59 GMT", Some(cap)),
            ("a=1; Max-Age=soon", None),
        ] {
            let cookie = Cookie::parse(header, "vtop.example.in", "/vtop", now, true).unwrap();
            assert_eq!(cookie.expires, expires, "{header}");
        }
    }

    #[test]
    fn session_state_display_hides_secrets() {
        let state = SessionState {
            cookies: "JSESSIONID=secret".into(),
            csrf_token: Some("csrf-secret".into()),
            registration_number: Some("22BCE0001".into()),
            otp_issued_at: None,
            logged_in_at: None,
        };
        let shown = state.to_string();
        assert!(!shown.contains("secret"));
        assert!(!shown.contains("22BCE0001"));
    }

    #[test]
    fn session_debug_shows_cookie_names_and_lengths_only() {
        let state = SessionState {
            cookies: "JSESSIONID=secret-1; SERVERID=s9".into(),
            csrf_token: Some("csrf-secret".into()),
            registration_number: Some("22BCE0001".into()),
            otp_issued_at: Some(7),
            logged_in_at: None,
        };
        let shown = format!("{state:?}");
        assert!(
            shown.contains(r#"["JSESSIONID(8B)", "SERVERID(2B)"]"#),
            "{shown}"
        );
        for secret in ["secret", "s9", "22BCE0001"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
        let saved = PersistedVtopSession {
            username: "22BCE0001".into(),
            saved_at_epoch_ms: 1,
            cookies: Some(state.cookies.clone()),
            csrf_token: state.csrf_token.clone(),
            registration_number: state.registration_number.clone(),
            logged_in_at: Some(2),
        };
        let shown = format!("{saved:?}");
        assert!(shown.contains("JSESSIONID(8B)"), "{shown}");
        for secret in ["secret", "s9", "22BCE0001"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
    }

    #[test]
    fn hostile_cookie_headers_are_ignored_not_fatal() {
        // Huge hour: must not overflow; impossible day: must not roll over.
        assert_eq!(
            parse_cookie_date("Wed, 21 Oct 2015 18446744073709551615:28:00 GMT"),
            None
        );
        assert_eq!(parse_cookie_date("Mon, 31 Feb 2026 01:02:03 GMT"), None);
        let jar = ResettableJar::default();
        jar.set_cookies(
            [
                // Public-suffix domain: would leak to every .in host.
                "LEAK=x; Domain=in; Path=/",
                // Control character in the value.
                "BAD=a\u{7f}b; Path=/",
                "OK=1; Path=/",
            ],
            "https://vtop.example.in/vtop/login",
        );
        assert_eq!(jar.header_for("https://other.in/"), None);
        // `ac.in` is a public suffix too, not just `in`.
        jar.add_cookie_str(
            "LEAK2=x; Domain=ac.in; Path=/",
            "https://vtop.vitap.ac.in/vtop/login",
        );
        assert_eq!(jar.header_for("https://other.ac.in/"), None);
        // Plain HTTP cannot plant a Secure (or prefixed) cookie for the
        // HTTPS origin to pick up later.
        jar.add_cookie_str("FIXED=f; Path=/; Secure", "http://vtop.example.in/");
        jar.add_cookie_str("__Host-SID=f; Path=/; Secure", "http://vtop.example.in/");
        jar.add_cookie_str(
            "__Host-SID=real; Path=/; Secure",
            "https://vtop.example.in/",
        );
        let header = jar.header_for("https://vtop.example.in/").unwrap();
        assert!(!header.contains("FIXED="), "{header}");
        assert!(header.contains("__Host-SID=real"), "{header}");
        assert_eq!(
            jar.header_for("https://vtop.example.in/").as_deref(),
            Some("OK=1; __Host-SID=real")
        );
        // Plain HTTP cannot overwrite or delete a Secure cookie.
        jar.add_cookie_str(
            "JSESSIONID=real; Path=/; Secure",
            "https://vtop.example.in/",
        );
        jar.add_cookie_str("JSESSIONID=fixed; Path=/", "http://vtop.example.in/");
        jar.add_cookie_str(
            "JSESSIONID=gone; Path=/; Max-Age=0",
            "http://vtop.example.in/",
        );
        jar.add_cookie_str(
            "JSESSIONID=shadow; Path=/vtop",
            "http://vtop.example.in/vtop/login",
        );
        assert!(
            jar.header_for("https://vtop.example.in/vtop")
                .is_some_and(
                    |header| header.contains("JSESSIONID=real") && !header.contains("shadow")
                )
        );
    }

    #[test]
    fn ip_cookies_do_not_suffix_match_and_bad_max_age_keeps_deletion() {
        let jar = ResettableJar::default();
        // `Domain=0.0.1` from 127.0.0.1 must not ride to 10.0.0.1, and
        // an exact IP domain must not ride to names under the literal.
        jar.add_cookie_str("LEAK=x; Domain=0.0.1; Path=/", "https://127.0.0.1/");
        jar.add_cookie_str("SID=s; Domain=127.0.0.1; Path=/", "https://127.0.0.1/");
        assert_eq!(jar.header_for("https://10.0.0.1/"), None);
        assert_eq!(jar.header_for("https://sub.127.0.0.1/"), None);
        assert_eq!(
            jar.header_for("https://127.0.0.1/").as_deref(),
            Some("SID=s")
        );
        // A name ending in an IP literal cannot plant a cookie for the
        // address itself.
        jar.add_cookie_str("LEAK2=y; Domain=127.0.0.1; Path=/", "https://x.127.0.0.1/");
        assert_eq!(
            jar.header_for("https://127.0.0.1/").as_deref(),
            Some("SID=s")
        );
        // An invalid later `Max-Age` does not resurrect a deletion.
        jar.add_cookie_str(
            "SID=gone; Path=/; Max-Age=0; Max-Age=soon",
            "https://127.0.0.1/",
        );
        assert_eq!(jar.header_for("https://127.0.0.1/"), None);
        assert_eq!(
            deleted_cookie_name("SID=gone; Max-Age=0; Max-Age=soon", 1_800_000_000),
            Some("SID")
        );
        // A `Secure` cookie planted over loopback HTTP is sent back
        // there (a secure context), but not over plain HTTP elsewhere.
        jar.add_cookie_str("LOCAL=l; Path=/; Secure", "http://127.0.0.1/");
        assert_eq!(
            jar.header_for("http://127.0.0.1/").as_deref(),
            Some("LOCAL=l")
        );
    }

    #[test]
    fn resettable_jar_uses_injected_clock_for_expiry_and_lines() {
        use std::future::Future;
        use std::pin::Pin;
        use std::sync::atomic::{AtomicU64, Ordering};
        use std::time::Duration;

        struct StepClock(AtomicU64);
        impl VtopClock for StepClock {
            fn now_unix(&self) -> u64 {
                self.0.load(Ordering::SeqCst)
            }
            fn sleep(&self, _dur: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
                Box::pin(async {})
            }
        }

        let clock = Arc::new(StepClock(AtomicU64::new(1_800_000_000)));
        let jar = ResettableJar::with_clock(clock.clone());
        jar.set_cookies(
            ["SID=live; Path=/vtop; Max-Age=60"],
            "https://vtop.example.in/vtop/login",
        );
        assert_eq!(
            jar.header_for("https://vtop.example.in/vtop/content")
                .as_deref(),
            Some("SID=live")
        );

        clock.0.store(1_800_000_040, Ordering::SeqCst);
        let lines = jar.set_cookie_lines();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].1.contains("Max-Age=20"), "{lines:?}");

        clock.0.store(1_800_000_060, Ordering::SeqCst);
        assert_eq!(jar.header_for("https://vtop.example.in/vtop/content"), None);
        assert!(jar.set_cookie_lines().is_empty());
    }
}
