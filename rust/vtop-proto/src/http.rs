//! The request a machine asks a transport to send and the response it gets
//! back. Transports never follow redirects: a 3xx comes back as is, with its
//! `Location` and every `Set-Cookie`, so the machine sees each step.

use std::fmt;

/// The multipart boundary. The fields VTOP takes (registration numbers,
/// semester ids, CSRF tokens) never contain it.
const BOUNDARY: &str = "mitaoemate-7d1f0c9a5b3e";

/// The two methods VTOP uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    /// A `GET`'s head only: a file's name and type for a downloader
    /// elsewhere.
    Head,
}

/// One request. `Debug` shows only the method and the URL without its
/// query: the body can carry a password or OTP, and the headers or a
/// download's query a CSRF token.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// Whether the transport may send it again after a failed attempt.
    /// False for actions (an outing applied twice is two outings).
    pub retry: bool,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
            retry: true,
        }
    }

    /// A `POST` of an already encoded `application/x-www-form-urlencoded`
    /// body, sent byte for byte.
    pub fn post(url: impl Into<String>, body: impl Into<String>) -> Self {
        Self {
            method: Method::Post,
            url: url.into(),
            headers: vec![(
                "Content-Type".into(),
                "application/x-www-form-urlencoded".into(),
            )],
            body: body.into().into_bytes(),
            retry: true,
        }
    }

    /// A `POST` with an `application/x-www-form-urlencoded` body.
    pub fn form(url: impl Into<String>, pairs: &[(&str, &str)]) -> Self {
        Self::post(url, form_encode(pairs))
    }

    /// A `POST` with a `multipart/form-data` body of text fields.
    pub fn multipart(url: impl Into<String>, fields: &[(&str, &str)]) -> Self {
        let mut body = String::new();
        for (name, value) in fields {
            // A name must not break out of its quoted parameter, and a
            // value must not forge a boundary and inject extra fields
            // (the values are server-supplied tokens). Corrupting such a
            // value fails the request; injecting a field could pass it.
            let name: String = name
                .chars()
                .map(|c| {
                    // A trailing backslash would escape the closing
                    // quote for parsers that honour `\"` in the name.
                    if matches!(c, '"' | '\\' | '\r' | '\n') {
                        '_'
                    } else {
                        c
                    }
                })
                .collect();
            let value = value.replace(BOUNDARY, "mitaoemate-boundary");
            body.push_str(&format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            ));
        }
        body.push_str(&format!("--{BOUNDARY}--\r\n"));
        Self {
            method: Method::Post,
            url: url.into(),
            headers: vec![(
                "Content-Type".into(),
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )],
            body: body.into_bytes(),
            retry: true,
        }
    }

    /// Sent at most once: see [`Request::retry`].
    pub fn once(mut self) -> Self {
        self.retry = false;
        self
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        // Header names are tokens and values carry no controls: a name or
        // value built from server- or user-supplied text (a pasted cookie
        // header, a configured base URL) must not smuggle CR/LF and inject
        // whole new headers into a transport that writes them raw. A name
        // with nothing token-like left is dropped, not sent empty.
        let name: String = name
            .into()
            .chars()
            .filter(|c| {
                c.is_ascii_alphanumeric()
                    || matches!(
                        c,
                        '!' | '#'
                            | '$'
                            | '%'
                            | '&'
                            | '\''
                            | '*'
                            | '+'
                            | '-'
                            | '.'
                            | '^'
                            | '_'
                            | '`'
                            | '|'
                            | '~'
                    )
            })
            .collect();
        if !name.is_empty() {
            let value: String = value
                .into()
                .chars()
                .filter(|c| !c.is_control() || *c == '\t')
                .collect();
            self.headers.push((name, value));
        }
        self
    }
}

/// The URL as `Debug` may show it: no query/fragment (a download's query
/// carries the CSRF token), no userinfo (it can carry a password) and no
/// `;jsessionid=…` path parameter (a session id is a cookie by another
/// name).
pub(crate) fn debug_url(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or(url);
    let url = strip_jsessionid(url);
    let url = url.as_str();
    // Scheme-relative (`//user:pass@host/…`) carries userinfo too.
    let split = url
        .split_once("://")
        .map(|(scheme, rest)| (Some(scheme), rest))
        .or_else(|| url.strip_prefix("//").map(|rest| (None, rest)));
    match split {
        Some((scheme, rest)) => {
            let authority_end = rest.find('/').unwrap_or(rest.len());
            let (authority, path) = rest.split_at_checked(authority_end).unwrap_or((rest, ""));
            match authority.rsplit_once('@') {
                Some((_, host)) => match scheme {
                    Some(scheme) => format!("{scheme}://{host}{path}"),
                    None => format!("//{host}{path}"),
                },
                None => url.to_string(),
            }
        }
        // No scheme at all: `user:pass@host/…` still carries userinfo in
        // its first segment.
        None => {
            let authority_end = url.find('/').unwrap_or(url.len());
            let (authority, path) = url.split_at_checked(authority_end).unwrap_or((url, ""));
            match authority.rsplit_once('@') {
                Some((_, host)) => format!("{host}{path}"),
                None => url.to_string(),
            }
        }
    }
}

/// `url` with every `;jsessionid=…` path parameter removed.
fn strip_jsessionid(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    let mut rest = url;
    loop {
        let Some(at) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let (before, after) = rest.split_at_checked(at).unwrap_or((rest, ""));
        let param = after.get(1..).unwrap_or_default();
        let value_end = param.find(['/', ';']).unwrap_or(param.len());
        let (pair, tail) = param.split_at_checked(value_end).unwrap_or((param, ""));
        if pair
            .split_once('=')
            .is_some_and(|(name, _)| name.eq_ignore_ascii_case("jsessionid"))
        {
            out.push_str(before);
            rest = tail;
        } else {
            out.push_str(before);
            out.push(';');
            rest = param;
        }
    }
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} {}", self.method, debug_url(&self.url))
    }
}

/// One response, after no redirects. `url` is the URL that answered.
/// `Debug` shows only the status and URL.
#[derive(Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub url: String,
    pub body: Vec<u8>,
}

impl Response {
    /// The first header with this name, ignoring case.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    /// When the server sent this, by its `Date` header (VTOP's clock, not the phone's);
    /// `fallback_now` when it has none.
    pub fn server_time(&self, fallback_now: u64) -> u64 {
        self.header("date")
            .and_then(parse_http_date)
            .unwrap_or(fallback_now)
    }

    /// Every `Set-Cookie` value, in order.
    pub fn set_cookies(&self) -> impl Iterator<Item = &str> {
        self.headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, value)| value.as_str())
    }

    /// Where a redirect points, if this is one. Only the statuses a
    /// client actually follows count: a `304` (or `300`/`305`/`306`)
    /// carrying a stray `Location` is not a bounce anywhere.
    pub fn redirect(&self) -> Option<&str> {
        matches!(self.status, 301 | 302 | 303 | 307 | 308)
            .then(|| self.header("location"))
            .flatten()
    }

    /// The body as text; invalid UTF-8 becomes U+FFFD.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.status, debug_url(&self.url))
    }
}

/// Whether HTTP `status` indicates VTOP is down or timed out behind a gateway
/// (`502`, `503`, `504`).
pub const fn is_vtop_outage_status(status: u16) -> bool {
    matches!(status, 502..=504)
}

/// Maps HTTP `502`/`503`/`504` to [`crate::error::VtopError::VtopUnavailable`];
/// `None` for any other status.
pub fn vtop_outage_error(status: u16) -> Option<crate::error::VtopError> {
    match status {
        504 => Some(crate::error::VtopError::VtopUnavailable(
            "VTOP took too long to answer".into(),
        )),
        502 | 503 => Some(crate::error::VtopError::VtopUnavailable(
            "VTOP is down right now".into(),
        )),
        _ => None,
    }
}

/// Percent-encodes everything except `A-Z a-z 0-9 - . _ ~` (as the
/// `urlencoding` crate did, so request bodies stay byte-identical).
pub fn url_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `name=value&...` as browsers encode a form (and reqwest's `.form()`):
/// `A-Z a-z 0-9 * - . _` kept, space as `+`, everything else `%XX`.
pub fn form_encode(pairs: &[(&str, &str)]) -> String {
    fn encode(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for byte in text.bytes() {
            match byte {
                b' ' => out.push('+'),
                b'*' | b'-' | b'.' | b'_' => out.push(byte as char),
                byte if byte.is_ascii_alphanumeric() => out.push(byte as char),
                byte => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
    pairs
        .iter()
        .map(|(name, value)| format!("{}={}", encode(name), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

/// `unix` seconds as an HTTP date, `Sun, 06 Nov 1994 08:49:37 GMT`.
pub fn http_date(unix: u64) -> String {
    let (days, secs) = ((unix / 86_400) as i64, unix % 86_400);
    let (year, month, day) = crate::dates::civil_date(days);
    format!(
        "{}, {day:02} {} {year} {:02}:{:02}:{:02} GMT",
        crate::dates::weekday(days).short(),
        crate::dates::month_short(month).unwrap_or_default(),
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

/// An HTTP date, `Sun, 06 Nov 1994 08:49:37 GMT`, as unix seconds ([`http_date`] backwards).
pub fn parse_http_date(text: &str) -> Option<u64> {
    let mut parts = text.split_whitespace();
    // `Sun,` — the weekday is checked against the date below, not skipped:
    // a header whose weekday disagrees with its date is not one to trust
    // for "when did the server send this".
    let weekday = crate::dates::Weekday::parse_short_ascii_ci(parts.next()?.strip_suffix(',')?)?;
    let digits = |part: &str| {
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse::<i64>().ok())
            .flatten()
    };
    let day: i64 = digits(parts.next()?)?;
    let month = i64::from(crate::dates::parse_month_exact(parts.next()?)?);
    let year: i64 = digits(parts.next()?)?;
    if !(1970..=9999).contains(&year) {
        return None;
    }
    let max_day = crate::dates::days_in_month(year, month)?;
    if !(1..=max_day).contains(&day) {
        return None;
    }
    let mut clock = parts.next()?.split(':');
    let hour: i64 = digits(clock.next()?)?;
    let minute: i64 = digits(clock.next()?)?;
    let second: i64 = digits(clock.next()?)?;
    if clock.next().is_some()
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    let tz = parts.next()?;
    if !matches!(tz, "GMT" | "UTC") || parts.next().is_some() {
        return None;
    }
    let days = crate::dates::day_number(day, month, year);
    if crate::dates::weekday(days) != weekday {
        return None;
    }
    let total = days
        .checked_mul(86_400)?
        .checked_add(hour.checked_mul(3600)?)?
        .checked_add(minute.checked_mul(60)?)?
        .checked_add(second)?;
    u64::try_from(total).ok()
}

/// An absolute URL's scheme, host (no port, lower case) and path (no query
/// or fragment, `/` when empty). `None` for anything without `scheme://`.
pub fn url_parts(url: &str) -> Option<(&str, String, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let mut scheme_chars = scheme.chars();
    if !scheme_chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return None;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, rest) = rest.split_at_checked(end)?;
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    // A port, when present, is digits in range; anything else is not a
    // host:port the transport would agree with us about.
    let valid_port = |port: &str| {
        !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
            && port.parse::<u32>().is_ok_and(|port| port <= 65_535)
    };
    let host = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']')?;
            if !(after.is_empty() || after.strip_prefix(':').is_some_and(valid_port))
                || host.is_empty()
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.'))
            {
                return None;
            }
            host
        }
        None => {
            let (host, port) = match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            };
            if port.is_some_and(|port| !valid_port(port))
                || host.is_empty()
                || !host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'))
            {
                return None;
            }
            host
        }
    };
    let path = rest.split(['?', '#']).next().unwrap_or_default();
    Some((
        scheme,
        host.to_ascii_lowercase(),
        if path.is_empty() { "/" } else { path },
    ))
}

/// Where a `Location` points from `base`: absolute, scheme-relative,
/// path-absolute, query-only or relative to `base`'s directory. Dot
/// segments are kept as they are (VTOP sends none).
pub fn join_url(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    // Absolute only when `scheme://` leads: a `://` inside a relative
    // location's query (`/x?u=https://…`) does not make it absolute.
    if let Some((scheme, _)) = location.split_once("://")
        && !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        && scheme
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return Some(location.to_string());
    }
    let (scheme, rest) = base.split_once("://")?;
    let origin_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at_checked(origin_end)?;
    let origin = format!("{scheme}://{authority}");
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let path = if path.is_empty() { "/" } else { path };
    Some(if location.is_empty() || location.starts_with('#') {
        format!("{origin}{path}{location}")
    } else if let Some(after) = location.strip_prefix("//") {
        format!("{scheme}://{after}")
    } else if location.starts_with('/') {
        format!("{origin}{location}")
    } else if location.starts_with('?') {
        format!("{origin}{path}{location}")
    } else {
        let dir = path
            .rfind('/')
            .and_then(|at| path.get(..=at))
            .unwrap_or_default();
        let dir = if dir.is_empty() { "/" } else { dir };
        format!("{origin}{dir}{location}")
    })
}

fn is_cookie_attribute_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "path"
            | "domain"
            | "expires"
            | "max-age"
            | "secure"
            | "httponly"
            | "samesite"
            | "priority"
            | "partitioned"
    )
}

/// Splits a `Cookie`/`Set-Cookie`-ish header into `name=value` pairs, dropping
/// attributes and keeping the last value for a repeated name, at the last
/// occurrence's position.
pub fn cookie_pairs(cookie_header: &str) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    for part in cookie_header.split(';') {
        let Some((raw_name, raw_value)) = part.trim().split_once('=') else {
            continue;
        };
        let name = raw_name.trim();
        let value = raw_value.trim();
        // Names are tokens and values must not carry controls: pairs are
        // rejoined into a `Cookie` header, where a CR/LF would inject
        // whole new headers.
        // An empty value is a real pair (`JSESSIONID=; Path=/` is how a
        // server clears the cookie); dropping it would keep the stale
        // value alive in any jar these pairs are merged into.
        if name.is_empty()
            || is_cookie_attribute_name(name)
            || !name.bytes().all(|b| {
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
            || value.chars().any(char::is_control)
        {
            continue;
        }

        if let Some(at) = pairs
            .iter()
            .position(|(existing_name, _)| existing_name.eq_ignore_ascii_case(name))
        {
            pairs.remove(at);
        }
        pairs.push((name.to_string(), value.to_string()));
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_encode_matches_the_urlencoding_crate() {
        for text in [
            "",
            "abc-._~XYZ09",
            "a b+c&d=e/f?g",
            "pässwörd!@#$%^*()",
            "தமிழ்",
            "\n\t\"'",
        ] {
            assert_eq!(url_encode(text), urlencoding::encode(text), "{text}");
        }
    }

    #[test]
    fn form_encode_is_the_browser_form_encoding() {
        assert_eq!(
            form_encode(&[("x", "Mon, 09 Nov 2026 01:02:03 GMT"), ("a*-._~", "ü/+")]),
            "x=Mon%2C+09+Nov+2026+01%3A02%3A03+GMT&a*-._%7E=%C3%BC%2F%2B"
        );
    }

    #[test]
    fn http_dates_match_the_httpdate_crate() {
        for unix in [0, 784_111_777, 951_782_400, 1_794_165_073, 4_102_444_799] {
            let expected = httpdate::fmt_http_date(
                std::time::UNIX_EPOCH + std::time::Duration::from_secs(unix),
            );
            assert_eq!(http_date(unix), expected, "{unix}");
            assert_eq!(parse_http_date(&expected), Some(unix), "{unix}");
        }
        assert_eq!(parse_http_date("not a date"), None);
        assert_eq!(parse_http_date("Sun, 31 Feb 2026 08:49:37 GMT"), None);
        assert_eq!(parse_http_date("Sat, 29 Feb 2025 08:49:37 GMT"), None);
        assert_eq!(
            parse_http_date("Thu, 29 Feb 2024 08:49:37 GMT"),
            Some(1_709_196_577)
        );
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 24:00:00 GMT"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:60:00 GMT"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:60 GMT"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37:00 GMT"), None);
        assert_eq!(
            parse_http_date("Sun, 06 Nov 999999999999999 08:49:37 GMT"),
            None
        );
        assert_eq!(parse_http_date("Wed, 31 Dec 1969 23:59:59 GMT"), None);
        assert_eq!(
            parse_http_date("Sun, 06 Nov 1994 08:49:37 UTC"),
            Some(784_111_777)
        );
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 +0530"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 PST"), None);
        assert_eq!(parse_http_date("Sun, 06 Nov 1994 08:49:37 GMT extra"), None);
        // 06 Nov 1994 was a Sunday; a lying weekday is rejected, as are
        // signed components `i64` parsing alone would accept.
        assert_eq!(parse_http_date("Mon, 06 Nov 1994 08:49:37 GMT"), None);
        assert_eq!(parse_http_date("Sun, +6 Nov 1994 08:49:37 GMT"), None);
    }

    #[test]
    fn multipart_request_has_each_field_and_the_boundary() {
        let request = Request::multipart("https://vtop.example/m", &[("a", "1"), ("_csrf", "c")]);
        let body = String::from_utf8(request.body).unwrap();
        assert_eq!(
            body,
            format!(
                "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"a\"\r\n\r\n1\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"_csrf\"\r\n\r\nc\r\n--{BOUNDARY}--\r\n"
            )
        );
        assert_eq!(
            request.headers[0].1,
            format!("multipart/form-data; boundary={BOUNDARY}")
        );
    }

    #[test]
    fn form_request_encodes_pairs_and_sets_the_type() {
        let request = Request::form(
            "https://vtop.example/vtop/login",
            &[("uname", "a b"), ("x", "1&2")],
        );
        assert_eq!(request.method, Method::Post);
        assert_eq!(request.body, b"uname=a+b&x=1%262");
        assert_eq!(request.headers[0].1, "application/x-www-form-urlencoded");
    }

    #[test]
    fn debug_hides_bodies_and_headers() {
        let request = Request::form("https://vtop.example/login", &[("passwd", "secret")])
            .header("X-CSRF", "token");
        let response = Response {
            status: 302,
            headers: vec![("Set-Cookie".into(), "JSESSIONID=secret".into())],
            url: "https://vtop.example/login".into(),
            body: b"secret".to_vec(),
        };
        let shown = format!("{request:?} {response:?}");
        assert!(
            !shown.contains("secret") && !shown.contains("token"),
            "{shown}"
        );
        // A download's query carries the CSRF token, in both directions.
        let download = Request::get("https://vtop.example/dl?_csrf=secret#frag");
        let answered = Response {
            url: "https://vtop.example/dl?_csrf=secret".into(),
            ..response
        };
        let shown = format!("{download:?} {answered:?}");
        assert!(!shown.contains("secret"), "{shown}");
    }

    #[test]
    fn response_reads_headers_cookies_and_redirects() {
        let response = Response {
            status: 302,
            headers: vec![
                ("set-cookie".into(), "A=1; Path=/".into()),
                ("Location".into(), "/vtop/open/page".into()),
                ("Set-Cookie".into(), "B=2".into()),
            ],
            url: "https://vtop.example/vtop/login".into(),
            body: Vec::new(),
        };
        assert_eq!(response.redirect(), Some("/vtop/open/page"));
        assert_eq!(
            response.set_cookies().collect::<Vec<_>>(),
            ["A=1; Path=/", "B=2"]
        );
        assert_eq!(
            Response {
                status: 200,
                ..response.clone()
            }
            .redirect(),
            None
        );
        // A 304 with a stray Location is not a bounce anywhere.
        assert_eq!(
            Response {
                status: 304,
                ..response
            }
            .redirect(),
            None
        );
    }

    #[test]
    fn urls_split_and_join_like_the_url_crate() {
        assert_eq!(
            url_parts("https://VTOP.example:8443/vtop/content?x=1#f"),
            Some(("https", "vtop.example".to_string(), "/vtop/content"))
        );
        assert_eq!(
            url_parts("http://127.0.0.1:9?a"),
            Some(("http", "127.0.0.1".to_string(), "/"))
        );
        assert_eq!(url_parts("/vtop"), None);
        let base = "https://v.example/vtop/login/x?q=1";
        for (location, joined) in [
            ("/vtop/open", "https://v.example/vtop/open"),
            ("https://o.example/a", "https://o.example/a"),
            ("//o.example/a", "https://o.example/a"),
            ("page?a=b", "https://v.example/vtop/login/page?a=b"),
            ("?z=2", "https://v.example/vtop/login/x?z=2"),
        ] {
            assert_eq!(
                join_url(base, location).as_deref(),
                Some(joined),
                "{location}"
            );
        }
        assert_eq!(join_url("http://h:1", "a").as_deref(), Some("http://h:1/a"));
        // `://` in a query does not make a relative location absolute;
        // fragment-only and empty keep the base path.
        assert_eq!(
            join_url(base, "/x?u=https://o.example/").as_deref(),
            Some("https://v.example/x?u=https://o.example/")
        );
        assert_eq!(
            join_url(base, "#frag").as_deref(),
            Some("https://v.example/vtop/login/x#frag")
        );
        assert_eq!(
            join_url(base, "").as_deref(),
            Some("https://v.example/vtop/login/x")
        );
        assert_eq!(url_parts("https:///vtop"), None);
        assert_eq!(url_parts("1https://v.example/vtop"), None);
        assert_eq!(url_parts("https://v.example:99999/vtop"), None);
        assert_eq!(url_parts("https://v.example:evil/vtop"), None);
        assert_eq!(url_parts("https://[::1/vtop"), None);
        assert_eq!(
            url_parts("https://[::1]:8443/vtop"),
            Some(("https", "::1".to_string(), "/vtop"))
        );
        assert_eq!(url_parts("https://vtop example/vtop"), None);
    }

    #[test]
    fn debug_hides_url_userinfo_and_multipart_cannot_inject_fields() {
        let shown = format!("{:?}", Request::get("https://user:secret@v.example/x?y=1"));
        assert!(
            !shown.contains("secret") && !shown.contains("user"),
            "{shown}"
        );
        let shown = format!("{:?}", Request::get("//user:secret@v.example/x?y=1"));
        assert!(
            !shown.contains("secret") && !shown.contains("user"),
            "{shown}"
        );
        // No scheme, and a session id riding in the path, hide too.
        let shown = format!("{:?}", Request::get("user:secret@v.example/x"));
        assert!(!shown.contains("secret"), "{shown}");
        let shown = format!(
            "{:?}",
            Request::get("https://v.example/vtop/content;jsessionid=secret")
        );
        assert!(!shown.contains("secret"), "{shown}");
        assert!(shown.contains("/vtop/content"), "{shown}");
        // A header built from supplied text cannot inject another header.
        let request = Request::get("https://v.example/x")
            .header("X-Test\r\nInjected: 1", "ok\r\nInjected: 2");
        assert_eq!(request.headers.len(), 1);
        assert!(
            !request.headers[0].0.contains(['\r', '\n', ':', ' '])
                && !request.headers[0].1.contains(['\r', '\n']),
            "{:?}",
            request.headers
        );
        let request = Request::multipart(
            "https://vtop.example/m",
            &[(
                "a\"\\\r\nInjected: 1",
                &format!("x\r\n--{BOUNDARY}\r\n\r\nforged"),
            )],
        );
        let body = String::from_utf8(request.body).unwrap();
        assert_eq!(body.matches(BOUNDARY).count(), 2, "{body}");
        assert!(!body.contains("\r\nInjected"), "{body}");
    }

    #[test]
    fn cookie_pairs_drop_attributes_and_keep_last_value() {
        let pairs = cookie_pairs("JSESSIONID=a; Path=/vtop; SERVERID=x; jsessionid=b; HttpOnly");
        assert_eq!(
            pairs,
            vec![
                ("SERVERID".to_string(), "x".to_string()),
                ("jsessionid".to_string(), "b".to_string()),
            ]
        );
        // Clearing a cookie is an empty value, not no pair at all.
        assert_eq!(
            cookie_pairs("JSESSIONID=; Path=/"),
            vec![("JSESSIONID".to_string(), String::new())]
        );
    }
}
