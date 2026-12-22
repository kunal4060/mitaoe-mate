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

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, check_row_width, duplicate_key, duplicate_url_key, is_iso_date, is_safe_https_url,
    opt_cell, parse_flexible_date, parse_rupees_to_paise, require_cell, source_stamp, split_feed,
    valid_comma_grouping,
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
    /// The parsed bounds when they have the parser's shape: both
    /// present, ordered, non-negative minimum, positive maximum. A
    /// corrupt deserialised band (one-sided, reversed, negative,
    /// zero) has no usable bounds — it must not filter or count as
    /// a disclosed salary.
    fn valid_bounds(&self) -> Option<(i64, i64)> {
        match (self.min_paise_per_annum, self.max_paise_per_annum) {
            (Some(min), Some(max)) if min >= 0 && max > 0 && min <= max => Some((min, max)),
            _ => None,
        }
    }

    /// True when the listing prints no band (`Not disclosed`, `-`, …),
    /// or its stored bounds are not a usable band.
    pub fn is_undisclosed(&self) -> bool {
        self.valid_bounds().is_none()
    }
}

/// Parses a printed salary band. Accepted: `₹6-9 LPA`, `6–9 LPA`
/// (en/em dash, U+2212 minus or a Unicode hyphen as the range
/// separator), `₹6-9 LPA (CTC)`,
/// `₹6.5 LPA`, `INR 6.5 LPA`, `6,5 LPA` (decimal comma),
/// `Rs 600000 - 900000 per annum`, `600000 per year` / `/annum` /
/// `/yr`,
/// `₹50,000 per month` / `per-month` / `/mo` (annualised ×12),
/// `50k per month` / `50-70k per month` (k = thousand) and
/// `1.2 crore` / `80 lakh - 1.2 crore` (crore = 100 lakh; `Cr`
/// likewise), and mixed-unit
/// ranges whose ends each carry their own marker (`6 LPA - 900000`,
/// `50000 per month - 900000 per annum`, `50000 per month - 9
/// LPA`): unit and period are read per end, never smeared across
/// the range. A trailing marker still scopes a bare first end
/// (`6-9 LPA`, `50000-75000 per month`, `6 lakh - 9 lakh per
/// month`), but a leading marker scopes only its own end, so an
/// unmarked second end is plain rupees per annum. `6 LPA per
/// month` is contradictory — LPA already means lakhs per annum —
/// so it stays unparsed, unlike `0.5 lakh per month`, which
/// annualises; one end carrying both monthly and annual markers
/// likewise stays unparsed. Anything else keeps the verbatim text
/// with no parsed bounds — never a guessed number.
pub fn parse_salary_band(raw: &str) -> SalaryBand {
    let verbatim = raw.trim().to_string();
    // A printed band is short; the unit-stripping below makes a dozen
    // passes over the text, so long feed text keeps its verbatim form
    // with no parsed bounds instead of paying that per row.
    if verbatim.len() > 128 {
        return SalaryBand {
            verbatim,
            min_paise_per_annum: None,
            max_paise_per_annum: None,
        };
    }
    // Collapse every whitespace run (tabs, NBSPs from PDF extraction,
    // double spaces) to one space before marker matching: the marker
    // checks below look for `per month` / ` to ` verbatim, so
    // `per\u{a0}month` or `per\tmonth` would otherwise lose its
    // period and stay unparsed. The verbatim text is untouched.
    let mut lower = verbatim
        .to_ascii_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    // One sentence-ending period after a word/parenthesis
    // (`6-9 LPA.`, `50k per month.`, `6-9 LPA (CTC).`) is print
    // punctuation, not part of the band: left in, it broke the
    // suffix/marker stripping and a disclosed salary counted as
    // undisclosed. A period after a digit (`6.`) stays, as the
    // malformed print it is.
    if lower.ends_with('.')
        && lower
            .chars()
            .nth_back(1)
            .is_some_and(|c| c.is_ascii_alphabetic() || c == ')')
    {
        lower.pop();
    }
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
    // Split the range before reading any marker, so each end's unit
    // and period are its own: reading them off the whole band
    // smeared one end's marker over the other, turning
    // `6 LPA - 900000` into a 900000-lakh maximum and annualising
    // the `900000 per annum` in `50000 per month - 900000 per
    // annum` a second time. `6 to 9 LPA` is the same range in words.
    // Hyphenated period markers are one marker, not a range: without
    // this, `50000 per-month` split into the fake range
    // `50000 per` / `month` and stayed unparsed. The U+2212 minus
    // and the Unicode hyphens (U+2010/U+2011, figure dash U+2012,
    // horizontal bar U+2015) PDF extraction emits are range
    // separators like the en/em dash; left in, `6\u{2011}9 LPA`
    // was one unreadable end and lost its bounds.
    let ranged = lower
        .replace(
            [
                '–', '—', '\u{2212}', '\u{2010}', '\u{2011}', '\u{2012}', '\u{2015}',
            ],
            "-",
        )
        .replace("per-month", "per month")
        .replace("per-annum", "per annum")
        .replace("per-year", "per year")
        .replace(" to ", "-");
    let ends: Option<Vec<BandEnd>> = ranged.split('-').map(parse_band_end).collect();
    let bounds: Vec<Option<i64>> = match ends.as_deref() {
        Some([only]) => vec![only.amount(only.unit, only.period)],
        Some([first, second]) => {
            // A trailing marker scopes the whole range only where
            // the first end left that aspect unmarked in a way the
            // marker can complete: a bare first end (`6-9 LPA`,
            // `50000-75000 per month`) takes the trailing unit and
            // period, and a lakh first end takes a trailing period
            // from a lakh second end (`6 lakh - 9 lakh per month`).
            // A first end that already marked its period is plain
            // rupees in that period, so the trailing unit never
            // reaches it (`50000 per month - 9 LPA`), and differing
            // units keep their own periods (`6 lakh - 75000 per
            // month`). A leading marker never scopes forward: an
            // unmarked second end is plain rupees per annum
            // (`6 LPA - 900000`, `50000 per month - 900000`).
            let first_unit = first.unit.or(if first.period.is_none() {
                second.unit
            } else {
                None
            });
            let first_period =
                first
                    .period
                    .or(if first.unit.is_none() || first.unit == second.unit {
                        second.period
                    } else {
                        None
                    });
            vec![
                first.amount(first_unit, first_period),
                second.amount(second.unit, second.period),
            ]
        }
        // More than two ends, or an end whose own markers conflict.
        _ => Vec::new(),
    };
    let (min, max) = match bounds.as_slice() {
        // A zero band (`0 LPA`, `₹0 per month`) is not a disclosed
        // salary: keeping it made `is_undisclosed()` false and let
        // `jobs_reaching(0)` count it as a real band. A `0-9 LPA`
        // range keeps its (real) maximum.
        [Some(only)] if *only > 0 => (Some(*only), Some(*only)),
        [Some(lo), Some(hi)] if lo <= hi && *hi > 0 => (Some(*lo), Some(*hi)),
        // A reversed band (`9-6 LPA`) is a print/parse error: keep the
        // verbatim text with no bounds rather than silently swapping
        // it into a band the source never printed.
        _ => (None, None),
    };
    SalaryBand {
        verbatim,
        min_paise_per_annum: min,
        max_paise_per_annum: max,
    }
}

/// The unit one band end printed, when it printed one. No unit is
/// plain rupees; `Lpa` additionally fixes the period to annual.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BandUnit {
    Lakh,
    Lpa,
    Crore,
    Thousand,
}

impl BandUnit {
    /// Paise in one hundredth of the unit (the scaled-amount parser
    /// works in hundredths, so `6.5` is 650 of these): a hundredth
    /// of a lakh is ₹1,000, of a crore ₹1,00,000, of a thousand ₹10.
    fn paise_per_hundredth(self) -> i64 {
        match self {
            BandUnit::Lakh | BandUnit::Lpa => 100_000,
            BandUnit::Crore => 10_000_000,
            BandUnit::Thousand => 1_000,
        }
    }
}

/// The period one band end printed, when it printed one. No period
/// is per annum, the band's own basis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BandPeriod {
    Monthly,
    Annual,
}

/// One end of a band: its numeric text with unit words stripped,
/// plus the unit and period that end itself printed.
struct BandEnd {
    numeric: String,
    unit: Option<BandUnit>,
    period: Option<BandPeriod>,
}

impl BandEnd {
    /// This end annualised under the resolved unit and period.
    fn amount(&self, unit: Option<BandUnit>, period: Option<BandPeriod>) -> Option<i64> {
        parse_band_amount(&self.numeric, unit, period == Some(BandPeriod::Monthly))
    }
}

/// Reads one band end's own markers and strips its unit words.
/// `None` when the end contradicts itself: LPA is already per
/// annum, so a monthly marker alongside it (`6 LPA per month`)
/// cannot be annualised ×12, and monthly alongside an annual
/// marker (`50000 per month per annum`) has no readable period. A
/// plain lakh figure (`0.5 lakh per month`) has no such clash and
/// still annualises.
fn parse_band_end(raw: &str) -> Option<BandEnd> {
    let has_lpa = raw.contains("lpa");
    // Word-boundary monthly/annual markers only: a bare substring
    // "pm"/"pa" would false-positive on unrelated text. The slash
    // abbreviations are the counterparts of the accepted `/month`
    // and `/year`: without them an unambiguous `50000/mo`,
    // `600000/annum`, `600000/yr`, a spaced `50000 / month`, or
    // `p.m`/`p.a` without the final dot stayed unparsed, and
    // `50000 /mo /yr` was not read as the contradiction it is.
    let is_monthly = raw.contains("per month")
        || raw.contains("/month")
        || raw.contains("/ month")
        || raw.contains("/mo")
        || raw.contains("/ mo")
        || raw.contains("monthly")
        || raw.contains("p.m")
        || raw
            .split_whitespace()
            .any(|word| matches!(word, "pm" | "mo"));
    // `per year` / `/year` / `annually` / `yearly` are the annual
    // counterparts of the accepted `per month` / `/month` / `monthly`:
    // without them an unambiguous `600000 per year` stayed unparsed,
    // and `per month per year` was not read as the contradiction it is.
    let is_annual = raw.contains("per annum")
        || raw.contains("per year")
        || raw.contains("/annum")
        || raw.contains("/ annum")
        || raw.contains("/year")
        || raw.contains("/ year")
        || raw.contains("/yr")
        || raw.contains("/ yr")
        || raw.contains("annually")
        || raw.contains("yearly")
        || raw.contains("p.a")
        || raw
            .split_whitespace()
            .any(|word| matches!(word, "pa" | "yr"));
    if (has_lpa && is_monthly) || (is_monthly && is_annual) {
        return None;
    }
    let mut numeric = raw.to_string();
    // Longest markers first where one is a prefix of another
    // (`per month` before `per mo`, `/month` before `/mo`,
    // `p.m.` before `p.m`), or stripping the short form first
    // would leave the long form's tail (`nth`) behind. `(ctc)`
    // before `ctc`, or the parentheses stayed and the ordinary
    // `6-9 LPA (CTC)` print lost its bounds.
    for word in [
        "lpa",
        "lakhs",
        "lakh",
        "crores",
        "crore",
        "per annum",
        "per year",
        "per yr",
        "/annum",
        "/ annum",
        "/year",
        "/ year",
        "/yr",
        "/ yr",
        "annually",
        "yearly",
        "per month",
        "per mo",
        "/month",
        "/ month",
        "/mo",
        "/ mo",
        "monthly",
        "p.a.",
        "p.a",
        "p.m.",
        "p.m",
        "(ctc)",
        "ctc",
    ] {
        numeric = numeric.replace(word, " ");
    }
    // Standalone "pa"/"pm"/"mo"/"yr" tokens only, never inside
    // other words; standalone "k"/"cr" are the thousand/crore units
    // (`50 k per month`, `1.2 cr`), read before they are stripped.
    let standalone_thousand = numeric.split_whitespace().any(|word| word == "k");
    let standalone_crore = numeric.split_whitespace().any(|word| word == "cr");
    let numeric = numeric
        .split_whitespace()
        .filter(|word| !matches!(*word, "pa" | "pm" | "mo" | "yr" | "k" | "cr"))
        .collect::<Vec<_>>()
        .join(" ");
    // Attached unit suffixes (`50k`, `1.2cr`): the suffix is a unit
    // only directly after a digit/decimal/comma, so a word that
    // merely ends in those letters is not one.
    let trimmed = numeric.trim();
    let suffix_after_number = |suffix: &str| {
        trimmed
            .strip_suffix(suffix)
            .and_then(|head| head.chars().last())
            .is_some_and(|c| c.is_ascii_digit() || c == '.' || c == ',')
    };
    let has_lakh = raw.contains("lakh");
    let has_crore = raw.contains("crore") || standalone_crore || suffix_after_number("cr");
    let has_thousand = standalone_thousand || suffix_after_number("k");
    // Two different units on one end (`6 lakh crore`, `50k lakh`)
    // contradict each other like monthly+annual: stripping both
    // words and keeping one scale would invent a number. LPA+lakh
    // is the one redundant pair (same scale, long accepted).
    if (has_crore || has_thousand) && (has_lpa || has_lakh || (has_crore && has_thousand)) {
        return None;
    }
    Some(BandEnd {
        numeric,
        unit: if has_lpa {
            Some(BandUnit::Lpa)
        } else if has_lakh {
            Some(BandUnit::Lakh)
        } else if has_crore {
            Some(BandUnit::Crore)
        } else if has_thousand {
            Some(BandUnit::Thousand)
        } else {
            None
        },
        period: if is_monthly {
            Some(BandPeriod::Monthly)
        } else if is_annual || has_lpa {
            Some(BandPeriod::Annual)
        } else {
            None
        },
    })
}

/// One band end: a scaled figure (`6.5` lakh → ₹6,50,000/yr,
/// `50` k → ₹50,000, `1.2` crore → ₹1,20,00,000) or a plain rupee
/// amount, annualised when monthly.
fn parse_band_amount(raw: &str, unit: Option<BandUnit>, is_monthly: bool) -> Option<i64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if let Some(unit) = unit {
        // Decimal scaled figures without float: "6.5" = 650
        // hundredths of the unit.
        // Commas are never stripped blindly: that turned the decimal
        // comma in "6,5 LPA" into 65 LPA. A comma is grouping only in a
        // valid Indian/western grouping (final group of three, e.g.
        // "6,500"); a lone comma with a 1–2 digit tail cannot be
        // grouping, so it is the fractional separator ("6,5", "6,50").
        // Anything else ("6,5,0", "6,5.5", "6.5,5") is unreadable and
        // keeps no parsed bound rather than a guessed one.
        // The currency marker is a prefix only, as in
        // `parse_rupees_to_paise`: stripping "rs"/"₹" wherever they
        // appear joined the digits around them, turning "6rs5 LPA"
        // into 65 LPA. `text` is already lowercased by the caller,
        // and only one marker is stripped, so a second one (or one
        // between digits) leaves letters the digit check rejects.
        let mut cleaned = text;
        // `inr` included: the plain-rupee path accepts it via
        // `parse_rupees_to_paise`, so `INR 600000` parsed while
        // `INR 6.5 LPA` silently did not.
        for prefix in ["₹", "rs.", "rs", "inr"] {
            if let Some(stripped) = cleaned.strip_prefix(prefix) {
                cleaned = stripped.trim();
                break;
            }
        }
        // The attached unit suffix (`50k`, `1.2cr`), stripped once:
        // a doubled suffix (`50kk`) leaves a letter the digit check
        // below rejects, and an end that inherited its unit from
        // the range's other end simply has no suffix to strip.
        cleaned = match unit {
            BandUnit::Thousand => cleaned.strip_suffix('k').unwrap_or(cleaned).trim(),
            BandUnit::Crore => cleaned.strip_suffix("cr").unwrap_or(cleaned).trim(),
            BandUnit::Lakh | BandUnit::Lpa => cleaned,
        };
        let grouped_whole;
        let (whole_raw, frac_raw) = if let Some((w, f)) = cleaned.split_once('.') {
            // A printed decimal point needs digits after it: `5. LPA`
            // is a malformed print, not 5 LPA (the same rule the
            // rupee and percent parsers apply to `500.` / `50.`).
            if f.is_empty() {
                return None;
            }
            if w.contains(',') {
                if !valid_comma_grouping(w) {
                    return None;
                }
                grouped_whole = w.replace(',', "");
                (grouped_whole.as_str(), f)
            } else {
                (w, f)
            }
        } else if cleaned.contains(',') && valid_comma_grouping(cleaned) {
            grouped_whole = cleaned.replace(',', "");
            (grouped_whole.as_str(), "")
        } else if let Some((w, f)) = cleaned.split_once(',') {
            if f.contains(',') || !(1..=2).contains(&f.len()) {
                return None;
            }
            (w, f)
        } else {
            (cleaned, "")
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
        // Hundredths of the unit → paise at the unit's scale,
        // checked at every step; a monthly scaled figure annualises
        // ×12 like any other monthly band ("0.5 lakh per month" is
        // ₹6 LPA, not 0.5).
        let paise = whole
            .checked_mul(100)?
            .checked_add(frac)?
            .checked_mul(unit.paise_per_hundredth())?;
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
                    .valid_bounds()
                    .is_some_and(|(_, max)| max >= min_paise_per_annum)
            })
            .collect()
    }

    /// Newest first by posted date; undated listings last, feed order
    /// kept within each group. A corrupt non-ISO stored date counts
    /// as undated, never lexicographically "newest" (`zzzz`).
    pub fn newest_first(&self) -> Vec<&AlumniJob> {
        fn posted(job: &AlumniJob) -> Option<&str> {
            // `is_iso_date` tolerates surrounding whitespace, but
            // the comparison must use the trimmed date: a corrupt
            // padded ` 2026-06-01` otherwise sorted below every
            // real date (space < digit) while still counting as
            // dated.
            job.posted_on
                .as_deref()
                .map(str::trim)
                .filter(|date| is_iso_date(date))
        }
        let mut jobs: Vec<&AlumniJob> = self.jobs.iter().collect();
        jobs.sort_by(|a, b| posted(b).cmp(&posted(a)));
        jobs
    }
}

/// A feed-controlled value shortened for an error message: at most
/// 64 chars plus an ellipsis, control/bidi-format characters
/// replaced. Errors are displayed/logged; a title/company/date cell
/// is feed-controlled (8 KiB each), so naming two of them raw put
/// ~16 KiB — newlines and bidi overrides included — into one
/// message. Same rule as the fee parser's `bounded_name`.
fn bounded_name(name: &str) -> String {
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

/// Parses an alumni jobs feed. An empty feed is a layout failure here:
/// a genuinely empty board must arrive as a recognised layout with an
/// explicit empty marker from the adapter, not as a blank body.
pub fn parse_alumni_jobs(text: &str, fetched_at_unix: u64) -> PublicResult<AlumniJobsFeed> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no job rows found"));
    }
    let mut jobs = Vec::new();
    // (title, company, location, salary bounds, posted-on, url).
    type JobKey = (
        String,
        String,
        Option<String>,
        (Option<i64>, Option<i64>),
        Option<String>,
        Option<String>,
    );
    let mut seen_jobs: HashSet<JobKey> = HashSet::new();
    for row in &rows {
        check_row_width(FEED, row, 6)?;
        let posted_on = match opt_cell(row, 4) {
            Some(raw) => Some(parse_flexible_date(&raw).ok_or_else(|| {
                PublicError::layout(
                    FEED,
                    format!("posted-on is not a date: {:?}", bounded_name(&raw)),
                )
            })?),
            None => None,
        };
        let url = opt_cell(row, 5);
        if let Some(url) = &url
            && !is_safe_https_url(url)
        {
            return Err(PublicError::validation(
                FEED,
                "job listing URL is not a safe https URL".to_string(),
            ));
        }
        let job = AlumniJob {
            title: require_cell(FEED, row, 0, "title")?.to_string(),
            company: require_cell(FEED, row, 1, "company")?.to_string(),
            location: opt_cell(row, 2),
            salary: parse_salary_band(require_cell(FEED, row, 3, "salary band")?),
            posted_on,
            url,
        };
        // The same listing printed twice is extraction drift: it
        // renders twice and double-counts in `jobs_reaching`. The
        // same role at a different location/company is a different
        // listing and stays. The salary keys on its parsed bounds,
        // not the verbatim print: `6-9 LPA` and `6–9 LPA` are one
        // band in two dash shapes, and a verbatim key let both
        // copies through.
        if !seen_jobs.insert((
            duplicate_key(&job.title),
            duplicate_key(&job.company),
            job.location.as_deref().map(duplicate_key),
            (
                job.salary.min_paise_per_annum,
                job.salary.max_paise_per_annum,
            ),
            job.posted_on.clone(),
            job.url.as_deref().map(duplicate_url_key),
        )) {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "duplicate job listing: {:?} at {:?}",
                    bounded_name(&job.title),
                    bounded_name(&job.company)
                ),
            ));
        }
        jobs.push(job);
    }
    Ok(AlumniJobsFeed {
        source,
        jobs,
        fetched_at_unix,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inr_prefix_parses_on_lakh_bands_like_plain_rupees() {
        for printed in ["INR 6.5 LPA", "inr 6.5 lakh"] {
            let band = parse_salary_band(printed);
            assert_eq!(band.min_paise_per_annum, Some(65_000_000), "{printed}");
            assert_eq!(band.max_paise_per_annum, Some(65_000_000), "{printed}");
        }
        let range = parse_salary_band("INR 6-9 LPA");
        assert_eq!(range.min_paise_per_annum, Some(60_000_000));
        assert_eq!(range.max_paise_per_annum, Some(90_000_000));
        // A second currency marker between digits is still unreadable.
        assert_eq!(
            parse_salary_band("INR 6 INR 5 LPA").min_paise_per_annum,
            None
        );
    }

    #[test]
    fn sentence_ending_period_does_not_hide_the_band() {
        for printed in ["6-9 LPA.", "6-9 LPA (CTC)."] {
            let band = parse_salary_band(printed);
            assert_eq!(band.min_paise_per_annum, Some(60_000_000), "{printed}");
            assert_eq!(band.max_paise_per_annum, Some(90_000_000), "{printed}");
        }
        assert_eq!(
            parse_salary_band("50k per month.").min_paise_per_annum,
            Some(60_000_000)
        );
        assert_eq!(parse_salary_band("6.").min_paise_per_annum, None);
    }

    #[test]
    fn whitespace_runs_do_not_hide_period_markers() {
        // NBSP / tab / double space from PDF extraction.
        for printed in [
            "₹50,000 per\u{a0}month",
            "₹50,000 per\tmonth",
            "₹50,000 per  month",
            "0.5 lakh per\u{a0}month",
        ] {
            assert_eq!(
                parse_salary_band(printed).min_paise_per_annum,
                Some(60_000_000),
                "{printed:?}"
            );
        }
        let range = parse_salary_band("6\u{a0}to\u{a0}9 LPA");
        assert_eq!(range.min_paise_per_annum, Some(60_000_000));
        assert_eq!(range.max_paise_per_annum, Some(90_000_000));
        // Verbatim text is never rewritten.
        assert_eq!(range.verbatim, "6\u{a0}to\u{a0}9 LPA");
    }

    #[test]
    fn per_year_is_an_annual_marker() {
        for printed in [
            "600000 per year",
            "6 lakh per year",
            "₹6,00,000/year",
            "600000 annually",
            "6 LPA per year",
        ] {
            assert_eq!(
                parse_salary_band(printed).min_paise_per_annum,
                Some(60_000_000),
                "{printed}"
            );
        }
        // Monthly + annual on one end is a contradiction, not a guess.
        assert_eq!(
            parse_salary_band("50000 per month per year").min_paise_per_annum,
            None
        );
    }

    #[test]
    fn zero_band_is_undisclosed_not_a_salary() {
        for printed in ["0 LPA", "₹0 per month", "0-0 LPA", "0 per annum"] {
            let band = parse_salary_band(printed);
            assert_eq!(band.min_paise_per_annum, None, "{printed}");
            assert_eq!(band.max_paise_per_annum, None, "{printed}");
            assert!(band.is_undisclosed(), "{printed}");
        }
        // A range up to a real maximum keeps that maximum.
        let range = parse_salary_band("0-9 LPA");
        assert_eq!(range.min_paise_per_annum, Some(0));
        assert_eq!(range.max_paise_per_annum, Some(90_000_000));
    }

    #[test]
    fn hyphenated_period_and_unicode_minus_are_not_range_splits() {
        // `per-month` was split on its hyphen into a fake range
        // (`50000 per` / `month`) and stayed unparsed; the U+2212
        // minus PDF extraction emits was not a range separator at
        // all. Both are ordinary prints of the accepted shapes.
        for printed in [
            "₹50,000 per-month",
            "50000-75000 per-month",
            "6-9 lakh per-month",
        ] {
            let band = parse_salary_band(printed);
            assert!(band.min_paise_per_annum.is_some(), "{printed}");
        }
        assert_eq!(
            parse_salary_band("₹50,000 per-month").min_paise_per_annum,
            Some(60_000_000)
        );
        assert_eq!(
            parse_salary_band("600000-900000 per-annum").max_paise_per_annum,
            Some(90_000_000)
        );
        assert_eq!(
            parse_salary_band("600000 per-year").min_paise_per_annum,
            Some(60_000_000)
        );
        let unicode_minus = parse_salary_band("6\u{2212}9 LPA");
        assert_eq!(unicode_minus.min_paise_per_annum, Some(60_000_000));
        assert_eq!(unicode_minus.max_paise_per_annum, Some(90_000_000));
        // Verbatim text is never rewritten.
        assert_eq!(unicode_minus.verbatim, "6\u{2212}9 LPA");
    }

    #[test]
    fn period_abbreviations_unicode_hyphens_and_parenthesised_ctc_parse() {
        // Counterparts of the accepted `/month`, `/year`, `p.m.` and
        // `p.a.` prints: slash abbreviations, a spaced slash, and
        // `p.m`/`p.a` without the final dot are the same markers,
        // not unreadable bands.
        for printed in [
            "₹50,000/mo",
            "50000 / month",
            "50000 per mo",
            "50000 mo",
            "50000 p.m",
        ] {
            assert_eq!(
                parse_salary_band(printed).min_paise_per_annum,
                Some(60_000_000),
                "{printed}"
            );
        }
        for printed in [
            "600000/annum",
            "600000 / annum",
            "600000/yr",
            "600000 per yr",
            "600000 yr",
            "600000 p.a",
        ] {
            assert_eq!(
                parse_salary_band(printed).min_paise_per_annum,
                Some(60_000_000),
                "{printed}"
            );
        }
        // Abbreviated markers still contradict each other / LPA.
        for bad in ["50000 /mo /yr", "6 LPA /mo", "50000 p.m p.a"] {
            assert_eq!(parse_salary_band(bad).min_paise_per_annum, None, "{bad}");
        }
        // Unicode hyphens from PDF extraction are range separators,
        // and the ordinary parenthesised `(CTC)` suffix is not part
        // of the number. Verbatim text is never rewritten.
        for printed in [
            "6\u{2010}9 LPA",
            "6\u{2011}9 LPA",
            "6\u{2012}9 LPA",
            "6\u{2015}9 LPA",
            "₹6-9 LPA (CTC)",
        ] {
            let band = parse_salary_band(printed);
            assert_eq!(band.verbatim, printed);
            assert_eq!(band.min_paise_per_annum, Some(60_000_000), "{printed:?}");
            assert_eq!(band.max_paise_per_annum, Some(90_000_000), "{printed:?}");
        }
    }

    #[test]
    fn thousand_and_crore_bands_parse_at_their_own_scale() {
        // `50k per month` and `1.2 crore` are ordinary salary
        // prints; both used to keep the verbatim text with no
        // bounds, so a disclosed salary counted as undisclosed in
        // `jobs_reaching`. k = thousand, crore = 100 lakh.
        for (printed, min, max) in [
            ("₹50k per month", 60_000_000, 60_000_000),
            ("50-70k per month", 60_000_000, 84_000_000),
            ("50k-70k", 5_000_000, 7_000_000),
            ("600k per annum", 60_000_000, 60_000_000),
            ("50.5k per month", 60_600_000, 60_600_000),
            ("1.2 crore", 1_200_000_000, 1_200_000_000),
            ("1.2 Cr", 1_200_000_000, 1_200_000_000),
            ("80 lakh - 1.2 crore", 800_000_000, 1_200_000_000),
            ("1-1.2 crore", 1_000_000_000, 1_200_000_000),
        ] {
            let band = parse_salary_band(printed);
            assert_eq!(band.min_paise_per_annum, Some(min), "{printed}");
            assert_eq!(band.max_paise_per_annum, Some(max), "{printed}");
        }
        // Two units on one end contradict: never strip both and
        // keep one scale. A doubled suffix is not a unit either.
        for bad in ["6 lakh crore", "50k lakh", "1.2 crore k", "50kk per month"] {
            assert_eq!(parse_salary_band(bad).min_paise_per_annum, None, "{bad}");
        }
    }

    #[test]
    fn padded_posted_date_sorts_by_its_date_and_errors_are_bounded() {
        // `is_iso_date` tolerates padding, so the sort compared the
        // padded string and a corrupt ` 2026-06-01` sank below
        // every real date while still counting as dated.
        let job = |title: &str, posted: &str| AlumniJob {
            title: title.to_string(),
            company: "Mock Co".to_string(),
            location: None,
            salary: parse_salary_band("Not disclosed"),
            posted_on: Some(posted.to_string()),
            url: None,
        };
        let feed = AlumniJobsFeed {
            source: SourceStamp {
                source_label: "Mock".to_string(),
                source_url: None,
                published_on: None,
                fetched_at_unix: 0,
            },
            jobs: vec![
                job("older", "2026-01-01"),
                job("padded-newer", " 2026-06-01 "),
            ],
            fetched_at_unix: 0,
        };
        assert_eq!(feed.newest_first()[0].title, "padded-newer");

        // The duplicate error named title+company raw: two 8 KiB
        // feed cells in one displayed/logged message.
        let long = "x".repeat(5_000);
        let text = format!(
            "Source: Mock alumni jobs [MOCK]\n\
             {long} | {long} | Pune | 6-9 LPA | |\n\
             {long} | {long} | Pune | 6-9 LPA | |\n"
        );
        let error = parse_alumni_jobs(&text, 0)
            .expect_err("duplicate listing")
            .to_string();
        assert!(
            error.len() < 300,
            "bounded error, got {} bytes",
            error.len()
        );
    }

    #[test]
    fn salary_dash_shape_does_not_duplicate_a_listing() {
        // `6-9 LPA` vs `6–9 LPA` keyed on the verbatim print, so
        // the repeated listing rendered and counted twice.
        let duplicate = parse_alumni_jobs(
            "Source: Mock [MOCK]\nPublished: 2099-09-01\n\
             Mock Engineer | Mock Co | Pune | 6-9 LPA | 2099-08-28 |\n\
             Mock Engineer | Mock Co | Pune | 6\u{2013}9 LPA | 2099-08-28 |\n",
            0,
        );
        assert!(duplicate.is_err(), "dash-shape duplicate refused");
    }

    #[test]
    fn url_host_case_does_not_duplicate_a_listing() {
        // Scheme/host case and a default port name the same
        // listing; an exact-text URL key let both copies render
        // and double-count in `jobs_reaching`.
        let duplicate = parse_alumni_jobs(
            "Source: Mock [MOCK]\nPublished: 2099-09-01\n\
             Mock Engineer | Mock Co | Pune | 6-9 LPA | 2099-08-28 | https://EXAMPLE.invalid:443/job\n\
             Mock Engineer | Mock Co | Pune | 6-9 LPA | 2099-08-28 | https://example.invalid/job\n",
            0,
        );
        assert!(duplicate.is_err(), "url-case duplicate refused");
        // Decimal-comma band from the shard brief, pinned here:
        // `6,5 LPA` is 6.5 lakh, never 65.
        assert_eq!(
            parse_salary_band("6,5 LPA").min_paise_per_annum,
            Some(65_000_000)
        );
    }

    #[test]
    fn corrupt_bounds_and_dates_do_not_filter_or_sort_as_real() {
        // A deserialised/corrupt band bypasses the parser's
        // both-or-none, ordered, positive-maximum shape: one-sided,
        // reversed, negative and zero bands are undisclosed, never a
        // disclosed salary `jobs_reaching` can count, and a non-ISO
        // posted date sorts with the undated listings, not first.
        let job =
            |title: &str, min: Option<i64>, max: Option<i64>, posted: Option<&str>| AlumniJob {
                title: title.to_string(),
                company: "Mock Co".to_string(),
                location: None,
                salary: SalaryBand {
                    verbatim: "corrupt".to_string(),
                    min_paise_per_annum: min,
                    max_paise_per_annum: max,
                },
                posted_on: posted.map(str::to_string),
                url: None,
            };
        let feed = AlumniJobsFeed {
            source: SourceStamp {
                source_label: "Mock".to_string(),
                source_url: None,
                published_on: None,
                fetched_at_unix: 0,
            },
            jobs: vec![
                job("one-sided", Some(60_000_000), None, Some("zzzz")),
                job("reversed", Some(90_000_000), Some(60_000_000), None),
                job("negative", Some(-5), Some(-1), Some("2026-01-01")),
                job("zero", Some(0), Some(0), Some("2026-06-01")),
                job(
                    "real",
                    Some(60_000_000),
                    Some(90_000_000),
                    Some("2026-03-01"),
                ),
            ],
            fetched_at_unix: 0,
        };
        for corrupt in &feed.jobs[..4] {
            assert!(corrupt.salary.is_undisclosed(), "{}", corrupt.title);
        }
        assert!(!feed.jobs[4].salary.is_undisclosed());
        let reaching = feed.jobs_reaching(0);
        assert_eq!(reaching.len(), 1);
        assert_eq!(reaching[0].title, "real");
        // Newest real date first; the `zzzz` non-date is undated, last
        // group, never lexicographically "newest".
        let ordered: Vec<&str> = feed
            .newest_first()
            .iter()
            .map(|j| j.title.as_str())
            .collect();
        assert_eq!(ordered[0], "zero");
        assert_eq!(ordered[1], "real");
        assert_eq!(ordered[2], "negative");
        assert!(ordered[3..].contains(&"one-sided"));
    }
}
