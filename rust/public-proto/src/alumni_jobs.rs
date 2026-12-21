//! Alumni jobs feed (PLAN.md P8).
//!
//! The `alumni` subdomain (one of only two MITAOE subdomains, verified
//! 21 Dec 2026) carries a public jobs feed with salary bands. Listings
//! are shown **as printed** — role, company and salary band verbatim,
//! with source + date — and there is no apply-in-app shape: tapping a
//! listing opens the alumni site.
//!
//! Line format (see [`crate::common`]): headers `Source:`,
//! `Published:`, then rows
//! `title | company | location | salary-band | posted-on | url`
//! (`location`, `posted-on`, `url` optional; `salary-band` may be
//! `Not disclosed`).

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, opt_cell, parse_flexible_date, parse_rupees_to_paise, require_cell, source_stamp,
    split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "alumni-jobs";

/// A salary band exactly as printed, with parsed annual bounds alongside
/// when the print is readable. The verbatim text is what renders; the
/// parsed bounds only power filtering/sorting, so an unreadable band
/// loses nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalaryBand {
    pub verbatim: String,
    pub min_paise_per_annum: Option<i64>,
    pub max_paise_per_annum: Option<i64>,
}

impl SalaryBand {
    /// True when the listing prints no band (`Not disclosed`, `-`, …).
    pub fn is_undisclosed(&self) -> bool {
        self.min_paise_per_annum.is_none() && self.max_paise_per_annum.is_none()
    }
}

/// Parses a printed salary band. Accepted: `₹6-9 LPA`, `6–9 LPA`,
/// `₹6.5 LPA`, `Rs 600000 - 900000 per annum`, `₹50,000 per month`
/// (annualised ×12). Anything else keeps the verbatim text with no
/// parsed bounds — never a guessed number.
pub fn parse_salary_band(raw: &str) -> SalaryBand {
    let verbatim = raw.trim().to_string();
    let lower = verbatim.to_ascii_lowercase();
    let undisclosed = matches!(
        lower.as_str(),
        "" | "-" | "not disclosed" | "undisclosed" | "n/a" | "na"
    );
    if undisclosed {
        return SalaryBand {
            verbatim,
            min_paise_per_annum: None,
            max_paise_per_annum: None,
        };
    }
    let is_lpa = lower.contains("lpa") || lower.contains("lakh");
    // Word-boundary monthly markers only: a bare substring "pm" would
    // false-positive on unrelated text.
    let is_monthly = lower.contains("per month")
        || lower.contains("/month")
        || lower.contains("monthly")
        || lower.contains("p.m.")
        || lower.split_whitespace().any(|word| word == "pm");
    // Strip unit words, then split the numeric range.
    let mut numeric = lower.clone();
    for word in [
        "lpa",
        "lakhs",
        "lakh",
        "per annum",
        "per month",
        "/month",
        "p.a.",
        "p.m.",
        "ctc",
    ] {
        numeric = numeric.replace(word, " ");
    }
    // Standalone "pa"/"pm" tokens only, never inside other words.
    let numeric = numeric
        .split_whitespace()
        .filter(|word| !matches!(*word, "pa" | "pm"))
        .collect::<Vec<_>>()
        .join(" ");
    let numeric = numeric.replace(['–', '—'], "-");
    let bounds: Vec<Option<i64>> = numeric
        .split('-')
        .map(|part| parse_band_amount(part, is_lpa, is_monthly))
        .collect();
    let (min, max) = match bounds.as_slice() {
        [Some(only)] => (Some(*only), Some(*only)),
        [Some(lo), Some(hi)] if lo <= hi => (Some(*lo), Some(*hi)),
        [Some(lo), Some(hi)] => (Some(*hi), Some(*lo)),
        _ => (None, None),
    };
    SalaryBand {
        verbatim,
        min_paise_per_annum: min,
        max_paise_per_annum: max,
    }
}

/// One band end: an LPA figure (`6.5` → ₹6,50,000/yr) or a plain rupee
/// amount, annualised when monthly.
fn parse_band_amount(raw: &str, is_lpa: bool, is_monthly: bool) -> Option<i64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if is_lpa {
        // Decimal lakhs without float: "6.5" = 650 hundredths of a lakh.
        let cleaned = text
            .replace(['₹', ','], "")
            .replace("rs.", "")
            .replace("rs", "");
        let cleaned = cleaned.trim();
        let (whole_raw, frac_raw) = match cleaned.split_once('.') {
            Some((w, f)) => (w, f),
            None => (cleaned, ""),
        };
        if whole_raw.is_empty()
            || !whole_raw.chars().all(|c| c.is_ascii_digit())
            || frac_raw.len() > 2
            || !frac_raw.chars().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        let whole: i64 = whole_raw.parse().ok()?;
        let frac: i64 = match frac_raw.len() {
            0 => 0,
            1 => frac_raw.parse::<i64>().ok()? * 10,
            _ => frac_raw.parse().ok()?,
        };
        // Hundredths of a lakh → rupees (×1000) → paise (×100), checked
        // at every step; a monthly lakh figure annualises ×12 like any
        // other monthly band ("0.5 lakh per month" is ₹6 LPA, not 0.5).
        let paise = whole
            .checked_mul(100)?
            .checked_add(frac)?
            .checked_mul(100_000)?;
        return if is_monthly {
            paise.checked_mul(12)
        } else {
            Some(paise)
        };
    }
    let paise = parse_rupees_to_paise(text)?;
    if is_monthly {
        paise.checked_mul(12)
    } else {
        Some(paise)
    }
}

/// One alumni job listing, as printed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlumniJob {
    pub title: String,
    pub company: String,
    pub location: Option<String>,
    pub salary: SalaryBand,
    /// ISO date the listing was posted, when printed.
    pub posted_on: Option<String>,
    /// Link back to the alumni site listing (open, never apply in-app).
    pub url: Option<String>,
}

/// A parsed alumni jobs feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlumniJobsFeed {
    pub source: SourceStamp,
    pub jobs: Vec<AlumniJob>,
    pub fetched_at_unix: u64,
}

impl AlumniJobsFeed {
    /// Listings whose band reaches at least `min_paise_per_annum`
    /// (undisclosed bands excluded — unknown is not "enough").
    pub fn jobs_reaching(&self, min_paise_per_annum: i64) -> Vec<&AlumniJob> {
        self.jobs
            .iter()
            .filter(|j| {
                j.salary
                    .max_paise_per_annum
                    .is_some_and(|max| max >= min_paise_per_annum)
            })
            .collect()
    }

    /// Newest first by posted date; undated listings last, feed order
    /// kept within each group.
    pub fn newest_first(&self) -> Vec<&AlumniJob> {
        let mut jobs: Vec<&AlumniJob> = self.jobs.iter().collect();
        jobs.sort_by(|a, b| b.posted_on.cmp(&a.posted_on));
        jobs
    }
}

/// Parses an alumni jobs feed. An empty feed is a layout failure here:
/// a genuinely empty board must arrive as a recognised layout with an
/// explicit empty marker from the adapter, not as a blank body.
pub fn parse_alumni_jobs(text: &str, fetched_at_unix: u64) -> PublicResult<AlumniJobsFeed> {
    let (headers, rows) = split_feed(text);
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no job rows found"));
    }
    let mut jobs = Vec::new();
    for row in &rows {
        let posted_on = match opt_cell(row, 4) {
            Some(raw) => Some(parse_flexible_date(&raw).ok_or_else(|| {
                PublicError::layout(FEED, format!("posted-on is not a date: {raw:?}"))
            })?),
            None => None,
        };
        jobs.push(AlumniJob {
            title: require_cell(FEED, row, 0, "title")?.to_string(),
            company: require_cell(FEED, row, 1, "company")?.to_string(),
            location: opt_cell(row, 2),
            salary: parse_salary_band(require_cell(FEED, row, 3, "salary band")?),
            posted_on,
            url: opt_cell(row, 5),
        });
    }
    Ok(AlumniJobsFeed {
        source,
        jobs,
        fetched_at_unix,
    })
}
