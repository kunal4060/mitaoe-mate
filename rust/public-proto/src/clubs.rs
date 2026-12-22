//! Clubs & fest (PLAN.md P2).
//!
//! **22 active club cards** were verified on the public site (second pass
//! 21 Dec 2026), Equilibrium is the tech fest, Ranangan has no official
//! page (do not build for it), and TEDx is dormant since 2023 — labelled
//! dormant or omitted, never listed as active. Club names/descriptions
//! are parsed as published, never hard-coded here; the expected count
//! is a drift check, not a list.
//!
//! Line format (see [`crate::common`]): headers `Source:`,
//! `Published:`, then rows
//! `name | category | status | url | description`
//! (status: `active`, `dormant`, `dormant-since:2023`, `fest`;
//! url/description optional).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, bounded_name, check_row_width, duplicate_key, is_safe_https_url, opt_cell,
    require_cell, source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "clubs";

/// Active club cards verified on the public site (21 Dec 2026);
/// dormant/fest cards are extra and do not count toward it. A parsed
/// feed with a different active count is drift to surface, not an error
/// to hide behind — see [`ClubsFeed::count_warning`].
pub const EXPECTED_CLUB_CARDS: usize = 22;

/// Whether a club/fest is live. Dormant entries are kept (labelled) so
/// the UI can omit or grey them; they are never presented as active.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ClubStatus {
    Active,
    Dormant {
        since_year: Option<i32>,
    },
    /// A fest (Equilibrium, the tech fest), not a club.
    Fest,
    Other(String),
}

impl ClubStatus {
    pub fn parse(raw: &str) -> Self {
        let text = raw.trim();
        let lower = text.to_ascii_lowercase();
        if let Some(year) = lower.strip_prefix("dormant-since:") {
            return ClubStatus::Dormant {
                since_year: year.trim().parse().ok(),
            };
        }
        match lower.as_str() {
            "active" => ClubStatus::Active,
            "dormant" | "inactive" => ClubStatus::Dormant { since_year: None },
            "fest" | "festival" => ClubStatus::Fest,
            _ => ClubStatus::Other(text.to_string()),
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(self, ClubStatus::Active)
    }

    pub fn label(&self) -> String {
        match self {
            ClubStatus::Active => "Active".to_string(),
            ClubStatus::Dormant {
                since_year: Some(year),
            } => format!("Dormant since {year}"),
            ClubStatus::Dormant { since_year: None } => "Dormant".to_string(),
            ClubStatus::Fest => "Fest".to_string(),
            ClubStatus::Other(label) => label.clone(),
        }
    }
}

/// One published club/fest card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Club {
    pub name: String,
    pub category: Option<String>,
    pub status: ClubStatus,
    pub url: Option<String>,
    pub description: Option<String>,
}

/// A parsed clubs feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClubsFeed {
    pub source: SourceStamp,
    pub clubs: Vec<Club>,
    pub fetched_at_unix: u64,
}

impl ClubsFeed {
    pub fn active(&self) -> Vec<&Club> {
        self.clubs.iter().filter(|c| c.status.is_active()).collect()
    }

    pub fn dormant(&self) -> Vec<&Club> {
        self.clubs
            .iter()
            .filter(|c| matches!(c.status, ClubStatus::Dormant { .. }))
            .collect()
    }

    pub fn fests(&self) -> Vec<&Club> {
        self.clubs
            .iter()
            .filter(|c| matches!(c.status, ClubStatus::Fest))
            .collect()
    }

    /// Drift warning when the active-club count differs from the 22
    /// active cards verified on 21 Dec 2026. `None` when it matches. The
    /// feed still renders — the warning tells the UI/maintainer the
    /// public list changed since verification.
    pub fn count_warning(&self) -> Option<String> {
        let active = self.active().len();
        if active == EXPECTED_CLUB_CARDS {
            None
        } else {
            Some(format!(
                "expected {EXPECTED_CLUB_CARDS} active club cards (verified 21 Dec 2026), feed has {active} — re-verify the public list"
            ))
        }
    }
}

/// Parses a clubs feed. Duplicate names (case-insensitive) are refused:
/// a card list with the same club twice is a scrape/layout bug.
pub fn parse_clubs(text: &str, fetched_at_unix: u64) -> PublicResult<ClubsFeed> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no club rows found"));
    }
    let mut clubs: Vec<Club> = Vec::new();
    // Duplicate check via a set: pairwise compares are O(rows^2) on
    // feed-controlled names (10k rows of long common-prefix names).
    let mut seen_names: HashSet<String> = HashSet::new();
    for row in &rows {
        check_row_width(FEED, row, 5)?;
        let club = Club {
            name: require_cell(FEED, row, 0, "name")?.to_string(),
            category: opt_cell(row, 1),
            status: ClubStatus::parse(require_cell(FEED, row, 2, "status")?),
            url: opt_cell(row, 3),
            description: opt_cell(row, 4),
        };
        if let Some(url) = &club.url
            && !is_safe_https_url(url)
        {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "club {:?} URL is not a safe https URL",
                    bounded_name(&club.name)
                ),
            ));
        }
        // `dormant-since:<garbage>` must not silently become plain
        // dormant: the year is the label that keeps TEDx honest.
        let status_raw = require_cell(FEED, row, 2, "status")?;
        if let Some(year) = status_raw
            .trim()
            .to_ascii_lowercase()
            .strip_prefix("dormant-since:")
            && !matches!(year.trim().parse::<i32>(), Ok(y) if (1900..=2200).contains(&y))
        {
            return Err(PublicError::layout(
                FEED,
                format!(
                    "club {:?} dormant-since year is not a year",
                    bounded_name(&club.name)
                ),
            ));
        }
        if !seen_names.insert(duplicate_key(&club.name)) {
            return Err(PublicError::validation(
                FEED,
                format!("duplicate club card: {:?}", bounded_name(&club.name)),
            ));
        }
        clubs.push(club);
    }
    Ok(ClubsFeed {
        source,
        clubs,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dormant_since_i32_extremes_are_refused_not_overflowed() {
        for printed in [
            "dormant-since:2147483647",
            "dormant-since:-2147483648",
            "dormant-since:99999999999999999999",
        ] {
            let body = format!(
                "Source: Mock [MOCK]\nPublished: 2099-07-01\n\
                 Mock Club | Technical | {printed} | |\n"
            );
            assert!(parse_clubs(&body, 0).is_err(), "{printed}");
        }
    }

    #[test]
    fn double_spaced_repeat_is_the_same_club_card() {
        // Extraction double-spacing on the repeated card bypassed
        // the exact-text duplicate check and rendered it twice.
        let duplicate = parse_clubs(
            "Source: Mock [MOCK]\nPublished: 2099-07-01\n\
             Mock Coding Club | Technical | active | |\n\
             Mock  Coding  Club | Technical | active | |\n",
            0,
        );
        assert!(duplicate.is_err(), "double-spaced duplicate refused");
    }
}
