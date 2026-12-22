//! PYQ / notes / cp-reminders deep-links (PLAN.md P3).
//!
//! The GitHub org `mitaoe` hosts pyqs (**5,795 papers**, verified
//! 21 Dec 2026), an active cp-reminders repo and a notes site. These
//! are **deep-links only, with permission/credit shown**: no bundling,
//! mirroring or scraping of papers/notes into the app, ever. That rule
//! is structural here — a [`StudyLink`] cannot be parsed without a
//! credit note, and there is no field that could carry paper content.
//!
//! Line format (see [`crate::common`]): headers `Source:`,
//! `Published:`, then rows
//! `title | kind | url | item-count | credit-note`
//! (kind: `pyq`, `notes`, `cp-reminders`; item-count optional;
//! credit-note mandatory).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::common::{
    MAX_FEED_CELL_BYTES, MAX_FEED_ROWS, SourceStamp, bounded_name, check_row_width, duplicate_key,
    is_iso_date, is_safe_https_url, opt_cell, require_cell, source_stamp, split_feed,
    valid_comma_grouping,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "study-links";

/// Papers in the GitHub org `mitaoe` pyqs repo, verified 21 Dec 2026
/// (PLAN.md §3b/P3). A drift-check reference for the parsed count, not
/// a number to display without its source + date.
pub const PYQ_PAPER_COUNT_VERIFIED: u32 = 5_795;

/// The permission/credit note shown with every study link. The exact
/// wording is settled with the org's maintainers before shipping; the
/// parser refuses any link whose own credit note is missing, so this
/// default can never silently replace a required credit.
pub const PERMISSION_CREDIT_NOTE: &str =
    "Linked with permission — papers and notes belong to their maintainers (GitHub org: mitaoe).";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StudyLinkKind {
    Pyq,
    Notes,
    CpReminders,
    Other(String),
}

impl StudyLinkKind {
    pub fn parse(raw: &str) -> Self {
        // Print-shape noise (double spaces, underscores, singular
        // forms) must not demote a known kind to `Other`: `by_kind`
        // and the PYQ drift warning would silently miss the link.
        let key = raw
            .trim()
            .to_ascii_lowercase()
            .replace('_', "-")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match key.as_str() {
            "pyq"
            | "pyqs"
            | "previous-year-questions"
            | "previous year questions"
            | "previous-year-question"
            | "previous year question" => StudyLinkKind::Pyq,
            "notes" | "note" => StudyLinkKind::Notes,
            "cp-reminders" | "cp reminders" | "cp-reminder" | "cp reminder" => {
                StudyLinkKind::CpReminders
            }
            _ => StudyLinkKind::Other(raw.trim().to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            StudyLinkKind::Pyq => "Previous-year questions",
            StudyLinkKind::Notes => "Notes",
            StudyLinkKind::CpReminders => "CP reminders",
            StudyLinkKind::Other(label) => label,
        }
    }
}

/// One deep-link out to study material. `deep_link_only` is always true
/// by construction — it exists so the cache JSON states the rule
/// explicitly and a future schema change cannot quietly drop it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyLink {
    #[serde(deserialize_with = "require_title")]
    pub title: String,
    #[serde(deserialize_with = "require_kind")]
    pub kind: StudyLinkKind,
    #[serde(deserialize_with = "require_safe_url")]
    pub url: String,
    /// Papers/notes count as published by the source, when it prints one.
    pub item_count: Option<u32>,
    /// Permission/credit note shown next to the link. Mandatory.
    #[serde(deserialize_with = "require_credit_note")]
    pub credit_note: String,
    /// Always true; a cache JSON carrying `false` fails to load instead
    /// of quietly dropping the deep-link-only rule.
    #[serde(deserialize_with = "require_deep_link_only")]
    pub deep_link_only: bool,
}

/// A parsed study-links feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyLinks {
    #[serde(deserialize_with = "require_source")]
    pub source: SourceStamp,
    #[serde(deserialize_with = "require_links")]
    pub links: Vec<StudyLink>,
    pub fetched_at_unix: u64,
}

impl StudyLinks {
    pub fn by_kind(&self, kind: &StudyLinkKind) -> Vec<&StudyLink> {
        self.links.iter().filter(|l| &l.kind == kind).collect()
    }

    /// Drift warning when a PYQ link's published count differs from the
    /// 5,795 verified on 21 Dec 2026 (the repo grows; re-verify and
    /// update the reference, don't display a stale count as current).
    pub fn pyq_count_warning(&self) -> Option<String> {
        // Every PYQ link, not just the first counted one: a feed
        // listing the verified repo first and a drifted mirror
        // second must still warn.
        for link in self.by_kind(&StudyLinkKind::Pyq) {
            if let Some(count) = link.item_count
                && count != PYQ_PAPER_COUNT_VERIFIED
            {
                return Some(format!(
                    "PYQ count is {count}, verified reference is {PYQ_PAPER_COUNT_VERIFIED} (21 Dec 2026) — re-verify before displaying"
                ));
            }
        }
        None
    }
}

/// Parses a study-links feed. Refuses: a link with no credit note, a
/// non-https URL (deep-links open the real source securely), and an
/// empty feed.
pub fn parse_study_links(text: &str, fetched_at_unix: u64) -> PublicResult<StudyLinks> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if source.source_url.as_deref().is_some_and(has_session_params) {
        return Err(PublicError::validation(
            FEED,
            "`Source-Url:` carries a session/credential parameter".to_string(),
        ));
    }
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no study-link rows found"));
    }
    let mut links = Vec::new();
    // Duplicate checks via sets, not pairwise O(rows^2) compares on
    // feed-controlled titles/URLs.
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    for row in &rows {
        check_row_width(FEED, row, 5)?;
        let title = require_cell(FEED, row, 0, "title")?.to_string();
        let url = require_cell(FEED, row, 2, "url")?.to_string();
        if !is_safe_https_url(&url) || has_session_params(&url) {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "study link {:?} is not an https deep-link: {:?}",
                    bounded_name(&title),
                    bounded_name(&url)
                ),
            ));
        }
        let item_count = match opt_cell(row, 3) {
            Some(raw) => Some(
                raw.replace(',', "")
                    .parse::<u32>()
                    .ok()
                    .filter(|_| {
                        // Digits and real grouping commas only:
                        // `+5`/`5.0` are not printed counts, and a
                        // comma that is not Indian/western grouping
                        // (`1,2,3`, `12,34`) must not be stripped
                        // into a count the source never printed —
                        // the same rule money parsing applies.
                        raw.chars().all(|c| c.is_ascii_digit() || c == ',')
                            && (!raw.contains(',') || valid_comma_grouping(&raw))
                    })
                    .ok_or_else(|| {
                        PublicError::layout(
                            FEED,
                            format!(
                                "study link {:?} item count is not a count: {:?}",
                                bounded_name(&title),
                                bounded_name(&raw)
                            ),
                        )
                    })?,
            ),
            None => None,
        };
        let credit_note = opt_cell(row, 4).ok_or_else(|| {
            PublicError::validation(
                FEED,
                format!(
                    "study link {:?} has no permission/credit note — deep-links require credit",
                    bounded_name(&title)
                ),
            )
        })?;
        if !seen_urls.insert(canonical_link_key(&url)) || !seen_titles.insert(duplicate_key(&title))
        {
            return Err(PublicError::validation(
                FEED,
                format!("study link {:?} is listed twice", bounded_name(&title)),
            ));
        }
        links.push(StudyLink {
            title,
            kind: StudyLinkKind::parse(require_cell(FEED, row, 1, "kind")?),
            url,
            item_count,
            credit_note,
            deep_link_only: true,
        });
    }
    Ok(StudyLinks {
        source,
        links,
        fetched_at_unix,
    })
}

/// Duplicate-detection key for a deep-link: scheme and host are
/// case-insensitive and `:443` is https's default port, so
/// `HTTPS://EXAMPLE.invalid:443/pyq` and
/// `https://example.invalid/pyq` are the same link printed twice —
/// an exact-text set let both through under different titles. The
/// path/query stay case-sensitive, but the spellings a browser
/// itself folds must fold here too: an empty path is `/`, dot
/// segments resolve (`/a/../pyq` is `/pyq`, `%2e%2e` included), and
/// a percent-encoded unreserved character is that character
/// (`%70yq` is `pyq`); other escapes compare by upper-case hex.
fn canonical_link_key(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (Some(authority), Some(tail)) = (rest.get(..authority_end), rest.get(authority_end..))
    else {
        return url.to_string();
    };
    let authority = authority.to_ascii_lowercase();
    // The default port in any print shape (`:443`, `:0443`) is the
    // same authority; an exact `:443` strip let the zero-padded
    // spelling of one link through as a second link.
    let authority = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u32>() == Ok(443) => host,
        _ => authority.as_str(),
    };
    let (path, suffix) = match tail.find(['?', '#']) {
        Some(index) => tail.split_at(index),
        None => (tail, ""),
    };
    format!(
        "{}://{authority}{}{}",
        scheme.to_ascii_lowercase(),
        canonical_path(path),
        normalize_percent(suffix)
    )
}

/// Percent-escapes folded the way a browser folds them: an escaped
/// unreserved character (`A-Z a-z 0-9 - . _ ~`) is the character,
/// every other escape keeps its byte with upper-case hex.
fn normalize_percent(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes.get(index) == Some(&b'%'))
            .then(|| {
                let hex = text.get(index + 1..index + 3)?;
                u8::from_str_radix(hex, 16).ok()
            })
            .flatten();
        match escaped {
            Some(byte)
                if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') =>
            {
                out.push(char::from(byte));
                index += 3;
            }
            Some(byte) => {
                out.push_str(&format!("%{byte:02X}"));
                index += 3;
            }
            None => {
                // Copy one whole character, never a byte of one.
                let rest = text.get(index..).unwrap_or_default();
                let mut chars = rest.chars();
                match chars.next() {
                    Some(c) => {
                        out.push(c);
                        index += c.len_utf8();
                    }
                    None => break,
                }
            }
        }
    }
    out
}

/// The path with dot segments resolved as a browser resolves them;
/// an empty path is `/`.
fn canonical_path(path: &str) -> String {
    let path = normalize_percent(path);
    if path.is_empty() {
        return "/".to_string();
    }
    let mut segments: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        match segment {
            "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut out = segments.join("/");
    if !out.starts_with('/') {
        out.insert(0, '/');
    }
    if (path.ends_with("/.") || path.ends_with("/..")) && !out.ends_with('/') {
        out.push('/');
    }
    out
}

/// True when a stored link carries a session/credential parameter
/// (`?token=…`, `#access_token=…`, `;jsessionid=…`). A deep-link is
/// persisted, rendered and opened later, so a session-bearing URL
/// copied out of a signed-in browser tab would leak that session to
/// whoever the cache/log/share reaches — and a public study/mess
/// link never needs one. Parameter names are percent-decoded and
/// squashed (`api_key`/`api-key`/`apiKey` are one name) before the
/// check, so an encoded spelling cannot slip past.
fn has_session_params(url: &str) -> bool {
    const NAMES: &[&str] = &[
        "token",
        "accesstoken",
        "refreshtoken",
        "idtoken",
        "authtoken",
        "session",
        "sessionid",
        "jsessionid",
        "phpsessid",
        "aspsessionid",
        "auth",
        "authorization",
        "apikey",
        "password",
        "passwd",
        "otp",
        "secret",
        "clientsecret",
        "signature",
        "credential",
        "credentials",
    ];
    let Some((_, rest)) = url.split_once("://") else {
        return false;
    };
    let tail_start = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let tail = rest.get(tail_start..).unwrap_or_default();
    tail.split(['?', '#', '&', ';']).any(|piece| {
        let Some((name, _)) = piece.split_once('=') else {
            return false;
        };
        // The name is the last path segment before `=` when the
        // parameter rides in the path (`/x/jsessionid=…`).
        let name = name.rsplit('/').next().unwrap_or(name);
        let bytes = name.as_bytes();
        let mut squashed = String::new();
        let mut index = 0;
        while index < bytes.len() {
            let decoded = (bytes.get(index) == Some(&b'%'))
                .then(|| {
                    let hex = name.get(index + 1..index + 3)?;
                    u8::from_str_radix(hex, 16).ok()
                })
                .flatten();
            match decoded {
                Some(byte) => {
                    if byte.is_ascii_alphanumeric() {
                        squashed.push(char::from(byte).to_ascii_lowercase());
                    }
                    index += 3;
                }
                None => {
                    if let Some(byte) = bytes.get(index).filter(|b| b.is_ascii_alphanumeric()) {
                        squashed.push(char::from(*byte).to_ascii_lowercase());
                    }
                    index += 1;
                }
            }
        }
        NAMES.contains(&squashed.as_str())
    })
}

/// A cached text field the parser would have accepted: within the
/// feed cell cap and free of the bidi/control characters
/// `split_feed` refuses in every rendered cell (tab and the joiners
/// real text needs stay).
fn clean_cached_text(text: &str) -> bool {
    text.len() <= MAX_FEED_CELL_BYTES
        && !text.chars().any(|c| {
            (c.is_control() && c != '\t')
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{180e}'
                        | '\u{200b}'
                        | '\u{200e}'
                        | '\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{feff}'
                )
        })
}

/// A cached stamp re-checks the parser's stamp guards: the label
/// bounded and bidi-free, a printed date a real ISO date, and the
/// source URL a safe https link with no session parameter — a
/// cache JSON must not smuggle a `javascript:`/session source link
/// past the parser that refused both.
fn require_source<'de, D>(deserializer: D) -> Result<SourceStamp, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let source = SourceStamp::deserialize(deserializer)?;
    let label_ok = !source.source_label.trim().is_empty()
        && source.source_label.chars().count() <= 256
        && clean_cached_text(&source.source_label);
    let published_ok = source
        .published_on
        .as_deref()
        .is_none_or(|date| is_iso_date(date));
    let url_ok = source
        .source_url
        .as_deref()
        .is_none_or(|url| is_safe_https_url(url) && !has_session_params(url));
    if label_ok && published_ok && url_ok {
        Ok(source)
    } else {
        Err(serde::de::Error::custom(
            "study-links source stamp is malformed",
        ))
    }
}

fn require_deep_link_only<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    if bool::deserialize(deserializer)? {
        Ok(true)
    } else {
        Err(serde::de::Error::custom(
            "deep_link_only must be true: study material is linked, never bundled",
        ))
    }
}

// A cached/hand-built link never passed the parser, so loading one
// re-checks the parser's guards — the same reason `deep_link_only`
// is checked above: a cache JSON carrying a `javascript:` URL, no
// credit note, or the same link twice must fail to load instead of
// quietly dropping the deep-link-only-with-credit rule.

fn require_title<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let title = String::deserialize(deserializer)?;
    let title = title.trim();
    if title.is_empty() || !clean_cached_text(title) {
        Err(serde::de::Error::custom("study link title is empty"))
    } else {
        Ok(title.to_string())
    }
}

fn require_kind<'de, D>(deserializer: D) -> Result<StudyLinkKind, D::Error>
where
    D: serde::Deserializer<'de>,
{
    match StudyLinkKind::deserialize(deserializer)? {
        StudyLinkKind::Other(label) if label.trim().is_empty() || !clean_cached_text(&label) => {
            Err(serde::de::Error::custom("study link kind label is empty"))
        }
        kind => Ok(kind),
    }
}

fn require_safe_url<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let url = String::deserialize(deserializer)?;
    if is_safe_https_url(&url) && !has_session_params(&url) {
        Ok(url)
    } else {
        Err(serde::de::Error::custom(
            "study link url is not a safe https deep-link",
        ))
    }
}

fn require_credit_note<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let note = String::deserialize(deserializer)?;
    let note = note.trim();
    if note.is_empty() || !clean_cached_text(note) {
        Err(serde::de::Error::custom(
            "study link has no permission/credit note",
        ))
    } else {
        Ok(note.to_string())
    }
}

fn require_links<'de, D>(deserializer: D) -> Result<Vec<StudyLink>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let links = Vec::<StudyLink>::deserialize(deserializer)?;
    if links.len() > MAX_FEED_ROWS {
        return Err(serde::de::Error::custom(
            "study-links feed exceeds the feed row cap",
        ));
    }
    if links.is_empty() {
        return Err(serde::de::Error::custom("study-links feed is empty"));
    }
    let mut seen_titles: HashSet<String> = HashSet::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    for link in &links {
        if !seen_urls.insert(canonical_link_key(&link.url))
            || !seen_titles.insert(duplicate_key(&link.title))
        {
            return Err(serde::de::Error::custom("study link is listed twice"));
        }
    }
    Ok(links)
}
