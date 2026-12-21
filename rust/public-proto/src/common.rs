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
        match &self.published_on {
            Some(date) => format!("Source: {} · Published {date}", self.source_label),
            None => format!("Source: {}", self.source_label),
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
        match raw.trim().to_ascii_lowercase().as_str() {
            "mon" | "monday" => Weekday::Mon,
            "tue" | "tues" | "tuesday" => Weekday::Tue,
            "wed" | "wednesday" => Weekday::Wed,
            "thu" | "thur" | "thurs" | "thursday" => Weekday::Thu,
            "fri" | "friday" => Weekday::Fri,
            "sat" | "saturday" => Weekday::Sat,
            "sun" | "sunday" => Weekday::Sun,
            _ => Weekday::Other(raw.trim().to_string()),
        }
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
    match raw.trim().to_ascii_lowercase().as_str() {
        "jan" | "january" => Some(1),
        "feb" | "february" => Some(2),
        "mar" | "march" => Some(3),
        "apr" | "april" => Some(4),
        "may" => Some(5),
        "jun" | "june" => Some(6),
        "jul" | "july" => Some(7),
        "aug" | "august" => Some(8),
        "sep" | "sept" | "september" => Some(9),
        "oct" | "october" => Some(10),
        "nov" | "november" => Some(11),
        "dec" | "december" => Some(12),
        _ => None,
    }
}

/// Parses a printed date into ISO. Accepted shapes (the ones Indian
/// college PDFs/calendars actually print): `YYYY-MM-DD`, `DD/MM/YYYY`,
/// `DD-MM-YYYY`, `5 Oct 2026`, `05-Oct-2026`, `Oct 5, 2026`.
/// Day-first for numeric forms, always — never US month-first guessing.
/// Returns `None` for anything else or an impossible date.
pub fn parse_flexible_date(raw: &str) -> Option<String> {
    let text = raw.trim().trim_end_matches(',');
    if text.is_empty() {
        return None;
    }
    // Numeric: split on '-' or '/'.
    let numeric: Vec<&str> = text.split(['-', '/']).map(str::trim).collect();
    if numeric.len() == 3
        && numeric
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_digit()))
    {
        let a: i32 = numeric.first()?.parse().ok()?;
        let b: u32 = numeric.get(1)?.parse().ok()?;
        let c: i32 = numeric.get(2)?.parse().ok()?;
        // YYYY-MM-DD when the first field is a year, else DD-MM-YYYY.
        return if a >= 1900 {
            iso_date(a, b, u32::try_from(c).ok()?)
        } else {
            iso_date(c, b, u32::try_from(a).ok()?)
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
    let year: i32 = third.parse().ok()?;
    if let (Ok(day), Some(month)) = (first.parse::<u32>(), month_from_name(second)) {
        return iso_date(year, month, day);
    }
    if let (Some(month), Ok(day)) = (month_from_name(first), second.parse::<u32>()) {
        return iso_date(year, month, day);
    }
    None
}

/// Start year of an academic-year label (`2026-27` / `2026-2027` /
/// `2026–27` → 2026). `None` when the label carries no 4-digit year.
pub fn academic_year_start(label: &str) -> Option<i32> {
    // Exact shapes only: `2026`, `2026-27`, `2026-2027` (en-dash allowed),
    // with the second year the start year + 1. `2026abc` or `2026-99`
    // must not pass a currency guard.
    let text = label.trim().replace('\u{2013}', "-");
    let (start_raw, end_raw) = match text.split_once('-') {
        Some((start, end)) => (start, Some(end)),
        None => (text.as_str(), None),
    };
    if start_raw.len() != 4 || !start_raw.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let start: i32 = start_raw.parse().ok()?;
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

/// True for a well-formed https URL with a real host: no whitespace or
/// control characters, no embedded credentials, host contains a dot or
/// is a plain hostname label. Prefix-only checks let `https://`,
/// `https://user:pw@host` and `https://exa mple` through.
pub fn is_safe_https_url(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("HTTPS://"))
    else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority.split(':').next().unwrap_or_default();
    !host.is_empty()
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
}

/// `HH:MM` (24h) or `H:MM AM/PM` to minutes since midnight.
pub fn parse_time_of_day(raw: &str) -> Option<u16> {
    let text = raw.trim().to_ascii_uppercase();
    let (body, meridiem) = if let Some(stripped) = text.strip_suffix("AM") {
        (stripped.trim(), Some(false))
    } else if let Some(stripped) = text.strip_suffix("PM") {
        (stripped.trim(), Some(true))
    } else {
        (text.as_str(), None)
    };
    let (hours_raw, mins_raw) = body.split_once(':')?;
    let mut hours: u16 = hours_raw.trim().parse().ok()?;
    let mins: u16 = mins_raw.trim().parse().ok()?;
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
    let normalised = label.replace(['–', '—'], "-");
    let parts: Vec<&str> = if normalised.contains(" to ") {
        normalised.splitn(2, " to ").collect()
    } else {
        normalised.splitn(2, '-').collect()
    };
    if parts.len() != 2 {
        return (None, None);
    }
    (
        parts.first().and_then(|p| parse_time_of_day(p)),
        parts.get(1).and_then(|p| parse_time_of_day(p)),
    )
}

// ---------------------------------------------------------------------------
// Money (integer paise)
// ---------------------------------------------------------------------------

/// Parses a printed rupee amount into paise: `₹2,12,737`, `Rs. 212737`,
/// `212737.50`, `INR 1,000`. Indian or western comma grouping both
/// accepted (commas are stripped, digits are what matter). `None` for
/// anything that is not a plain non-negative amount.
pub fn parse_rupees_to_paise(raw: &str) -> Option<i64> {
    let mut text = raw.trim().to_string();
    for prefix in ["₹", "Rs.", "Rs", "INR", "inr", "rs.", "rs"] {
        if let Some(stripped) = text.strip_prefix(prefix) {
            text = stripped.trim().to_string();
            break;
        }
    }
    let text = text.replace([',', ' '], "");
    if text.is_empty() || text.starts_with('-') {
        return None;
    }
    let (rupees_raw, paise_raw) = match text.split_once('.') {
        Some((r, p)) => (r, p),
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
            .find(|(k, _)| k == &key.to_ascii_lowercase())
            .map(|(_, v)| v.as_str())
            .filter(|v| !v.is_empty())
    }

    /// Keys printed more than once (first value would silently win).
    pub fn duplicate_keys(&self) -> Vec<&str> {
        let mut seen: Vec<&str> = Vec::new();
        let mut duplicates: Vec<&str> = Vec::new();
        for (key, _) in &self.entries {
            if seen.contains(&key.as_str()) && !duplicates.contains(&key.as_str()) {
                duplicates.push(key);
            }
            seen.push(key);
        }
        duplicates
    }

    pub fn require(&self, feed: &str, key: &str) -> PublicResult<&str> {
        self.get(key)
            .ok_or_else(|| PublicError::missing_stamp(feed, format!("missing `{key}:` header")))
    }
}

/// Splits a feed body into headers and data rows. A line is a header when
/// it matches `Key: value` with a known-shape key (letters, `-`, spaces)
/// and appears before any data row; every other non-comment line is a
/// data row. Row columns are pipe-separated and trimmed; a trailing
/// empty column is kept as `""` so column counts stay honest.
pub fn split_feed(text: &str) -> (Headers, Vec<Vec<String>>) {
    let mut headers = Headers::default();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if rows.is_empty()
            && let Some((key, value)) = split_header(line)
        {
            headers
                .entries
                .push((key.to_ascii_lowercase(), value.to_string()));
            continue;
        }
        rows.push(line.split('|').map(|c| c.trim().to_string()).collect());
    }
    (headers, rows)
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
                format!("`Published:` is not a recognisable date: {raw:?}"),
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
    Ok(SourceStamp {
        source_label,
        source_url: headers.get("source-url").map(str::to_string),
        published_on,
        fetched_at_unix,
    })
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
            format!("row is missing the {column} column: {}", row.join(" | ")),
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
        Some(raw) => match raw.to_ascii_lowercase().as_str() {
            "true" | "yes" | "1" => Ok(true),
            "false" | "no" | "0" => Ok(false),
            _ => Err(PublicError::layout(
                feed,
                format!("{column} is not a boolean: {raw:?}"),
            )),
        },
    }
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
    fn time_ranges_parse_24h_and_meridiem() {
        assert_eq!(parse_time_range("10:00-12:00"), (Some(600), Some(720)));
        assert_eq!(
            parse_time_range("10:00 AM – 12:00 PM"),
            (Some(600), Some(720))
        );
        assert_eq!(parse_time_range("Slot 1"), (None, None));
    }
}
