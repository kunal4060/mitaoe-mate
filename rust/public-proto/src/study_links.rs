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
    SourceStamp, check_row_width, is_safe_https_url, opt_cell, require_cell, source_stamp,
    split_feed, valid_comma_grouping,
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
        match raw.trim().to_ascii_lowercase().as_str() {
            "pyq" | "pyqs" | "previous-year-questions" => StudyLinkKind::Pyq,
            "notes" | "note" => StudyLinkKind::Notes,
            "cp-reminders" | "cp reminders" => StudyLinkKind::CpReminders,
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
    pub title: String,
    pub kind: StudyLinkKind,
    pub url: String,
    /// Papers/notes count as published by the source, when it prints one.
    pub item_count: Option<u32>,
    /// Permission/credit note shown next to the link. Mandatory.
    pub credit_note: String,
    /// Always true; a cache JSON carrying `false` fails to load instead
    /// of quietly dropping the deep-link-only rule.
    #[serde(deserialize_with = "require_deep_link_only")]
    pub deep_link_only: bool,
}

/// A parsed study-links feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudyLinks {
    pub source: SourceStamp,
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
        if !is_safe_https_url(&url) {
            return Err(PublicError::validation(
                FEED,
                format!("study link {title:?} is not an https deep-link: {url:?}"),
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
                            format!("study link {title:?} item count is not a count: {raw:?}"),
                        )
                    })?,
            ),
            None => None,
        };
        let credit_note = opt_cell(row, 4).ok_or_else(|| {
            PublicError::validation(
                FEED,
                format!(
                    "study link {title:?} has no permission/credit note — deep-links require credit"
                ),
            )
        })?;
        if !seen_urls.insert(canonical_link_key(&url))
            || !seen_titles.insert(title.to_ascii_lowercase())
        {
            return Err(PublicError::validation(
                FEED,
                format!("study link {title:?} is listed twice"),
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
/// path/query stay verbatim: they are case-sensitive.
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
    format!("{}://{authority}{tail}", scheme.to_ascii_lowercase())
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
