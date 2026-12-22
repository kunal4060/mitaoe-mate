//! Notice/News parser (dashboard widget; Announcement and Notifications
//! widgets reuse the row shape via `parse_notice_rows`). Recon-verified:
//! entries can carry a "View Attachment" affordance. Mock extraction: see
//! `parsers::mod` docs.

use crate::error::ErpResult;
use crate::parsers::mock_html::{MockRow, PageBudget, mock_rows};
use crate::types::{Notice, NoticeAttachment, NoticesData};

pub const PAGE: &str = "notices";

pub fn parse_notices(html: &str, fetched_at_unix: u64) -> ErpResult<NoticesData> {
    let mut budget = PageBudget::new();
    Ok(NoticesData {
        notices: parse_notice_rows(PAGE, html, "notice", &mut budget)?,
        fetched_at_unix,
    })
}

/// Notice rows of one mock kind (`notice`, `announcement`, `notification`).
pub(crate) fn parse_notice_rows(
    page: &str,
    html: &str,
    kind: &str,
    budget: &mut PageBudget,
) -> ErpResult<Vec<Notice>> {
    let mut notices = Vec::new();
    for row in mock_rows(page, html, kind, budget)? {
        notices.push(parse_notice_row(page, &row)?);
    }
    Ok(notices)
}

fn parse_notice_row(page: &str, row: &MockRow) -> ErpResult<Notice> {
    let attachment = match (
        row.opt_string("attachment-label"),
        // Only a plain public https URL may be retained in the cached
        // payload. A session-discovered href is a session-scoped
        // secret-in-effect (pagespec module docs) whether the ERP
        // prints it relative or absolute, so it is dropped here and
        // the host re-discovers the attachment target through the live
        // session instead of replaying a persisted encrypted href.
        // Private/localhost/IP-literal hosts and dangerous schemes
        // drop the same way; the label survives either way.
        row.opt_string("attachment-url")
            .filter(|url| is_retainable_https_url(url)),
    ) {
        (None, None) => None,
        (label, url) => Some(NoticeAttachment { label, url }),
    };
    Ok(Notice {
        id: row.opt_string("id"),
        title: row.require(page, "title")?.to_string(),
        date: row.opt_string("date"),
        category: row.opt_string("category"),
        body: row.opt_string("body"),
        attachment,
        source: row.opt_string("source"),
        expires_on: row.opt_string("expires"),
    })
}

/// Longest attachment URL worth persisting; anything longer is a
/// token-bearing or broken href, not a plain public link.
const MAX_RETAINABLE_URL_BYTES: usize = 2_048;

/// The MasterSoft ERP domain. Every path under it (any institution's
/// instance, not just [`crate::ERP_HOST`]) is a session-encrypted href
/// discovered per login, so no URL on this domain is ever retainable —
/// making the href absolute does not make it public.
const ERP_DOMAIN: &str = "mastersofterp.in";

/// Host suffixes that name this device, the LAN, or a special-use
/// namespace rather than the public DNS — plus the wildcard-DNS
/// services whose whole purpose is resolving an embedded address
/// (`127.0.0.1.nip.io` is loopback in a public-looking name). A cached
/// URL pointing at one would be replayed by the host's downloader
/// against a private target, so it drops like a session href.
/// (`.invalid` is absent on purpose: it resolves nowhere, and the
/// mock fixtures use it.)
const NON_PUBLIC_SUFFIXES: &[&str] = &[
    "localhost",
    "local",
    "localdomain",
    "internal",
    "intranet",
    "lan",
    "home",
    "corp",
    "private",
    // The whole infrastructure TLD, not only its reverse-DNS and
    // home-network subtrees (`in-addr.arpa`, `ip6.arpa`, `home.arpa`):
    // no `.arpa` name is a public attachment host.
    "arpa",
    "onion",
    "alt",
    // Reserved TLDs that resolve nowhere public (RFC 2606/6761);
    // `.invalid` stays allowed for the mock fixtures, per above.
    "test",
    "example",
    "nip.io",
    "sslip.io",
    "xip.io",
    // Loopback wildcard names: these (and their subdomains) resolve
    // to 127.0.0.1 by design, despite looking like public hosts.
    "localtest.me",
    "lvh.me",
    "traefik.me",
    "vcap.me",
    "lacolhost.com",
    // The cloud metadata name: a public-looking host that resolves
    // to the link-local metadata address, never an attachment host.
    "metadata.google.com",
];

/// True for a plain public https URL — the only attachment target safe
/// to persist in cache. That means: https, no embedded credentials, a
/// public DNS host name (never the ERP/session domain, never
/// localhost/private/special-use, never an IP literal in any spelling),
/// no port other than the https default, no fragment, no
/// session/credential marker in the path or query, and never a
/// payment gateway or pay route (payment is permanently out).
/// Anything else is dropped by the caller, label kept.
fn is_retainable_https_url(url: &str) -> bool {
    if url.len() > MAX_RETAINABLE_URL_BYTES
        || url.chars().any(|c| {
            c.is_whitespace() || c.is_control() || matches!(c, '\\' | '#' | '"' | '<' | '>' | '`')
        })
    {
        return false;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority_end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (Some(authority), Some(path_query)) =
        (rest.get(..authority_end), rest.get(authority_end..))
    else {
        return false;
    };
    // Userinfo is embedded credentials; brackets are an IP literal.
    if authority.is_empty() || authority.contains(['@', '[', ']']) {
        return false;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    // A non-default port aims the cached URL at some other service on
    // the host; a plain public attachment needs none. (A second colon
    // lands in `host` and fails the label check below.)
    if let Some(port) = port
        && (port.is_empty()
            || !port.bytes().all(|b| b.is_ascii_digit())
            || port.parse::<u32>() != Ok(443))
    {
        return false;
    }
    // Host names are case-insensitive and may carry one root dot;
    // normalise both away before checking, so `LOCALHOST.` and
    // `127.0.0.1.` cannot slip past as different strings.
    let host = host.to_ascii_lowercase();
    let host = host.strip_suffix('.').unwrap_or(&host);
    is_public_dns_host(host)
        && !has_credential_marker(path_query)
        && !is_payment_like_url(host, path_query)
}

/// True when `host` + `path_query` names a payment gateway or pay
/// route. Payment is permanently out of the app (fees read-only, no
/// gateway, no hand-off), so a payment link must not persist in the
/// cached notice payload either — downstream openers refuse it, but
/// a cached pay link is one future caller away from a hand-off.
/// Mirrors Kotlin's shared test (`isPaymentLikeHostAndPath` +
/// `isPaymentLikeUrlTail` in ExternalOpen.kt): percent-decoded
/// repeatedly, whole segments for the short words, long gateway
/// names anywhere in the squashed host+path, short ones (hdfc, payu,
/// paytm) only at a segment start/end, and the query tail
/// segment-scanned only, so an opaque token there is not
/// substring-scanned. Dropping only costs the retained URL; the
/// label stays.
fn is_payment_like_url(host: &str, path_query: &str) -> bool {
    const SEGMENTS: &[&str] = &[
        "pay", "payment", "payments", "checkout", "gateway", "upi", "gpay", "stripe", "paypal",
        "adyen", "bharatpe", "mobikwik",
    ];
    const TOKENS: &[&str] = &[
        "onlinepayment",
        "paynow",
        "hdfc",
        "billdesk",
        "razorpay",
        "payu",
        "ccavenue",
        "easebuzz",
        "sabpaisa",
        "eazypay",
        "cashfree",
        "juspay",
        "paytm",
        "phonepe",
        "instamojo",
        "worldline",
        "pinelabs",
        "payment",
        "checkout",
        "googlepay",
        "billpay",
        "paybill",
        "paylink",
        "feepay",
        "payfee",
        "payonline",
        "payfees",
        "proceedtopay",
        "freecharge",
        "sbiepay",
    ];
    let mut decoded = path_query.to_string();
    for _ in 0..3 {
        let next = percent_decode(&decoded);
        if next == decoded {
            break;
        }
        decoded = next;
    }
    let decoded = decoded.to_ascii_lowercase();
    let (path, tail) = match decoded.split_once('?') {
        Some((path, tail)) => (path, tail),
        None => (decoded.as_str(), ""),
    };
    let host_and_path = format!("{host}{path}");
    let segments: Vec<&str> = host_and_path
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments
        .iter()
        .any(|segment| SEGMENTS.contains(segment) || is_pay_compound_segment(segment))
    {
        return true;
    }
    let squashed: String = host_and_path
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    if TOKENS.iter().any(|token| {
        if token.len() >= 6 {
            squashed.contains(token)
        } else {
            segments
                .iter()
                .any(|segment| segment.starts_with(token) || segment.ends_with(token))
        }
    }) {
        return true;
    }
    tail.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .any(|segment| {
            SEGMENTS.contains(&segment)
                || is_pay_compound_segment(segment)
                || TOKENS.contains(&segment)
                || segment.contains("payment")
                || segment.contains("checkout")
                || segment.contains("payonline")
                || segment.contains("payfees")
                || segment.contains("proceedtopay")
                || [
                    "paynow",
                    "payonline",
                    "payfees",
                    "proceedtopay",
                    "makepayment",
                ]
                .iter()
                .any(|prefix| segment.starts_with(prefix))
        })
}

/// A compound segment ending in `pay` (`amazonpay`, `applepay`,
/// `autopay`): the pay-brand/route shape no token list enumerates, and
/// no ordinary word ends that way (`display`/`gateway` end in
/// `lay`/`way`, `company` in `pany`, `payroll` not in `pay` at all).
/// Mirrors Kotlin's `isPayCompoundSegment`, which the opener already
/// refuses — without it a cached `…/amazonpay` notice link persisted
/// here and only failed later at open time.
fn is_pay_compound_segment(segment: &str) -> bool {
    segment.len() > 3 && segment.ends_with("pay")
}

/// True for a syntactically plain, public DNS host name. `host` is
/// already lowercased with any trailing root dot stripped.
fn is_public_dns_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    // A single label (`localhost`, `intranet`, a bare router name) is
    // a local-network name, never a public host.
    if labels.len() < 2
        || labels.iter().any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
    {
        return false;
    }
    // An IP literal in any spelling a URL parser accepts: dotted quad
    // (`127.0.0.1`, public `8.8.8.8` alike — the rule is no IP hosts),
    // short forms (`127.1`), a bare integer (`2130706433`), hex
    // (`0x7f000001`, `0x7f.0.0.1`) and octal-looking (`0177.0.0.1`)
    // parts. All-numeric labels are never a public DNS name, and a
    // numeric final label makes the whole host IP-shaped.
    if labels.iter().all(|label| is_numeric_label(label))
        || labels
            .last()
            .is_some_and(|label| label.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    // An embedded dotted quad under any suffix (`127.0.0.1.example.edu`),
    // not only the known wildcard-DNS services above, and its dash form
    // (`127-0-0-1.example.edu`): both name an address, not a public
    // host, and the Kotlin opener already refuses them — a cached URL
    // it would refuse must not persist either.
    if labels
        .windows(4)
        .any(|quad| quad.iter().all(|label| is_numeric_label(label)))
        || labels.iter().any(|label| {
            let parts: Vec<&str> = label.split('-').collect();
            parts.len() == 4 && parts.iter().all(|part| is_numeric_label(part))
        })
    {
        return false;
    }
    // The ERP itself, and every other MasterSoft instance: paths there
    // are session-encrypted hrefs even when printed absolute.
    if is_host_or_subdomain(host, crate::ERP_HOST) || is_host_or_subdomain(host, ERP_DOMAIN) {
        return false;
    }
    // A `localhost` label anywhere (`localhost.example.edu`) is a name
    // set up to resolve to this device, not a public attachment host.
    !labels.contains(&"localhost")
        && !NON_PUBLIC_SUFFIXES
            .iter()
            .any(|suffix| is_host_or_subdomain(host, suffix))
}

/// True for `host == domain` or a subdomain of it (`a.b.domain`).
fn is_host_or_subdomain(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|prefix| prefix.ends_with('.'))
}

/// A decimal or `0x`-hex label: one part of an IP literal spelling.
fn is_numeric_label(label: &str) -> bool {
    match label.strip_prefix("0x") {
        Some(hex) => !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !label.is_empty() && label.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// True when the path/query nests another URL target: a redirector
/// value a downloader/browser would resolve against a session or
/// private host. That is not only `scheme://…` — a protocol-relative
/// value (`?next=//127.0.0.1/admin`, `%2f%2f…`, `%5c%5c…`) inherits
/// the scheme, and a special scheme needs no slashes at all
/// (`?next=https:127.0.0.1/admin`, `?next=https:/127.0.0.1/…` both
/// resolve to that host). A scheme counts only at a value/segment
/// boundary, so an innocent word carrying one (`metadata:foo`) and a
/// plain relative target (`?next=/notices/exam.pdf`) persist.
fn has_nested_url(decoded: &str, lowered: &str) -> bool {
    if lowered.contains("://") {
        return true;
    }
    for scheme in [
        "https:",
        "http:",
        "javascript:",
        "vbscript:",
        "data:",
        "file:",
    ] {
        let mut rest = lowered;
        while let Some(pos) = rest.find(scheme) {
            let before = rest.get(..pos).and_then(|head| head.chars().last());
            // Leading C0 controls count as a boundary too: URL parsers
            // strip them, so `%0cjavascript:…` resolves like the bare
            // scheme (tab/CR/LF are already removed before this scan).
            // `+` likewise: in a query value it form-decodes to a
            // space, so `?next=+https:127.0.0.1/…` is the bare scheme
            // once the redirector decodes its parameter.
            if before.is_none_or(|c| {
                c <= ' ' || matches!(c, '=' | '?' | '&' | ';' | '/' | '\'' | '"' | '(' | '+')
            }) {
                return true;
            }
            rest = rest.get(pos + scheme.len()..).unwrap_or_default();
        }
    }
    // Protocol-relative (or backslash-spelled) target as a whole
    // pair value, a bare query, or the path itself (`//host/…`).
    // Leading spaces are trimmed by URL parsers, encoded or not.
    decoded.split(['?', '&', ';']).any(|pair| {
        let value = pair
            .split_once('=')
            .map_or(pair, |(_key, value)| value)
            // URL parsers strip leading C0 controls and spaces, encoded
            // or not (`%0c//127.0.0.1` is protocol-relative), and a
            // leading `+` form-decodes to a space in a query value
            // (`?next=+//127.0.0.1` likewise).
            .trim_start_matches(|c: char| c <= ' ' || c == '+');
        // Every slash/backslash pairing: special-scheme URL parsers
        // treat `\` as `/`, so `\/host` (encoded `%5c%2f…`, since a
        // literal backslash already rejects the whole URL) resolves
        // protocol-relative exactly like `//host`.
        value.starts_with("//")
            || value.starts_with("/\\")
            || value.starts_with("\\/")
            || value.starts_with("\\\\")
    })
}

/// True when the path/query carries a session or credential marker, or
/// nests another absolute URL (a redirector to a session/private
/// target). Checked after repeated percent-decoding so `%73ession…`
/// and double-encoded spellings cannot hide the marker. Fail-closed:
/// a public file merely named e.g. `session-timetable.pdf` also drops,
/// which only costs the retained URL — the label stays and the host
/// re-discovers the target through the live session.
fn has_credential_marker(path_query: &str) -> bool {
    let mut decoded = path_query.to_string();
    for _ in 0..3 {
        let next = percent_decode(&decoded);
        if next == decoded {
            break;
        }
        decoded = next;
    }
    // Still encoded after three rounds (`%25252573ession…`): a fourth
    // layer exists that this scan has not seen through, and a server
    // that multi-decodes would. Fail closed and drop the URL rather
    // than decode unboundedly (a 2 KiB href can nest ~1,000 layers);
    // a legitimately quadruple-encoded public name only costs the
    // retained URL, per this function's rule above.
    if percent_decode(&decoded) != decoded {
        return true;
    }
    // URL parsers strip tab/CR/LF anywhere in a URL, so an encoded
    // one must not split a marker or a nested scheme for the scan
    // (`%09//127.0.0.1`, `ht%09tps:…`).
    let decoded: String = decoded
        .chars()
        .filter(|c| !matches!(c, '\t' | '\r' | '\n'))
        .collect();
    let lowered = decoded.to_ascii_lowercase();
    const MARKERS: &[&str] = &[
        "session",
        "phpsessid",
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "signature",
        "api_key",
        "api-key",
        "apikey",
    ];
    if has_nested_url(&decoded, &lowered) || MARKERS.iter().any(|marker| lowered.contains(marker)) {
        return true;
    }
    // Credential keys that are only markers as a whole key component,
    // not as a substring of an innocent word (`monkey=…`, `author/…`
    // persist). They must be scanned wherever a `key=value` pair can
    // hide: the query (`?sid=…`), a later query pair (`?a=1&auth=…`),
    // and — the case a query-only scan misses — matrix parameters in
    // the path (`/x;sid=…`, `/exam.pdf;auth=…`), which servers honour
    // exactly like query pairs. Splitting on every pair delimiter
    // (`?`, `&`, `;`, `/`) covers all three; the key itself is then
    // normalised by [`is_credential_key`] so the spelling variants
    // servers and frameworks accept — camelCase (`authCode`,
    // `otpCode`, `accessCode`), snake/kebab/dot suffixes (`my_auth`,
    // `my-auth`, `my.auth`, `sid.`), and bracketed array keys
    // (`sid[]`, `sid[0]`) — drop exactly like the bare key.
    //
    // `hash` and `code` are credential components outright, not only
    // in a signed combination (`?hash=…&expires=…`): a hash is the
    // signature half of common signed-URL schemes and `code` is the
    // OAuth/magic-link credential name, and neither can be told apart
    // from an innocent checksum/course code by shape alone.
    // Fail-closed, per this function's rule above: dropping a legit
    // public `?hash=`/`?code=` link only costs the retained URL —
    // the label stays and the host re-discovers the target live.
    // `credential`/`passwd` are already caught as substrings above;
    // they are repeated in [`CREDENTIAL_TOKENS`] so that list stands
    // alone if MARKERS changes. The one exact exception is
    // `hash-table` (any separator/camel spelling): a data-structure
    // name, not a signed-URL hash, so it persists like `author` and
    // `monkey`.
    //
    // Bare `pass`, `ticket` (the CAS service-ticket key), `hmac`,
    // `nonce`, `pin` and `md5` are exact components in that list, not
    // MARKERS substrings: `?pass=…`/`;ticket=…`/`/pin/<value>` drop,
    // while innocent words merely containing them — `passage`,
    // `ticketing`, `pinned`, `compass` — persist.
    decoded.split(['?', '&', ';', '/']).any(|pair| {
        pair.split_once('=')
            .is_some_and(|(key, _value)| is_credential_key(key.trim()))
    }) || has_credential_path_segment(&decoded)
}

/// Whole key components that name a credential. Matched per component
/// after [`key_tokens`] normalisation, never as a substring, so
/// `author`, `monkey` and `keyboard` are non-matches while `my_auth`,
/// `authCode` and `sid[]` are matches. Compound spellings that carry
/// no separator or camel boundary to split on (`authcode`,
/// `accesskey`) are recognised by [`is_credential_compound`];
/// `access_key`/`private-key` decompose to the `key` component.
const CREDENTIAL_TOKENS: &[&str] = &[
    "sid",
    "sig",
    "auth",
    "key",
    "jwt",
    "hash",
    "bearer",
    "pwd",
    "otp",
    // `passphrase` carries neither the `password` marker nor the
    // `passcode` token, and a TOTP value is a credential exactly like
    // an OTP value: both persisted in the cached URL before.
    "totp",
    "passphrase",
    "passcode",
    "code",
    "pass",
    "ticket",
    "hmac",
    "nonce",
    "pin",
    "md5",
    "credential",
    "passwd",
    // Anti-forgery and signed-URL components (`?csrf=…`, `;digest=…`,
    // `?mac=…`), the generic encrypted-blob parameter a session href
    // hides behind (`?enc=…`), and the bearer header's own name as a
    // key (`?authorization=…`). Exact components only, so `encoding`,
    // `digestive` and `machine` persist.
    "csrf",
    "xsrf",
    // A cookie value carried in a URL (`?cookie=…`, `/cookie/<value>`)
    // is a session credential by another name; the innocent
    // `cookie-policy` segment still persists (final component
    // `policy`, not a value qualifier).
    "cookie",
    "cookies",
    "digest",
    "mac",
    "enc",
    "encrypted",
    "authorization",
];

/// True when a `key=value` key names a credential under any spelling
/// variant: a credential component anywhere in the normalised key
/// (`my_auth`, `auth_code`, `code_value`, `authCode`, `sid[]`,
/// `sid.`), or a separator-less compound (`authcode`). The exact
/// `hash-table` compound is the benign exception.
fn is_credential_key(key: &str) -> bool {
    let tokens = key_tokens(key);
    if tokens == ["hash", "table"] {
        return false;
    }
    tokens
        .iter()
        .any(|token| CREDENTIAL_TOKENS.contains(&token.as_str()) || is_credential_compound(token))
}

/// True when the path carries a credential as a segment name followed
/// by a non-empty segment: `/jwt/<value>`, `/auth/abc`, `/sid/…`,
/// `/code/…`, `/hash/…`, `/key/…`, `/otp/…`. The value is the next
/// segment, so no `=` ever appears for the pair scan to catch. A
/// credential segment with nothing after it (`/auth`, `/jwt/`,
/// `/sid/?file=…`) carries no value and persists, as do innocent
/// segment names that merely contain a credential substring
/// (`author`, `hash-table`, `monkey`).
fn has_credential_path_segment(decoded: &str) -> bool {
    fn segments_carry_credential(segments: &[&str]) -> bool {
        segments.iter().enumerate().any(|(index, segment)| {
            // Matrix parameters hang off the segment name
            // (`/auth;lang=en/…` is still the `auth` segment); the
            // pairs themselves are caught by the `key=value` scan.
            let name = segment.split(';').next().unwrap_or_default();
            is_credential_segment(name)
                && segments
                    .iter()
                    .skip(index + 1)
                    .any(|following| !following.is_empty())
        })
    }
    // The path itself — a query value after `/auth?next=…` is not a
    // following path segment of the outer URL...
    let (path, query) = match decoded.split_once('?') {
        Some((path, query)) => (path, query),
        None => (decoded, ""),
    };
    if segments_carry_credential(&path.split('/').collect::<Vec<_>>()) {
        return true;
    }
    // ...but a query value that is itself a nested relative target
    // (`?next=/jwt/abc`, `?next=%2Fauth%2Fabc` after decoding) carries
    // the credential segment one level down, where neither the outer
    // path scan nor the `key=value` pair scan (no `=` after `jwt`)
    // sees it. Scan each pair value's segments the same way; innocent
    // nested targets (`?next=/notices/exam.pdf`, `?file=author/bio`)
    // persist under the same segment rules.
    query.split(['&', ';']).any(|pair| {
        let value = pair.split_once('=').map_or(pair, |(_key, value)| value);
        // A nested target may carry its own query (`/jwt/abc?x=1`);
        // only its path part is segments.
        let nested_path = value.split('?').next().unwrap_or_default();
        segments_carry_credential(&nested_path.split('/').collect::<Vec<_>>())
    })
}

/// True when a path segment names a credential. Unlike a query key —
/// where a credential component anywhere signals the value — a
/// segment is a topic name as often as a key, so the credential must
/// be the segment's final component (`auth`, `my_auth`, `authCode`,
/// `sid.`, `sid[]`, `access_key`), a separator-less compound
/// (`authcode`), or a credential component directly qualified by a
/// value word (`code_value`, `auth_id`). That keeps `hash-table`
/// (final component `table`), `author` and `monkey` benign while
/// still dropping every `/jwt/<value>`-shaped href. A trailing
/// numeric component is an index/version, not a qualifier, so
/// `sid[0]` and `auth2` still name the credential.
fn is_credential_segment(name: &str) -> bool {
    let mut tokens = key_tokens(name);
    while tokens
        .last()
        .is_some_and(|token| token.bytes().all(|byte| byte.is_ascii_digit()))
    {
        tokens.pop();
    }
    let Some(last) = tokens.last() else {
        return false;
    };
    if CREDENTIAL_TOKENS.contains(&last.as_str()) || is_credential_compound(last) {
        return true;
    }
    tokens.windows(2).any(|pair| match pair {
        [first, second] => {
            (CREDENTIAL_TOKENS.contains(&first.as_str()) || is_credential_compound(first))
                && (CREDENTIAL_TOKENS.contains(&second.as_str())
                    || VALUE_QUALIFIERS.contains(&second.as_str()))
        }
        _ => false,
    })
}

/// Components that turn a preceding credential component into a
/// value-bearing name (`code_value`, `auth_id`, `otp_verification`)
/// rather than a topic (`hash-table`, `code-review`).
const VALUE_QUALIFIERS: &[&str] = &[
    "value",
    "val",
    "data",
    "string",
    "text",
    "id",
    "type",
    "challenge",
    "verification",
    "verify",
    "login",
    "reset",
];

/// True for a separator-less compound token built from a credential
/// component and a known qualifier, in either order: `authcode`,
/// `otpcode`, `accesscode`, `accesskey`, `privatekey`, `myauth`,
/// `codevalue`, `authid`. The qualifier lists are what keep innocent
/// words that merely start or end with a credential substring —
/// `author`, `keyboard`, `monkey`, `barcode`, `decode`, `hashtag` —
/// benign.
fn is_credential_compound(token: &str) -> bool {
    const PREFIX_QUALIFIERS: &[&str] = &[
        "access",
        "account",
        "api",
        "auth",
        "login",
        "magic",
        "my",
        "otp",
        "pass",
        "private",
        "public",
        "reset",
        "user",
        "verification",
        "verify",
    ];
    CREDENTIAL_TOKENS.iter().any(|credential| {
        // A credential component glued to another credential
        // component (`sidcode`, `keyauth`, `totpcode`, `pincode`)
        // names a credential in either order, exactly like the
        // qualifier compounds; the innocent lookalikes above carry
        // no second credential component to glue to.
        token.strip_suffix(credential).is_some_and(|prefix| {
            PREFIX_QUALIFIERS.contains(&prefix) || CREDENTIAL_TOKENS.contains(&prefix)
        }) || token.strip_prefix(credential).is_some_and(|suffix| {
            VALUE_QUALIFIERS.contains(&suffix) || CREDENTIAL_TOKENS.contains(&suffix)
        })
    })
}

/// Normalises a key or segment name into lowercase components,
/// splitting on every non-alphanumeric separator (snake `_`, kebab
/// `-`, dot `.`, brackets `[]`, …) and on camelCase and
/// letter/digit boundaries (`authCode` → `auth`,`code`; `OTPCode` →
/// `otp`,`code`; `sid[0]` → `sid`,`0`; `auth2` → `auth`,`2`).
/// Innocent words stay whole: `author`, `monkey`, `keyboard`.
/// One rejoin: a trailing `5` after a component ending in `md`
/// (`md5`, `md-5`, `mymd5`) merges back into that component, so the
/// digit boundary cannot hide the `md5` credential component (or a
/// separator-less compound of it) from the exact-token scan.
fn key_tokens(key: &str) -> Vec<String> {
    let chars: Vec<char> = key.chars().collect();
    let mut tokens = Vec::new();
    let mut current = String::new();
    // Previous alphanumeric char of the component being built, if any.
    let mut prev: Option<char> = None;
    for (index, &ch) in chars.iter().enumerate() {
        if !ch.is_alphanumeric() {
            if !current.is_empty() {
                tokens.push(std::mem::take(&mut current));
            }
            prev = None;
            continue;
        }
        if let Some(prev) = prev {
            let next_is_lowercase = chars.get(index + 1).is_some_and(|next| next.is_lowercase());
            let boundary = (prev.is_numeric() != ch.is_numeric())
                || ((prev.is_lowercase() || prev.is_numeric()) && ch.is_uppercase())
                || (prev.is_uppercase() && ch.is_uppercase() && next_is_lowercase);
            if boundary {
                tokens.push(std::mem::take(&mut current));
            }
        }
        current.extend(ch.to_lowercase());
        prev = Some(ch);
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    let mut merged: Vec<String> = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token == "5"
            && let Some(last) = merged.last_mut()
            && last.ends_with("md")
        {
            last.push('5');
        } else {
            merged.push(token);
        }
    }
    merged
}

/// Percent-decodes `%XX` triplets; malformed ones pass through
/// verbatim. Only used to scan for markers, never to rewrite the URL.
fn percent_decode(input: &str) -> String {
    fn hex_value(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(input.len());
    let mut bytes = input.bytes();
    while let Some(byte) = bytes.next() {
        if byte != b'%' {
            out.push(byte);
            continue;
        }
        let (first, second) = (bytes.next(), bytes.next());
        match (first, second) {
            (Some(hi), Some(lo)) => match (hex_value(hi), hex_value(lo)) {
                (Some(hi), Some(lo)) => out.push(hi * 16 + lo),
                _ => out.extend([byte, hi, lo]),
            },
            (Some(hi), None) => out.extend([byte, hi]),
            (None, _) => out.push(byte),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn retained_url(url: &str) -> Option<String> {
        let html = format!(
            "<!-- MOCK FIXTURE --><li data-mock-row=\"notice\" data-title=\"T\" \
             data-attachment-label=\"View Attachment\" data-attachment-url=\"{url}\">"
        );
        let data = parse_notices(&html, 0).expect("notice parses");
        data.notices
            .first()
            .and_then(|notice| notice.attachment.as_ref())
            .and_then(|attachment| attachment.url.clone())
    }

    #[test]
    fn nested_redirect_targets_drop_in_every_spelling() {
        for hostile in [
            // Protocol-relative: inherits https, aims at loopback.
            "https://example.edu/redir?next=//127.0.0.1/admin",
            "https://example.edu/redir?next=%2f%2f127.0.0.1/admin",
            "https://example.edu/redir?next=%5c%5c127.0.0.1/admin",
            "https://example.edu/redir?next=%20//127.0.0.1/admin",
            "https://example.edu/redir?next=%09//127.0.0.1/admin",
            "https://example.edu//127.0.0.1/admin",
            // Backslash-slash pairing and leading C0 controls resolve
            // protocol-relative / as the bare scheme in URL parsers.
            "https://example.edu/redir?next=%5c%2f127.0.0.1/admin",
            "https://example.edu/redir?next=%0c//127.0.0.1/admin",
            "https://example.edu/redir?next=%0cjavascript:alert(1)",
            // `+` form-decodes to a space in a query value, so it
            // prefixes a nested target exactly like `%20` does.
            "https://example.edu/redir?next=+//127.0.0.1/admin",
            "https://example.edu/redir?next=+https:127.0.0.1/admin",
            // Quadruple-encoded marker/nested target: still encoded
            // after the scan's three decode rounds, so it drops
            // fail-closed instead of persisting unseen.
            "https://example.edu/x?%25252573ession=abc123",
            "https://example.edu/redir?next=%2525252f%2525252f127.0.0.1/admin",
            // Special schemes need no slashes to name a host.
            "https://example.edu/redir?next=https:127.0.0.1/admin",
            "https://example.edu/redir?next=https:/127.0.0.1/admin",
            "https://example.edu/redir?next=javascript:alert(1)",
            // Anti-forgery / signed-URL / encrypted-blob keys, in
            // query, matrix and segment positions alike.
            "https://example.edu/x?csrf=abc123",
            "https://example.edu/x?xsrf=abc123",
            "https://example.edu/exam.pdf;digest=abc123",
            "https://example.edu/x?mac=abc123",
            "https://example.edu/x?enc=abc123",
            "https://example.edu/x?authorization=abc123",
            "https://example.edu/csrf/abc123",
            "https://example.edu/enc/abc123",
            // Passphrase/TOTP values, and credential components glued
            // to each other with no separator to split on.
            "https://example.edu/x?passphrase=abc123",
            "https://example.edu/x?totp=123456",
            "https://example.edu/totp/123456",
            "https://example.edu/x?sidcode=abc123",
            "https://example.edu/x?keyauth=abc123",
            "https://example.edu/x?totpcode=123456",
            // Credential segment inside a nested relative target: no
            // `=` follows it for the pair scan, and it is not in the
            // outer path either.
            "https://example.edu/redir?next=/jwt/abc123",
            "https://example.edu/redir?next=%2Fauth%2Fabc123",
            "https://example.edu/redir?next=/sid/abc123?x=1",
            // Embedded address quad (dotted or dash form) under an
            // ordinary suffix, and reserved TLDs.
            "https://127.0.0.1.example.edu/exam.pdf",
            "https://127-0-0-1.example.edu/exam.pdf",
            "https://notices.example.test/exam.pdf",
            "https://notices.example.example/exam.pdf",
        ] {
            assert_eq!(retained_url(hostile), None, "{hostile} must not persist");
        }
        for public in [
            // A relative target, a `//` inside a value, and innocent
            // words carrying a credential/scheme substring persist.
            "https://example.edu/redir?next=/notices/exam.pdf",
            "https://cdn.example.edu/notices/exam.pdf?file=a//b",
            "https://example.edu/author/metadata:foo?encoding=utf8&machine=1",
            // Innocent nested targets and dated subdomains persist:
            // three numeric labels are not an address quad.
            "https://example.edu/redir?next=/author/bio.pdf",
            "https://2026.12.21.example.edu/exam.pdf",
        ] {
            assert_eq!(
                retained_url(public).as_deref(),
                Some(public),
                "{public} persists"
            );
        }
    }

    #[test]
    fn payment_links_never_persist_in_the_notice_cache() {
        for hostile in [
            "https://pay.razorpay.com/plink",
            "https://example.edu/fees/payonline",
            // Pay-compound segments, in path, host and tail alike: the
            // Kotlin opener refuses these, so they must not persist.
            "https://example.edu/amazonpay",
            "https://applepay.example.edu/x.pdf",
            "https://example.edu/redir?next=/autopay",
            // Cookie values in query and segment positions.
            "https://example.edu/x?cookie=abc123",
            "https://example.edu/x?cookies=abc123",
            "https://example.edu/cookie/abc123",
            "https://example.edu/%2570ayment",
            "https://example.edu/redir?next=/payonline",
            "https://example.edu/redir?next=/paynow",
            "https://securepg.hdfcbank.com/session",
            "https://example.edu/upi/collect",
        ] {
            assert_eq!(retained_url(hostile), None, "{hostile} must not persist");
        }
        // Read-only fee information and innocent pay-substring words persist.
        for public in [
            "https://example.edu/notices/fees-details.pdf",
            "https://example.edu/company/payroll-info.pdf",
            "https://example.edu/display/company-info.pdf",
            "https://example.edu/cookie-policy.pdf",
        ] {
            assert_eq!(
                retained_url(public).as_deref(),
                Some(public),
                "{public} persists"
            );
        }
    }
}
