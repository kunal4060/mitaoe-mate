//! Shared shapes and parsing helpers for every public feed.
//!
//! Conventions (same as `erp-proto::types`):
//! - Money is integer paise, never float.
//! - Dates are ISO strings (`YYYY-MM-DD`) once parsed; the verbatim
//!   source text is kept alongside wherever a feed prints it.
//! - Times of day are minutes since midnight (IST) when parseable.
//! - `Option` means "the source did not show it", never "zero".
//! - Parsers never read a clock: `fetched_at_unix` is passed in.
//!
//! ## Line format
//!
//! Until real layouts are captured, every parser reads the same plain
//! text shape a PDF-text/HTML extraction adapter can emit:
//!
//! ```text
//! # comment lines start with '#'
//! Source: <where this came from, as shown on screen>
//! Source-Url: <optional canonical URL>
//! Published: <YYYY-MM-DD the source published it>
//! Academic-Year: <optional, e.g. 2026-27>
//! <pipe-separated data rows, one per line, per-feed columns>
//! ```
//!
//! Header keys are case-insensitive. `Source:` is mandatory for every
//! feed and `Published:` is mandatory wherever the module says so —
//! public-web content without a source + date is refused, not shown
//! (PLAN.md §3b).

use serde::{Deserialize, Serialize};

use crate::error::{PublicError, PublicResult};

/// Where a feed came from and when, shown on screen next to the data.
/// PLAN.md §3b: stale fee/exam/menu data is a correctness hazard, so no
/// public feed renders without this stamp.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceStamp {
    /// Human-readable source, e.g. "MITAOE academic calendar (public web)".
    pub source_label: String,
    /// Canonical URL of the source page/PDF, when published.
    pub source_url: Option<String>,
    /// ISO date (`YYYY-MM-DD`) the source published this data, when the
    /// source prints one. Mandatory for exam timetables and fee/mess
    /// data (enforced by those parsers).
    pub published_on: Option<String>,
    /// When the app fetched it (unix seconds, caller-supplied).
    pub fetched_at_unix: u64,
}

impl SourceStamp {
    /// One-line on-screen stamp, e.g.
    /// `Source: MITAOE academic calendar · Published 2026-07-01`.
    pub fn display_line(&self) -> String {
        // A deserialised/hand-built stamp never passed the parser's
        // label guard: sanitise and bound the label here too, or a
        // corrupt copy could print a bidi/newline-spoofed provenance
        // line (the one field whose job is provenance). A published
        // date that is not an exact ISO date is omitted rather than
        // printed as a stamp the parser would have refused.
        let mut label: String = self
            .source_label
            .chars()
            .take(256)
            .map(|c| {
                if c.is_control()
                    || matches!(
                        c,
                        '\u{061c}'
                            | '\u{180e}'
                            | '\u{200b}'..='\u{200f}'
                            | '\u{2028}'
                            | '\u{2029}'
                            | '\u{202a}'..='\u{202e}'
                            | '\u{2060}'..='\u{2064}'
                            | '\u{2066}'..='\u{2069}'
                            | '\u{feff}'
                    )
                {
                    '\u{fffd}'
                } else {
                    c
                }
            })
            .collect();
        if self.source_label.chars().nth(256).is_some() {
            label.push('…');
        }
        match self
            .published_on
            .as_deref()
            .filter(|date| is_iso_date(date) && date.trim() == *date)
        {
            Some(date) => format!("Source: {label} · Published {date}"),
            None => format!("Source: {label}"),
        }
    }
}

/// Weekday as printed by calendars/mess menus. `Other` keeps an
/// unrecognised label verbatim instead of guessing.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
    Other(String),
}

impl Weekday {
    pub fn parse(raw: &str) -> Self {
        // Case-insensitive compare without lower-casing a copy: the
        // label is feed-controlled and may be far longer than a weekday.
        let text = raw.trim();
        for (names, day) in [
            (&["mon", "monday"][..], Weekday::Mon),
            (&["tue", "tues", "tuesday"][..], Weekday::Tue),
            (&["wed", "wednesday"][..], Weekday::Wed),
            (&["thu", "thur", "thurs", "thursday"][..], Weekday::Thu),
            (&["fri", "friday"][..], Weekday::Fri),
            (&["sat", "saturday"][..], Weekday::Sat),
            (&["sun", "sunday"][..], Weekday::Sun),
        ] {
            if names.iter().any(|name| text.eq_ignore_ascii_case(name)) {
                return day;
            }
        }
        Weekday::Other(text.to_string())
    }

    pub fn label(&self) -> &str {
        match self {
            Weekday::Mon => "Monday",
            Weekday::Tue => "Tuesday",
            Weekday::Wed => "Wednesday",
            Weekday::Thu => "Thursday",
            Weekday::Fri => "Friday",
            Weekday::Sat => "Saturday",
            Weekday::Sun => "Sunday",
            Weekday::Other(label) => label,
        }
    }
}

// ---------------------------------------------------------------------------
// Dates
// ---------------------------------------------------------------------------

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> Option<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Some(31),
        4 | 6 | 9 | 11 => Some(30),
        2 => Some(if is_leap_year(year) { 29 } else { 28 }),
        _ => None,
    }
}

/// Validates `(year, month, day)` as a real calendar date and renders it
/// ISO. `None` for impossible dates (31 Feb, month 13, …) — a parser must
/// fail loudly on those, never clamp them into a plausible wrong date.
pub fn iso_date(year: i32, month: u32, day: u32) -> Option<String> {
    if !(1900..=2200).contains(&year) {
        return None;
    }
    let max_day = days_in_month(year, month)?;
    if day == 0 || day > max_day {
        return None;
    }
    Some(format!("{year:04}-{month:02}-{day:02}"))
}

/// True when `raw` is a valid ISO date (`YYYY-MM-DD`).
pub fn is_iso_date(raw: &str) -> bool {
    parse_flexible_date(raw).is_some_and(|iso| iso == raw.trim())
}

fn month_from_name(raw: &str) -> Option<u32> {
    // `5 Oct. 2026` / `Oct. 5, 2026`: one abbreviation period is
    // print punctuation, not part of the month name.
    let text = raw.trim();
    let text = text.strip_suffix('.').unwrap_or(text);
    [
        (&["jan", "january"][..], 1),
        (&["feb", "february"][..], 2),
        (&["mar", "march"][..], 3),
        (&["apr", "april"][..], 4),
        (&["may"][..], 5),
        (&["jun", "june"][..], 6),
        (&["jul", "july"][..], 7),
        (&["aug", "august"][..], 8),
        (&["sep", "sept", "september"][..], 9),
        (&["oct", "october"][..], 10),
        (&["nov", "november"][..], 11),
        (&["dec", "december"][..], 12),
    ]
    .into_iter()
    .find(|(names, _)| names.iter().any(|name| text.eq_ignore_ascii_case(name)))
    .map(|(_, month)| month)
}

/// Parses a printed date into ISO. Accepted shapes (the ones Indian
/// college PDFs/calendars actually print): `YYYY-MM-DD`, `DD/MM/YYYY`,
/// `DD-MM-YYYY`, `5 Oct 2026`, `05-Oct-2026`, `Oct 5, 2026`.
/// Day-first for numeric forms, always — never US month-first guessing.
/// Returns `None` for anything else or an impossible date.
pub fn parse_flexible_date(raw: &str) -> Option<String> {
    let text = raw.trim().trim_end_matches(',');
    // A printed date is short. Refusing long input up front keeps the
    // splits below from materialising a vector per separator in a
    // hostile cell (e.g. megabytes of '-').
    if text.is_empty() || text.len() > 64 {
        return None;
    }
    // Numeric: split on '-' or '/'. Printed shape only, as
    // `parse_time_of_day` already requires: a bare integer parse
    // accepted `02026-10-05`, `2026-010-05` and (via the named
    // path below) `+5 Oct 2026` / `5 Oct +2026`, quietly inventing
    // a date shape the source never printed. The year field is
    // exactly four digits; day/month fields are one or two.
    let numeric: Vec<&str> = text.split(['-', '/']).map(str::trim).collect();
    if numeric.len() == 3
        && numeric
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        let first = numeric.first()?;
        let second = numeric.get(1)?;
        let third = numeric.get(2)?;
        let short = |field: &str| (1..=2).contains(&field.len());
        // YYYY-MM-DD when the first field is a year, else DD-MM-YYYY.
        return if first.len() == 4 && short(second) && short(third) {
            iso_date(
                first.parse().ok()?,
                second.parse().ok()?,
                third.parse().ok()?,
            )
        } else if short(first) && short(second) && third.len() == 4 {
            iso_date(
                third.parse().ok()?,
                second.parse().ok()?,
                first.parse().ok()?,
            )
        } else {
            None
        };
    }
    // Named month: "5 Oct 2026", "05-Oct-2026", "Oct 5, 2026".
    let cleaned = text.replace([',', '-'], " ");
    let parts: Vec<&str> = cleaned.split_whitespace().collect();
    if parts.len() != 3 {
        return None;
    }
    let first = parts.first()?;
    let second = parts.get(1)?;
    let third = parts.get(2)?;
    if third.len() != 4 || !third.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let year: i32 = third.parse().ok()?;
    let printed_day = |field: &str| -> Option<u32> {
        ((1..=2).contains(&field.len()) && field.chars().all(|c| c.is_ascii_digit()))
            .then(|| field.parse().ok())
            .flatten()
    };
    if let (Some(day), Some(month)) = (printed_day(first), month_from_name(second)) {
        return iso_date(year, month, day);
    }
    if let (Some(month), Some(day)) = (month_from_name(first), printed_day(second)) {
        return iso_date(year, month, day);
    }
    None
}

/// Start year of an academic-year label (`2026-27` / `2026-2027` /
/// `2026–27` → 2026). `None` when the label carries no 4-digit year.
pub fn academic_year_start(label: &str) -> Option<i32> {
    if label.trim().len() > 16 {
        return None;
    }
    // Exact shapes only: `2026`, `2026-27`, `2026-2027` (en/em-dash
    // allowed, as are the spaces PDF extraction prints around the
    // dash: `2026 - 27`), with the second year the start year + 1.
    // `2026abc` or `2026-99` must not pass a currency guard.
    let text = label.trim().replace(['\u{2013}', '\u{2014}'], "-");
    let (start_raw, end_raw) = match text.split_once('-') {
        Some((start, end)) => (start.trim(), Some(end.trim())),
        None => (text.as_str(), None),
    };
    if start_raw.len() != 4 || !start_raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start: i32 = start_raw.parse().ok()?;
    if !(1900..=2200).contains(&start) {
        return None;
    }
    match end_raw {
        None => Some(start),
        Some(end) if end.len() == 2 && end.chars().all(|c| c.is_ascii_digit()) => {
            (end.parse::<i32>().ok()? == (start + 1) % 100).then_some(start)
        }
        Some(end) if end.len() == 4 && end.chars().all(|c| c.is_ascii_digit()) => {
            (end.parse::<i32>().ok()? == start + 1).then_some(start)
        }
        Some(_) => None,
    }
}

/// True when `host` + `path` (or the query/fragment `tail`) names a payment
/// gateway or pay route. Payment is permanently out of the app (fees
/// read-only, no gateway, no hand-off), so a payment URL must not survive
/// a retained feed URL either — the Kotlin opener refuses it, but a
/// stored pay link (source stamp, scholarships link-out, study/club/job/
/// contact link) is one future caller away from a hand-off. Mirrors Kotlin's `isPaymentLikeHostAndPath` + `isPaymentLikeUrlTail`:
/// percent-decoded (bounded), segment-exact short words, long gateway names
/// anywhere in the squashed host+path, short ones only at a segment
/// start/end, and the tail segment-scanned only so an opaque token there
/// does not trip it.
fn is_payment_like_url(host: &str, path: &str, tail: &str) -> bool {
    fn percent_decoded(text: &str) -> String {
        fn once(text: &str) -> String {
            let bytes = text.as_bytes();
            let mut out = String::with_capacity(text.len());
            let mut i = 0;
            while i < bytes.len() {
                // `get`, never indexing: this crate denies
                // `clippy::indexing_slicing` / `string_slice`
                // outside tests, and the bounds proof above does
                // not exempt a site from that lint.
                let hex = match (bytes.get(i), bytes.get(i + 1), bytes.get(i + 2)) {
                    (Some(b'%'), Some(&hi), Some(&lo)) => {
                        let digit = |byte: u8| (byte as char).to_digit(16);
                        match (digit(hi), digit(lo)) {
                            (Some(hi), Some(lo)) => u8::try_from(hi * 16 + lo).ok(),
                            _ => None,
                        }
                    }
                    _ => None,
                }
                .filter(|byte| (0x20..=0x7e).contains(byte));
                match hex {
                    Some(byte) => {
                        out.push(byte as char);
                        i += 3;
                    }
                    None => {
                        let ch = text
                            .get(i..)
                            .and_then(|rest| rest.chars().next())
                            .unwrap_or_default();
                        out.push(ch);
                        i += ch.len_utf8().max(1);
                    }
                }
            }
            out
        }
        let mut current = text.to_owned();
        for _ in 0..3 {
            let next = once(&current);
            if next == current {
                break;
            }
            current = next;
        }
        current
    }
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
    let host_and_path = format!("{host}{}", percent_decoded(path)).to_ascii_lowercase();
    let segments: Vec<&str> = host_and_path
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    // A compound segment ending in "pay" (`amazonpay`, `autopay`,
    // `jiopay`) is the pay-brand/route shape no token list can
    // enumerate — Kotlin's `isPayCompoundSegment`, which this
    // mirror was missing, so `/amazonpay` persisted as a "safe"
    // stored link the opener would have refused. No ordinary word
    // ends that way (`display`/`gateway` end in lay/way, `company`
    // in pany, `payroll` not in pay at all).
    let pay_compound = |segment: &str| segment.len() > 3 && segment.ends_with("pay");
    if segments
        .iter()
        .any(|segment| SEGMENTS.contains(segment) || pay_compound(segment))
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
    let decoded_tail = percent_decoded(tail).to_ascii_lowercase();
    decoded_tail
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .any(|segment| {
            SEGMENTS.contains(&segment)
                || pay_compound(segment)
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

/// True for a well-formed https URL with a real host: no whitespace or
/// control characters, no embedded credentials, host contains a dot or
/// is a plain hostname label. Prefix-only checks let `https://`,
/// `https://user:pw@host` and `https://exa mple` through.
pub fn is_safe_https_url(url: &str) -> bool {
    // Stored, rendered and opened later: cap the length a feed can
    // make the app carry around as a "link".
    if url.len() > 2048 {
        return false;
    }
    // Characters no well-formed URL carries unescaped. Quotes/angle
    // brackets in particular must not ride into a rendered `href`
    // just because the authority happened to parse. Bidi/format
    // characters are not `is_control`, but in a displayed URL they
    // can visually reorder or hide parts of the real destination —
    // the same spoof the source-label stamp already refuses.
    if url.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '\\' | '"' | '<' | '>' | '^' | '`' | '{' | '|' | '}')
            || matches!(
                c,
                '\u{061c}'
                    | '\u{180e}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{feff}'
            )
    }) {
        return false;
    }
    // Scheme is case-insensitive; anything else (`http:`, `javascript:`,
    // protocol-relative `//host`) is refused.
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !scheme.eq_ignore_ascii_case("https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    // Optional port must be a real port: `host:abc`, `host:`, `host:0`
    // and `host:99999` are not URLs a browser would open as printed.
    let host = match authority.split_once(':') {
        Some((host, port)) => {
            if port.is_empty()
                || !port.chars().all(|c| c.is_ascii_digit())
                || port.parse::<u32>().map_or(true, |p| p == 0 || p > 65_535)
            {
                return false;
            }
            host
        }
        None => authority,
    };
    // Percent-encoding must be real hex (`%zz`, a trailing `%`):
    // a browser would open a different URL than the one printed.
    let bytes = url.as_bytes();
    if bytes.iter().enumerate().any(|(index, byte)| {
        *byte == b'%'
            && !matches!(
                (bytes.get(index + 1), bytes.get(index + 2)),
                (Some(a), Some(b)) if a.is_ascii_hexdigit() && b.is_ascii_hexdigit()
            )
    }) {
        return false;
    }
    // A numeric/hex host is an IPv4 address in one of the shapes a
    // WHATWG URL parser reads, not a hostname: `999.999.999.999`
    // and `123.456` pass plain-label checks but no browser
    // resolves them as printed, and `0177.0.0.1` (octal),
    // `0x7f.0.0.1` / `0x7f000001` (hex) resolve to loopback while
    // reading as ordinary labels. Only a plain dotted quad with
    // no leading-zero octets is an address here, and never a
    // loopback/unspecified/link-local/documentation/multicast/
    // reserved one: a public feed's stored link has no business
    // pointing at the student's own device or network segment.
    // (RFC1918 private addresses stay allowed for now — the
    // contacts OPAC link-out may be a campus address; see the
    // shard report's decision flag.)
    let labels: Vec<&str> = host.split('.').collect();
    let numeric = |label: &str| !label.is_empty() && label.chars().all(|c| c.is_ascii_digit());
    let numeric_or_hex = |label: &str| {
        numeric(label)
            || label
                .strip_prefix("0x")
                .or_else(|| label.strip_prefix("0X"))
                .is_some_and(|hex| !hex.is_empty() && hex.chars().all(|c| c.is_ascii_hexdigit()))
    };
    let host_lower = host.to_ascii_lowercase();
    if host_lower == "localhost" || host_lower.ends_with(".localhost") {
        return false;
    }
    // Loopback wildcard names resolve to 127.0.0.1 by design
    // (`lvh.me`, `localtest.me`, `traefik.me` and any subdomain):
    // the erp-proto attachment guard already refuses them, and a
    // public feed's stored link has no business pointing at the
    // student's own device under a public-looking name.
    if ["lvh.me", "localtest.me", "traefik.me"]
        .iter()
        .any(|domain| host_lower == *domain || host_lower.ends_with(&format!(".{domain}")))
    {
        return false;
    }
    if labels.iter().all(|label| numeric_or_hex(label)) {
        let octets: Option<Vec<u32>> = (labels.len() == 4)
            .then(|| {
                labels
                    .iter()
                    .map(|label| {
                        // Decimal only, no leading zeros: `0177`
                        // is octal 127 to a browser, not 177.
                        if !numeric(label) || (label.len() > 1 && label.starts_with('0')) {
                            return None;
                        }
                        label.parse::<u32>().ok().filter(|octet| *octet <= 255)
                    })
                    .collect()
            })
            .flatten();
        let Some(octets) = octets else {
            return false;
        };
        let (a, b, c) = (
            octets.first().copied().unwrap_or_default(),
            octets.get(1).copied().unwrap_or_default(),
            octets.get(2).copied().unwrap_or_default(),
        );
        if a == 0
            || a == 127
            || (a == 169 && b == 254)
            || (a == 192 && b == 0 && (c == 0 || c == 2))
            || (a == 198 && b == 51 && c == 100)
            || (a == 203 && b == 0 && c == 113)
            || (a == 198 && (b == 18 || b == 19))
            || a >= 224
        {
            return false;
        }
    } else if labels.last().is_some_and(|label| numeric_or_hex(label))
        // A numeric/hex TLD makes a browser try (and fail) an IPv4
        // parse; an embedded dotted quad under a wildcard-DNS
        // suffix (`127.0.0.1.nip.io`, `127-0-0-1.sslip.io`)
        // resolves to that address, not to a public site — the
        // same shapes Kotlin's `isPublicDnsHost` refuses.
        || labels
            .windows(4)
            .any(|quad| quad.iter().all(|label| numeric_or_hex(label)))
        || labels.iter().any(|label| {
            let parts: Vec<&str> = label.split('-').collect();
            parts.len() == 4 && parts.iter().all(|part| numeric_or_hex(part))
        })
    {
        return false;
    }
    // Every label a plain hostname label: no empty labels (`a..b`), no
    // label starting/ending with a hyphen. And never payment-like (see
    // `is_payment_like_url`): a feed URL is stored and opened later, so a
    // gateway/pay route must not persist as a "safe" link.
    let tail = rest.get(authority.len()..).unwrap_or_default();
    let path = tail.split(['?', '#']).next().unwrap_or_default();
    !host.is_empty()
        && host.len() <= 253
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && !is_payment_like_url(host, path, tail.strip_prefix(path).unwrap_or(tail))
}

/// `HH:MM` (24h) or `H:MM AM/PM` to minutes since midnight.
pub fn parse_time_of_day(raw: &str) -> Option<u16> {
    if raw.trim().len() > 32 {
        return None;
    }
    let text = raw.trim().to_ascii_uppercase();
    let (body, meridiem) = if let Some(stripped) = text.strip_suffix("AM") {
        (stripped.trim(), Some(false))
    } else if let Some(stripped) = text.strip_suffix("PM") {
        (stripped.trim(), Some(true))
    } else {
        (text.as_str(), None)
    };
    let (hours_raw, mins_raw) = body.split_once(':')?;
    let (hours_raw, mins_raw) = (hours_raw.trim(), mins_raw.trim());
    // Printed shape only (`H:MM`/`HH:MM`): a bare integer parse also
    // accepted `+10:00`, `010:00` and `10:005` (minutes `005` = 5),
    // quietly inventing a time the source never printed.
    if !(1..=2).contains(&hours_raw.len())
        || !hours_raw.chars().all(|c| c.is_ascii_digit())
        || mins_raw.len() != 2
        || !mins_raw.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let mut hours: u16 = hours_raw.parse().ok()?;
    let mins: u16 = mins_raw.parse().ok()?;
    if mins > 59 {
        return None;
    }
    match meridiem {
        Some(is_pm) => {
            if hours == 0 || hours > 12 {
                return None;
            }
            if is_pm && hours != 12 {
                hours += 12;
            }
            if !is_pm && hours == 12 {
                hours = 0;
            }
        }
        None => {
            if hours > 23 {
                return None;
            }
        }
    }
    Some(hours * 60 + mins)
}

/// Derives `(start, end)` minutes from a printed range like
/// `10:00-12:00`, `10:00 AM – 12:00 PM` or `10:00 to 12:00`.
/// `(None, None)` when either end is unparseable — the verbatim label is
/// always kept by the caller.
pub fn parse_time_range(label: &str) -> (Option<u16>, Option<u16>) {
    if label.trim().len() > 64 {
        return (None, None);
    }
    // En/em dash and the U+2212 minus PDF extraction emits are range
    // separators like the hyphen (the salary parser already reads
    // U+2212 that way); NBSP/tab around `to` is extraction whitespace,
    // not part of either time.
    let normalised = label
        .replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-")
        .replace(['\u{a0}', '\t'], " ");
    // `to` separator in any case, as the exam parser already accepts
    // (`10:00 AM TO 12:00 PM`); ASCII lower-casing keeps byte offsets
    // aligned with `normalised`.
    let parts: Vec<&str> = match normalised.to_ascii_lowercase().find(" to ") {
        Some(index) => match (
            normalised.get(..index),
            normalised.get(index + " to ".len()..),
        ) {
            (Some(start), Some(end)) => vec![start, end],
            _ => return (None, None),
        },
        None => normalised.splitn(2, '-').collect(),
    };
    if parts.len() != 2 {
        return (None, None);
    }
    // Both ends or neither, per the contract above: a half-parsed
    // range (`10:00-banana` → `(Some(600), None)`) reads as a real
    // start time with a merely missing end.
    let (Some(mut start), Some(mut end)) = (
        parts.first().and_then(|p| parse_time_of_day(p)),
        parts.get(1).and_then(|p| parse_time_of_day(p)),
    ) else {
        return (None, None);
    };
    // Shared-meridiem print (`1:00-3:00 PM`, `11:00 AM-1:00`): the
    // unmarked end inherits the marked end's meridiem, flipping half
    // a day when that would put it on the wrong side of the marked
    // end (the noon crossing). Reading the unmarked end as plain
    // 24-hour turned `1:00-3:00 PM` into 01:00-15:00. A 24-hour end
    // (`13:00`) never inherits. Same rule `parse_exam_time_range`
    // applies; it lived only there, so every other caller of this
    // shared parser got the wrong minutes.
    let meridiem = |raw: &str| {
        let text = raw.trim().to_ascii_uppercase();
        if text.ends_with("PM") {
            Some(true)
        } else if text.ends_with("AM") {
            Some(false)
        } else {
            None
        }
    };
    let unmarked_12h = |raw: &str| {
        raw.trim()
            .split(':')
            .next()
            .and_then(|hour| hour.trim().parse::<u16>().ok())
            .is_some_and(|hour| (1..=12).contains(&hour))
    };
    let with_meridiem = |minutes: u16, is_pm: bool| minutes % 720 + if is_pm { 720 } else { 0 };
    let flip = |minutes: u16| {
        if minutes >= 720 {
            minutes - 720
        } else {
            minutes + 720
        }
    };
    match (parts.first(), parts.get(1)) {
        (Some(start_raw), Some(end_raw)) => match (meridiem(start_raw), meridiem(end_raw)) {
            (None, Some(is_pm)) if unmarked_12h(start_raw) => {
                start = with_meridiem(start, is_pm);
                if start >= end {
                    start = flip(start);
                }
            }
            (Some(is_pm), None) if unmarked_12h(end_raw) => {
                end = with_meridiem(end, is_pm);
                if end <= start {
                    end = flip(end);
                }
            }
            _ => {}
        },
        _ => return (None, None),
    }
    (Some(start), Some(end))
}

// ---------------------------------------------------------------------------
// Money (integer paise)
// ---------------------------------------------------------------------------

/// Parses a printed rupee amount into paise: `₹2,12,737`, `Rs. 212737`,
/// `212737.50`, `INR 1,000`. Indian or western comma grouping both
/// accepted in the integer part. A fractional comma (`6,5`, `100.5,5`)
/// is not grouping and is rejected, never stripped into a larger
/// amount. `None` for anything that is not a plain non-negative amount.
pub fn parse_rupees_to_paise(raw: &str) -> Option<i64> {
    if raw.trim().len() > 64 {
        return None;
    }
    let mut text = raw.trim().to_string();
    // Currency prefixes match in any case: a fee structure printing
    // `RS. 2,12,737` or `Inr 500` is the same amount, and refusing
    // it refused the whole feed. Longest first (`rs.` before `rs`).
    for prefix in ["₹", "rs.", "rs", "inr"] {
        if text
            .get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
        {
            text = text
                .get(prefix.len()..)
                .unwrap_or_default()
                .trim()
                .to_string();
            break;
        }
    }
    // Internal spaces are not grouping (`1 000` is two numbers, not an
    // amount), and commas must form a real Indian or western grouping:
    // `1,,0,0` silently becoming 100 is how a drifted cell turns into
    // a plausible wrong fee.
    if text.chars().any(char::is_whitespace) {
        return None;
    }
    let integer_part = text.split('.').next().unwrap_or_default();
    if integer_part.contains(',') && !valid_comma_grouping(integer_part) {
        return None;
    }
    // Grouping commas live in the integer part only: a comma after the
    // decimal point (`100.5,5`) must not be stripped into `100.55`.
    if text
        .split_once('.')
        .is_some_and(|(_, fraction)| fraction.contains(','))
    {
        return None;
    }
    let text = text.replace(',', "");
    if text.is_empty() || text.starts_with('-') || text.starts_with('+') {
        return None;
    }
    let (rupees_raw, paise_raw) = match text.split_once('.') {
        // A printed decimal point needs digits after it: `500.` is a
        // malformed print, not ₹500 — the same rule the fee
        // concession percent parser already applies to `50.`.
        Some((r, p)) if !p.is_empty() => (r, p),
        Some(_) => return None,
        None => (text.as_str(), ""),
    };
    if rupees_raw.is_empty() || !rupees_raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if paise_raw.len() > 2 || !paise_raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let rupees: i64 = rupees_raw.parse().ok()?;
    let paise: i64 = match paise_raw.len() {
        0 => 0,
        1 => paise_raw.parse::<i64>().ok()? * 10,
        _ => paise_raw.parse().ok()?,
    };
    rupees.checked_mul(100)?.checked_add(paise)
}

/// True for Indian (`2,12,737`) or western (`212,737`) comma grouping.
pub(crate) fn valid_comma_grouping(text: &str) -> bool {
    if text.len() > 64 {
        return false;
    }
    let groups: Vec<&str> = text.split(',').collect();
    if groups
        .iter()
        .any(|g| g.is_empty() || !g.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let western =
        groups.first().is_some_and(|g| g.len() <= 3) && groups.iter().skip(1).all(|g| g.len() == 3);
    let indian = groups.last().is_some_and(|g| g.len() == 3)
        && groups.first().is_some_and(|g| g.len() <= 2)
        && groups
            .iter()
            .skip(1)
            .take(groups.len().saturating_sub(2))
            .all(|g| g.len() == 2);
    western || indian
}

/// Renders paise the Indian way: `21273700` → `₹2,12,737`,
/// `100050` → `₹1,000.50`. Negative amounts get a leading `-`.
pub fn format_inr(paise: i64) -> String {
    let sign = if paise < 0 { "-" } else { "" };
    let abs = paise.unsigned_abs();
    let rupees = abs / 100;
    let remainder = abs % 100;
    let digits = rupees.to_string();
    let grouped = group_indian(&digits);
    if remainder == 0 {
        format!("{sign}₹{grouped}")
    } else {
        format!("{sign}₹{grouped}.{remainder:02}")
    }
}

/// Indian digit grouping: last three digits, then pairs
/// (`212737` → `2,12,737`).
fn group_indian(digits: &str) -> String {
    let len = digits.len();
    if len <= 3 {
        return digits.to_string();
    }
    let head_len = len - 3;
    let head = digits.get(..head_len).unwrap_or_default();
    let tail = digits.get(head_len..).unwrap_or_default();
    let mut groups: Vec<String> = Vec::new();
    let mut rest = head;
    while rest.len() > 2 {
        let split = rest.len() - 2;
        groups.push(rest.get(split..).unwrap_or_default().to_string());
        rest = rest.get(..split).unwrap_or_default();
    }
    if !rest.is_empty() {
        groups.push(rest.to_string());
    }
    groups.reverse();
    groups.push(tail.to_string());
    groups.join(",")
}

// ---------------------------------------------------------------------------
// Line-format helpers (see module docs)
// ---------------------------------------------------------------------------

/// Header lines of a feed body: `Key: value` pairs before the first data
/// row. Keys are stored lower-cased; comments (`#…`) and blank lines are
/// skipped everywhere.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Headers {
    entries: Vec<(String, String)>,
}

impl Headers {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }

    /// Keys printed more than once (first value would silently win).
    /// Sorted scan, not pairwise: header count is feed-controlled, so
    /// this must stay O(n log n) even if the header cap ever rises.
    pub fn duplicate_keys(&self) -> Vec<&str> {
        let mut keys: Vec<&str> = self.entries.iter().map(|(k, _)| k.as_str()).collect();
        keys.sort_unstable();
        let mut duplicates: Vec<&str> = Vec::new();
        for pair in keys.windows(2) {
            if let [a, b] = pair
                && a == b
                && duplicates.last() != Some(a)
            {
                duplicates.push(*a);
            }
        }
        duplicates
    }

    pub fn require(&self, feed: &str, key: &str) -> PublicResult<&str> {
        self.get(key)
            .ok_or_else(|| PublicError::missing_stamp(feed, format!("missing `{key}:` header")))
    }
}

/// Largest feed body a parser will split. Public pages/PDF text are
/// far smaller; a hostile/broken source must not force unbounded
/// allocation in row/cell vectors. The fetching transport must apply
/// the same cap *while streaming* (abort past the cap), not buffer an
/// unbounded body and hand it here.
pub const MAX_FEED_BYTES: usize = 4 * 1024 * 1024;
/// Largest source document (public PDF/page) the fetching adapter may
/// buffer before text extraction, under the same streaming-abort
/// rule. The extracted text then still has to fit [`MAX_FEED_BYTES`].
pub const MAX_FEED_SOURCE_BYTES: usize = 16 * 1024 * 1024;
/// Most data rows one feed may carry.
pub const MAX_FEED_ROWS: usize = 10_000;
/// Most header lines one feed may carry (a feed prints a handful).
pub const MAX_FEED_HEADERS: usize = 64;
/// Most pipe-separated cells in one row (feeds print at most 6).
pub const MAX_FEED_CELLS_PER_ROW: usize = 16;
/// Longest single cell / header value, in bytes. Bounds what one
/// field can make the app store and render; real descriptions and
/// menu paragraphs are far shorter.
pub const MAX_FEED_CELL_BYTES: usize = 8 * 1024;

/// Splits a feed body into headers and data rows. A line is a header when
/// it matches `Key: value` with a known-shape key (letters, `-`, spaces)
/// and appears before any data row; every other non-comment line is a
/// data row. Row columns are pipe-separated and trimmed; a trailing
/// empty column is kept as `""` so column counts stay honest.
///
/// Every cap above is enforced *during* the scan, before the
/// allocation it bounds: checking the row count after splitting would
/// already have materialised millions of row/cell `String`s from a
/// 4 MiB body of `a\n` or `||||…` lines.
pub fn split_feed(feed: &str, text: &str) -> PublicResult<(Headers, Vec<Vec<String>>)> {
    check_feed_size(feed, text)?;
    // A UTF-8 BOM from the extraction adapter is not part of the
    // first header key: left in, `\u{feff}Source:` failed the header
    // shape, became a data row, and the whole feed was refused as
    // unstamped.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut headers = Headers::default();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        // Bidi-override/isolate and control characters in a header
        // value or cell can visually reorder or hide parts of the
        // rendered text (a course/club/job name, a credit note) —
        // the same spoof the source-label and URL guards refuse,
        // applied to every field that reaches the screen. Tab
        // stays (extraction whitespace), as do the joiners
        // Devanagari/emoji text needs (`\u{200c}`/`\u{200d}`).
        // Zero-width space, the bidi marks and the word joiner /
        // invisible operators are refused too: the source-label and
        // URL guards already refuse them, and left in a cell they
        // hide or reorder rendered text the same way.
        if line.chars().any(|c| {
            (c.is_control() && c != '\t')
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{180e}'
                        | '\u{200b}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{2028}'
                        | '\u{2029}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
        }) {
            return Err(PublicError::layout(
                feed,
                "feed line carries bidi/control characters — refusing to render it".to_string(),
            ));
        }
        if rows.is_empty()
            && let Some((key, value)) = split_header(line)
        {
            if headers.entries.len() >= MAX_FEED_HEADERS {
                return Err(PublicError::layout(
                    feed,
                    format!("more than {MAX_FEED_HEADERS} header lines — refusing unbounded parse"),
                ));
            }
            if value.len() > MAX_FEED_CELL_BYTES {
                return Err(PublicError::layout(
                    feed,
                    format!("header value exceeds {MAX_FEED_CELL_BYTES} byte parser cap"),
                ));
            }
            headers
                .entries
                .push((key.to_ascii_lowercase(), value.to_string()));
            continue;
        }
        if rows.len() >= MAX_FEED_ROWS {
            return Err(PublicError::layout(
                feed,
                format!("more than {MAX_FEED_ROWS} rows — refusing unbounded parse"),
            ));
        }
        // Count separators before allocating any cell: a single line
        // of `|`s must fail here, not after millions of `String`s.
        if line.bytes().filter(|b| *b == b'|').count() >= MAX_FEED_CELLS_PER_ROW {
            return Err(PublicError::layout(
                feed,
                format!(
                    "row has more than {MAX_FEED_CELLS_PER_ROW} columns — refusing unbounded parse"
                ),
            ));
        }
        let mut row: Vec<String> = Vec::new();
        for cell in line.split('|') {
            let cell = cell.trim();
            if cell.len() > MAX_FEED_CELL_BYTES {
                return Err(PublicError::layout(
                    feed,
                    format!("cell exceeds {MAX_FEED_CELL_BYTES} byte parser cap"),
                ));
            }
            row.push(cell.to_string());
        }
        rows.push(row);
    }
    Ok((headers, rows))
}

fn split_header(line: &str) -> Option<(&str, &str)> {
    // A data row contains '|'; a header never does. This keeps a row like
    // `10:00-12:00 | MOCK301` from being mistaken for a header.
    if line.contains('|') {
        return None;
    }
    let (key, value) = line.split_once(':')?;
    let key = key.trim();
    if key.is_empty()
        || key.len() > 32
        || !key
            .chars()
            .all(|c| c.is_ascii_alphabetic() || c == '-' || c == ' ')
    {
        return None;
    }
    Some((key, value.trim()))
}

/// Builds the mandatory [`SourceStamp`] from headers. `Source:` is always
/// required; `Published:` is required when `published_required` (exam
/// timetables, fees, mess) and validated as a real date when present.
pub fn source_stamp(
    feed: &str,
    headers: &Headers,
    fetched_at_unix: u64,
    published_required: bool,
) -> PublicResult<SourceStamp> {
    if let Some(key) = headers.duplicate_keys().first() {
        return Err(PublicError::layout(
            feed,
            format!("duplicate `{key}:` header — refusing to guess which value wins"),
        ));
    }
    let source_label = headers.require(feed, "source")?.to_string();
    let published_on = match headers.get("published") {
        Some(raw) => Some(parse_flexible_date(raw).ok_or_else(|| {
            PublicError::missing_stamp(
                feed,
                format!(
                    "`Published:` is not a recognisable date: {:?}",
                    bounded_name(raw)
                ),
            )
        })?),
        None if published_required => {
            return Err(PublicError::missing_stamp(
                feed,
                "missing `Published:` header (source + date are mandatory for this feed)",
            ));
        }
        None => None,
    };
    // Format/bidi-override characters are not `is_control`, but in
    // the on-screen stamp they can visually reorder or hide parts
    // of the source name — the one field whose job is provenance.
    if source_label.chars().count() > 256
        || source_label.chars().any(|c| {
            c.is_control()
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{180e}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'
                        | '\u{2029}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
        })
    {
        return Err(PublicError::missing_stamp(
            feed,
            "source label is malformed".to_string(),
        ));
    }
    // The stamp URL is rendered and opened: an unvalidated
    // `Source-Url: javascript:…` (or credential-bearing URL) must
    // never ride into the cache as the feed's canonical link.
    let source_url = match headers.get("source-url") {
        Some(url) if is_safe_https_url(url) => Some(url.to_string()),
        Some(_) => {
            return Err(PublicError::validation(
                feed,
                "`Source-Url:` is not a safe https URL".to_string(),
            ));
        }
        None => None,
    };
    Ok(SourceStamp {
        source_label,
        source_url,
        published_on,
        fetched_at_unix,
    })
}

/// A feed/caller-controlled value shortened for an error message:
/// at most 64 chars plus an ellipsis, control/bidi-format
/// characters replaced. Errors are displayed/logged, so a value
/// must not pour its full (up to 8 KiB cell / uncapped corrupt
/// copy) length, newlines or bidi overrides into one message.
/// Same rule the fee/alumni parsers' local copies apply.
pub(crate) fn bounded_name(name: &str) -> String {
    let mut short: String = name
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control()
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{180e}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'
                        | '\u{2029}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
            {
                '\u{fffd}'
            } else {
                c
            }
        })
        .collect();
    if name.chars().nth(64).is_some() {
        short.push('…');
    }
    short
}

pub fn check_feed_size(feed: &str, text: &str) -> PublicResult<()> {
    if text.len() > MAX_FEED_BYTES {
        return Err(PublicError::layout(
            feed,
            format!("feed exceeds {MAX_FEED_BYTES} byte parser cap"),
        ));
    }
    Ok(())
}

pub fn check_row_count(feed: &str, rows: &[Vec<String>]) -> PublicResult<()> {
    if rows.len() > MAX_FEED_ROWS {
        return Err(PublicError::layout(
            feed,
            format!("more than {MAX_FEED_ROWS} rows — refusing unbounded parse"),
        ));
    }
    Ok(())
}

/// Refuses a row wider than the feed's column shape: extra columns are
/// layout drift (a shifted/new column), and silently dropping them
/// loses data the source printed.
pub fn check_row_width(feed: &str, row: &[String], max_cells: usize) -> PublicResult<()> {
    if row.len() > max_cells {
        return Err(PublicError::layout(
            feed,
            format!(
                "row has {} columns, expected at most {max_cells}: {}",
                row.len(),
                short_row(row)
            ),
        ));
    }
    Ok(())
}

/// A row shortened for an error message (errors are displayed/logged;
/// a drifted feed must not pour an unbounded row into them).
pub fn short_row(row: &[String]) -> String {
    // Build only the head that will be shown: joining first would
    // allocate the whole (feed-controlled) row to print 128 chars.
    let mut out = String::new();
    let mut taken = 0usize;
    for (index, cell) in row.iter().enumerate() {
        if index > 0 {
            for ch in " | ".chars() {
                if taken >= 128 {
                    return format!("{out}…");
                }
                out.push(ch);
                taken += 1;
            }
        }
        for ch in cell.chars() {
            if taken >= 128 {
                return format!("{out}…");
            }
            out.push(ch);
            taken += 1;
        }
    }
    out
}

/// Column `index` of a row, or a layout error naming the column. An empty
/// cell is `None` via [`opt_cell`]; here empty is also an error.
pub fn require_cell<'a>(
    feed: &str,
    row: &'a [String],
    index: usize,
    column: &str,
) -> PublicResult<&'a str> {
    match row.get(index) {
        Some(value) if !value.is_empty() => Ok(value),
        _ => Err(PublicError::layout(
            feed,
            format!("row is missing the {column} column: {}", short_row(row)),
        )),
    }
}

/// Column `index` of a row when present and non-empty.
pub fn opt_cell(row: &[String], index: usize) -> Option<String> {
    row.get(index).filter(|v| !v.is_empty()).cloned()
}

/// Optional boolean cell: empty/`false`/`no`/`0` = false,
/// `true`/`yes`/`1` = true, anything else is a layout error.
pub fn bool_cell(feed: &str, row: &[String], index: usize, column: &str) -> PublicResult<bool> {
    match opt_cell(row, index).as_deref() {
        None => Ok(false),
        Some(raw)
            if ["true", "yes", "1"]
                .iter()
                .any(|v| raw.eq_ignore_ascii_case(v)) =>
        {
            Ok(true)
        }
        Some(raw)
            if ["false", "no", "0"]
                .iter()
                .any(|v| raw.eq_ignore_ascii_case(v)) =>
        {
            Ok(false)
        }
        Some(raw) => Err(PublicError::layout(
            feed,
            format!("{column} is not a boolean: {:?}", bounded_name(raw)),
        )),
    }
}

/// Identity key for a duplicate-row URL: scheme and authority are
/// case-insensitive and a default port names the same origin, so
/// `https://EXAMPLE.invalid:443/job` and
/// `https://example.invalid/job` are one listing printed twice.
/// The path/query keep their exact case (they are case-sensitive).
/// Only call on URLs the safe-URL guard already accepted (no
/// embedded credentials to lower-case).
pub(crate) fn duplicate_url_key(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let scheme = scheme.to_ascii_lowercase();
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = rest.get(..authority_end).unwrap_or_default();
    let tail = rest.get(authority_end..).unwrap_or_default();
    let mut authority = authority.to_ascii_lowercase();
    let default_port = match scheme.as_str() {
        "https" => Some(443),
        "http" => Some(80),
        _ => None,
    };
    if let Some(default_port) = default_port
        && authority.matches(':').count() == 1
        && let Some((host, port)) = authority.rsplit_once(':')
        && port.parse::<u32>() == Ok(default_port)
    {
        authority = host.to_string();
    }
    format!("{scheme}://{authority}{tail}")
}

/// Identity key for duplicate-row guards: Unicode-lower-cased with
/// whitespace runs collapsed. PDF extraction prints the same name
/// with a double space or a tab on the repeated row, and an
/// exact-text key let that copy through to render (and count)
/// twice — the same print-shape noise the exam-label and salary
/// parsers already collapse.
pub(crate) fn duplicate_key(text: &str) -> String {
    // Unicode lower-casing, not ASCII: `CAFÉ` / `café` (and any
    // non-ASCII name a feed prints in two cases) are one row, and
    // an ASCII-only key let both copies through.
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indian_grouping_and_paise_round_trip() {
        assert_eq!(format_inr(21_273_700), "₹2,12,737");
        assert_eq!(format_inr(100_050), "₹1,000.50");
        assert_eq!(format_inr(0), "₹0");
        assert_eq!(format_inr(-150_000), "-₹1,500");
        assert_eq!(parse_rupees_to_paise("₹2,12,737"), Some(21_273_700));
        assert_eq!(parse_rupees_to_paise("Rs. 212737.5"), Some(21_273_750));
        assert_eq!(parse_rupees_to_paise("not money"), None);
        assert_eq!(parse_rupees_to_paise("-500"), None);
        // Currency prefixes in any case are the same amount; the
        // old case list missed `RS.`/`RS`/`Inr` and refused the
        // whole fee feed over an ordinary uppercase print.
        for printed in ["RS. 500", "RS 500", "Inr 500", "iNR500", "rS.500"] {
            assert_eq!(parse_rupees_to_paise(printed), Some(50_000), "{printed}");
        }
    }

    #[test]
    fn academic_year_and_duplicate_key_tolerate_print_shape_noise() {
        // Spaces around the dash and an em dash are ordinary prints
        // of the same year; refusing them refused the whole feed.
        for label in [
            "2026-27",
            "2026 - 27",
            "2026 \u{2014} 2027",
            "2026\u{2013}27",
        ] {
            assert_eq!(academic_year_start(label), Some(2026), "{label:?}");
        }
        for label in ["2026 - 99", "20 26-27", "2026-2 7", "2026 - "] {
            assert_eq!(academic_year_start(label), None, "{label:?}");
        }
        assert_eq!(duplicate_key("Coding  Club"), duplicate_key("coding\tclub"));
        assert_ne!(duplicate_key("Coding Club"), duplicate_key("Coding Clubs"));
        assert_eq!(duplicate_key("CAFÉ Club"), duplicate_key("café club"));
    }

    #[test]
    fn flexible_dates_are_day_first_and_validated() {
        assert_eq!(
            parse_flexible_date("2026-10-05").as_deref(),
            Some("2026-10-05")
        );
        assert_eq!(
            parse_flexible_date("05/10/2026").as_deref(),
            Some("2026-10-05")
        );
        assert_eq!(
            parse_flexible_date("5 Oct 2026").as_deref(),
            Some("2026-10-05")
        );
        assert_eq!(
            parse_flexible_date("Oct 5, 2026").as_deref(),
            Some("2026-10-05")
        );
        assert_eq!(
            parse_flexible_date("29/02/2028").as_deref(),
            Some("2028-02-29")
        );
        assert_eq!(parse_flexible_date("29/02/2026"), None);
        assert_eq!(parse_flexible_date("31/04/2026"), None);
        assert_eq!(parse_flexible_date("someday"), None);
    }

    #[test]
    fn split_feed_caps_are_enforced_during_the_scan() {
        // Row cap: the (MAX+1)th row fails, it is not split first and
        // counted afterwards.
        let many_rows = "a\n".repeat(MAX_FEED_ROWS + 1);
        assert!(split_feed("test", &many_rows).is_err());
        // Cell-count cap on a single separator-stuffed line.
        let wide = "|".repeat(MAX_FEED_CELLS_PER_ROW);
        assert!(split_feed("test", &wide).is_err());
        // Header cap.
        let many_headers = "Key: value\n".repeat(MAX_FEED_HEADERS + 1);
        assert!(split_feed("test", &many_headers).is_err());
        // Cell-length cap.
        let long_cell = "x".repeat(MAX_FEED_CELL_BYTES + 1);
        assert!(split_feed("test", &long_cell).is_err());
        // Body cap.
        let huge = "x".repeat(MAX_FEED_BYTES + 1);
        assert!(split_feed("test", &huge).is_err());
        // A normal feed still splits.
        let (headers, rows) =
            split_feed("test", "Source: MOCK\nA | B\nC | D\n").expect("small feed");
        assert_eq!(headers.get("source"), Some("MOCK"));
        assert_eq!(rows.len(), 2);
        // Zero-width / bidi-mark / word-joiner characters in a cell
        // are refused like the overrides; the joiners stay allowed.
        for bad in ["A\u{200b}B | C\n", "A\u{200e}B | C\n", "A\u{2060}B | C\n"] {
            assert!(split_feed("test", bad).is_err(), "{bad:?}");
        }
        assert!(split_feed("test", "A\u{200d}B | C\n").is_ok());
    }

    #[test]
    fn loopback_wildcard_domains_and_line_separators_are_refused() {
        // `lvh.me`/`localtest.me`/`traefik.me` resolve to loopback
        // by design; the erp-proto guard refuses them, this mirror
        // let them persist as "safe" stored links.
        for bad in [
            "https://lvh.me/",
            "https://foo.lvh.me/",
            "https://localtest.me/",
            "https://foo.localtest.me/",
            "https://traefik.me/",
            "https://foo.traefik.me/",
        ] {
            assert!(!is_safe_https_url(bad), "{bad}");
        }
        assert!(is_safe_https_url("https://example.invalid/path"));
        // U+2028/U+2029 are not `is_control`, but in a rendered
        // cell they break the line exactly like a newline.
        for bad in ["A\u{2028}B | C\n", "A\u{2029}B | C\n"] {
            assert!(split_feed("test", bad).is_err(), "{bad:?}");
        }
        assert!(!bounded_name("Mock\u{2028}evil").contains('\u{2028}'));
    }

    #[test]
    fn corrupt_stamp_display_is_sanitised_and_month_period_parses() {
        let stamp = SourceStamp {
            source_label: "Mock\u{202e}evil\nlabel".to_string(),
            source_url: None,
            published_on: Some("not-a-date".to_string()),
            fetched_at_unix: 0,
        };
        let line = stamp.display_line();
        assert!(
            !line.contains('\u{202e}') && !line.contains('\n'),
            "{line:?}"
        );
        assert!(!line.contains("not-a-date"), "{line}");
        assert_eq!(
            parse_flexible_date("5 Oct. 2026").as_deref(),
            Some("2026-10-05")
        );
        assert_eq!(
            parse_flexible_date("Oct. 5, 2026").as_deref(),
            Some("2026-10-05")
        );
        // i32 extremes are refused, never overflowed.
        assert_eq!(iso_date(i32::MAX, 1, 1), None);
        assert_eq!(iso_date(i32::MIN, 1, 1), None);
        assert_eq!(academic_year_start("2147483647-48"), None);
    }

    #[test]
    fn time_ranges_parse_24h_and_meridiem() {
        assert_eq!(parse_time_range("10:00-12:00"), (Some(600), Some(720)));
        assert_eq!(
            parse_time_range("10:00 AM – 12:00 PM"),
            (Some(600), Some(720))
        );
        assert_eq!(parse_time_range("Slot 1"), (None, None));
        // Shared meridiem: the unmarked end inherits, flipping at
        // noon; plain 24-hour reading gave 01:00-15:00 / 11:00-01:00.
        assert_eq!(parse_time_range("1:00-3:00 PM"), (Some(780), Some(900)));
        assert_eq!(parse_time_range("11:00 AM-1:00"), (Some(660), Some(780)));
        assert_eq!(parse_time_range("11:00-1:00 PM"), (Some(660), Some(780)));
    }
}
