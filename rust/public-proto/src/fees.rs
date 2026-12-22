//! Fee calculator, read-only (PLAN.md P6).
//!
//! The public FY 2026-27 fee figure is **₹2,12,737** (verified, second
//! pass 21 Dec 2026). It feeds only this calculator as a labelled
//! reference estimate: the student's ERP-printed balance (erp-proto E7)
//! is truth, there is no public fee portal, and **paying is not a
//! feature anywhere** — this module deliberately has no payment type,
//! no gateway and no "pay now" shape.
//!
//! The component/category breakdown is **parsed from the published fee
//! structure**, never invented here: until a real structure is captured
//! the only breakdown in this repo is the MOCK fixture's, labelled as
//! such. Category-wise payable amounts likewise come from the parsed
//! structure; the calculator applies a printed concession percentage
//! only when the structure prints one, and refuses a category the
//! structure does not list rather than guessing a concession.
//!
//! Line format (see [`crate::common`]): headers `Source:`,
//! `Published:` (mandatory), `Academic-Year:` (shape-validated when
//! printed, as in the mess feed), `Total:` (as printed),
//! optional `Scholarships-Url:` (MahaDBT 2.0 link-out), then rows
//! `component | name | amount` and
//! `category | name | payable | concession-percent | note`
//! (`payable` may be empty when only a concession percent is printed,
//! and vice versa; at least one of the two is required).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, academic_year_start, check_row_width, duplicate_key, format_inr, is_iso_date,
    is_safe_https_url, opt_cell, parse_rupees_to_paise, require_cell, source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "fees";

/// FY 2026-27 reference total, ₹2,12,737 in paise (verified 21 Dec 2026,
/// PLAN.md §3b/P6). A reference for the calculator's label — a parsed
/// structure's own printed total is what gets calculated from, and the
/// ERP balance wins over both.
pub const REFERENCE_FY_2026_27_TOTAL_PAISE: i64 = 21_273_700;
pub const REFERENCE_FY_2026_27_LABEL: &str = "FY 2026-27";

/// Shown with every estimate, verbatim.
pub const ESTIMATE_DISCLAIMER: &str =
    "Estimate from the published fee structure. Your ERP fee balance is the final amount.";

/// One printed component of the fee (tuition, development, …) exactly as
/// the structure names it. Names are never assumed in code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeComponent {
    pub name: String,
    pub amount_paise: i64,
}

/// One category row as printed: the payable amount for the category
/// and/or its concession percent (basis points, so 50% = 5000 — no
/// float money maths anywhere).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeCategoryRow {
    pub category: String,
    pub payable_paise: Option<i64>,
    pub concession_basis_points: Option<u32>,
    pub note: Option<String>,
}

/// A parsed published fee structure, source- and date-stamped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeStructure {
    pub academic_year: Option<String>,
    /// Total as printed by the source, in paise.
    pub total_paise: i64,
    pub components: Vec<FeeComponent>,
    pub categories: Vec<FeeCategoryRow>,
    /// Scholarships link-out (MahaDBT 2.0) when the source prints one.
    /// A link to open, never an in-app application.
    pub scholarships_url: Option<String>,
    pub source: SourceStamp,
    pub fetched_at_unix: u64,
}

/// The calculator's answer: always labelled an estimate, always carrying
/// its source stamp. There is no field here a payment could attach to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeEstimate {
    pub category: String,
    pub amount_paise: i64,
    pub amount_label: String,
    pub academic_year: Option<String>,
    pub disclaimer: String,
    pub source: SourceStamp,
}

impl FeeStructure {
    /// Sum of the printed components, when components were published.
    /// `None` when no components were published, when a component is
    /// negative (the parser never prints one; a corrupt deserialised
    /// structure must not pair a negative component with an
    /// over-total one so the sum still "matches"), or when the sum
    /// overflows `i64` (checked, never saturated: a saturating sum
    /// clamped to `i64::MAX` would falsely match a printed total of
    /// `i64::MAX` even though the true sum is larger).
    pub fn components_total_paise(&self) -> Option<i64> {
        if self.components.is_empty() || self.components.iter().any(|c| c.amount_paise < 0) {
            return None;
        }
        self.components
            .iter()
            .try_fold(0i64, |acc, c| acc.checked_add(c.amount_paise))
    }

    /// True when printed components sum exactly to the printed total.
    /// `None` when no components were published (nothing to check);
    /// `Some(false)` when the component sum overflows `i64`, since an
    /// unrepresentable sum cannot equal the printed total.
    pub fn components_sum_matches_total(&self) -> Option<bool> {
        if self.components.is_empty() {
            return None;
        }
        Some(
            self.components_total_paise()
                .is_some_and(|sum| sum == self.total_paise),
        )
    }

    /// Category names the structure actually lists, as printed.
    pub fn category_names(&self) -> Vec<&str> {
        self.categories
            .iter()
            .map(|c| c.category.as_str())
            .collect()
    }

    /// Read-only estimate for one printed category. A printed payable
    /// amount wins; otherwise the printed concession percent is applied
    /// to the printed total. An unlisted category is an error, never a
    /// guessed concession.
    pub fn estimate(&self, category: &str) -> PublicResult<FeeEstimate> {
        // A deserialised/corrupt structure must not produce a negative
        // or over-total "estimate": validate the money before maths.
        if self.total_paise <= 0 {
            return Err(PublicError::validation(
                FEED,
                "printed fee total is not positive".to_string(),
            ));
        }
        // The academic year and source stamp ride onto the estimate
        // as its currency/source label, so a corrupt deserialised
        // structure must not label an estimate with a malformed year,
        // a missing/non-date publication stamp (the parser makes
        // `Published:` mandatory for fees), an empty/control/bidi
        // source label, or an unsafe source URL the parser would
        // have refused.
        if self
            .academic_year
            .as_deref()
            .is_some_and(|year| academic_year_start(year).is_none())
            || !self.source.published_on.as_deref().is_some_and(|date| {
                // `is_iso_date` tolerates surrounding whitespace; the
                // parser never prints it, and a padded stamp would
                // ride onto the estimate's display line as-is.
                is_iso_date(date) && date.trim() == date
            })
            || self.source.source_label.trim().is_empty()
            || self.source.source_label.chars().count() > 256
            || self.source.source_label.chars().any(|c| {
                // The same set `source_stamp` refuses: this guard
                // missed the Arabic letter mark, the Mongolian vowel
                // separator and the bidi isolates, so a corrupt copy
                // could label an estimate with a stamp the parser
                // would never have accepted.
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
            || self
                .source
                .source_url
                .as_deref()
                .is_some_and(|url| !is_safe_https_url(url))
            // The scholarships link-out is validated by the parser;
            // a corrupt copy must not carry a payment/unsafe URL
            // past an estimate that vouches for the structure.
            || self
                .scholarships_url
                .as_deref()
                .is_some_and(|url| !is_safe_https_url(url))
        {
            return Err(PublicError::validation(
                FEED,
                "fee structure carries a malformed year or source stamp".to_string(),
            ));
        }
        // The parser refuses a structure whose printed components do
        // not sum to the printed total ("shown to nobody"); a corrupt
        // deserialised copy must not bypass that by estimating from
        // the total anyway. No components stays allowed: the total
        // alone is a published shape.
        if self.components_sum_matches_total() == Some(false) {
            return Err(PublicError::validation(
                FEED,
                "fee components do not sum to the printed total".to_string(),
            ));
        }
        // Duplicate matching categories (parser-refused, but possible
        // in a corrupt deserialised structure) are ambiguous: never
        // silently resolve to the first row's amount.
        // Whitespace-collapsed compare, as the parser's duplicate
        // guard now keys: a category printed with extraction
        // double-spacing must still match its single-spaced query,
        // and two corrupt rows differing only in spacing are the
        // ambiguous duplicate the check below refuses. Word-wise,
        // so a corrupt over-long category name is never copied to
        // compare it.
        let wanted: Vec<&str> = category.split_whitespace().collect();
        let mut matches = self.categories.iter().filter(|c| {
            // An empty query matches nothing: it used to match a
            // corrupt whitespace-only category name and estimate
            // from it. Word compare is Unicode case-insensitive,
            // as the parser's duplicate key already is: an
            // ASCII-only compare missed `CAFÉ` for `café` while
            // the duplicate guard treated them as one category.
            if wanted.is_empty() {
                return false;
            }
            let mut words = c.category.split_whitespace();
            wanted.iter().all(|word| {
                words
                    .next()
                    .is_some_and(|printed| eq_unicode_lowercase(printed, word))
            }) && words.next().is_none()
        });
        let row = matches.next().ok_or_else(|| {
            // Errors are displayed/logged: joining every listed name
            // poured the whole (feed-controlled, up to 10k rows of
            // 8 KiB cells) category list into one message. Name the
            // first few, bounded, and count the rest.
            let names = self.category_names();
            let mut listed = names
                .iter()
                .take(8)
                .map(|name| bounded_name(name))
                .collect::<Vec<_>>()
                .join(", ");
            if names.len() > 8 {
                listed.push_str(&format!(", and {} more", names.len() - 8));
            }
            PublicError::InvalidArgument(format!(
                "category {:?} is not in the published fee structure (listed: {listed})",
                bounded_name(category)
            ))
        })?;
        if matches.next().is_some() {
            return Err(PublicError::validation(
                FEED,
                format!("category {:?} is listed twice", bounded_name(&row.category)),
            ));
        }
        if row
            .payable_paise
            .is_some_and(|payable| !(0..=self.total_paise).contains(&payable))
            || row.concession_basis_points.is_some_and(|bp| bp > 10_000)
        {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "category {:?} prints an out-of-range amount",
                    bounded_name(&row.category)
                ),
            ));
        }
        let amount_paise = match (row.payable_paise, row.concession_basis_points) {
            (Some(payable), _) => payable,
            (None, Some(basis_points)) => {
                // total * (10000 - bp) / 10000, rounded to the nearest paise.
                // i128 intermediate: a corrupt/huge printed total must
                // not overflow-panic or wrap into a wrong estimate.
                let keep = i128::from(10_000_u32.saturating_sub(basis_points));
                let amount = (i128::from(self.total_paise) * keep + 5_000) / 10_000;
                i64::try_from(amount).map_err(|_| {
                    PublicError::validation(FEED, "fee estimate out of range".to_string())
                })?
            }
            (None, None) => {
                return Err(PublicError::validation(
                    FEED,
                    format!(
                        "category {:?} prints neither a payable amount nor a concession",
                        bounded_name(&row.category)
                    ),
                ));
            }
        };
        Ok(FeeEstimate {
            category: row.category.clone(),
            amount_paise,
            amount_label: format_inr(amount_paise),
            academic_year: self.academic_year.clone(),
            disclaimer: ESTIMATE_DISCLAIMER.to_string(),
            source: self.source.clone(),
        })
    }
}

/// Unicode case-insensitive equality without allocating a
/// lower-cased copy of either side (a corrupt category name is
/// not length-capped).
fn eq_unicode_lowercase(a: &str, b: &str) -> bool {
    let mut a_chars = a.chars().flat_map(char::to_lowercase);
    let mut b_chars = b.chars().flat_map(char::to_lowercase);
    loop {
        match (a_chars.next(), b_chars.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if x == y => {}
            _ => return false,
        }
    }
}

/// Parses a published fee structure. Refuses: no source/date stamp, no
/// printed total, components that do not sum to the printed total (a
/// structure that does not add up is shown to nobody), and category
/// rows with neither payable nor concession.
pub fn parse_fee_structure(text: &str, fetched_at_unix: u64) -> PublicResult<FeeStructure> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, true)?;
    let total_raw = headers.require(FEED, "total")?;
    let total_paise = parse_rupees_to_paise(total_raw).ok_or_else(|| {
        PublicError::layout(
            FEED,
            format!("`Total:` is not an amount: {:?}", bounded_name(total_raw)),
        )
    })?;
    if total_paise <= 0 {
        return Err(PublicError::validation(
            FEED,
            "printed fee total is not positive".to_string(),
        ));
    }
    if rows.is_empty() {
        return Err(PublicError::layout(
            FEED,
            "no component/category rows found",
        ));
    }
    let mut components = Vec::new();
    let mut categories = Vec::new();
    // Duplicate checks via sets, not pairwise O(rows^2) compares on
    // feed-controlled names.
    let mut seen_components: HashSet<String> = HashSet::new();
    let mut seen_categories: HashSet<String> = HashSet::new();
    for row in &rows {
        let row_kind = require_cell(FEED, row, 0, "row kind")?.to_ascii_lowercase();
        match row_kind.as_str() {
            "component" => {
                check_row_width(FEED, row, 3)?;
                let name = require_cell(FEED, row, 1, "component name")?.to_string();
                let amount_raw = require_cell(FEED, row, 2, "component amount")?;
                let amount_paise = parse_rupees_to_paise(amount_raw).ok_or_else(|| {
                    PublicError::layout(
                        FEED,
                        format!(
                            "component {:?} amount is not an amount: {:?}",
                            bounded_name(&name),
                            bounded_name(amount_raw)
                        ),
                    )
                })?;
                if !seen_components.insert(duplicate_key(&name)) {
                    return Err(PublicError::validation(
                        FEED,
                        format!("component {:?} is listed twice", bounded_name(&name)),
                    ));
                }
                components.push(FeeComponent { name, amount_paise });
            }
            "category" => {
                check_row_width(FEED, row, 5)?;
                let category = require_cell(FEED, row, 1, "category name")?.to_string();
                let payable_paise = match opt_cell(row, 2) {
                    Some(raw) => Some(parse_rupees_to_paise(&raw).ok_or_else(|| {
                        PublicError::layout(
                            FEED,
                            format!(
                                "category {:?} payable is not an amount: {:?}",
                                bounded_name(&category),
                                bounded_name(&raw)
                            ),
                        )
                    })?),
                    None => None,
                };
                let concession_basis_points = match opt_cell(row, 3) {
                    Some(raw) => Some(parse_percent_basis_points(&raw).ok_or_else(|| {
                        PublicError::layout(
                            FEED,
                            format!(
                                "category {:?} concession is not a percent: {:?}",
                                bounded_name(&category),
                                bounded_name(&raw)
                            ),
                        )
                    })?),
                    None => None,
                };
                if !seen_categories.insert(duplicate_key(&category)) {
                    return Err(PublicError::validation(
                        FEED,
                        format!("category {:?} is listed twice", bounded_name(&category)),
                    ));
                }
                if payable_paise.is_some_and(|payable| payable > total_paise) {
                    return Err(PublicError::validation(
                        FEED,
                        format!(
                            "category {:?} payable exceeds the printed total",
                            bounded_name(&category)
                        ),
                    ));
                }
                if payable_paise.is_none() && concession_basis_points.is_none() {
                    return Err(PublicError::validation(
                        FEED,
                        format!(
                            "category {:?} prints neither a payable amount nor a concession",
                            bounded_name(&category)
                        ),
                    ));
                }
                categories.push(FeeCategoryRow {
                    category,
                    payable_paise,
                    concession_basis_points,
                    note: opt_cell(row, 4),
                });
            }
            other => {
                return Err(PublicError::layout(
                    FEED,
                    format!(
                        "unknown fee row kind {:?} (expected component/category)",
                        bounded_name(other)
                    ),
                ));
            }
        }
    }
    // A printed academic year rides onto every estimate as its
    // currency label, so a malformed one (`2026-99`, `FY 2026-27`)
    // must not pass as a plausible year — same shape check the mess
    // parser applies. Absent stays absent (the header is optional).
    let academic_year = headers.get("academic-year").map(str::to_string);
    if let Some(year) = academic_year.as_deref()
        && academic_year_start(year).is_none()
    {
        return Err(PublicError::validation(
            FEED,
            format!(
                "`Academic-Year:` {:?} is not a recognisable academic year",
                bounded_name(year)
            ),
        ));
    }
    let structure = FeeStructure {
        academic_year,
        total_paise,
        components,
        categories,
        scholarships_url: match headers.get("scholarships-url") {
            Some(url) if is_safe_https_url(url) => Some(url.to_string()),
            Some(_) => {
                return Err(PublicError::validation(
                    FEED,
                    "`Scholarships-Url:` is not a safe https URL".to_string(),
                ));
            }
            None => None,
        },
        source,
        fetched_at_unix,
    };
    if !structure.components.is_empty() && structure.components_total_paise().is_none() {
        return Err(PublicError::validation(
            FEED,
            "components sum overflows the representable amount range".to_string(),
        ));
    }
    if structure.components_sum_matches_total() == Some(false) {
        return Err(PublicError::validation(
            FEED,
            format!(
                "components sum to {} but the printed total is {}",
                format_inr(structure.components_total_paise().unwrap_or_default()),
                format_inr(structure.total_paise)
            ),
        ));
    }
    Ok(structure)
}

/// A feed/caller-controlled name shortened for an error message:
/// at most 64 chars plus an ellipsis, scanning no further than that
/// however long the name is, with control/bidi-format characters
/// replaced — errors are displayed and logged, so a name must not
/// pour megabytes into one or reorder/inject lines in it. Every
/// error in this module that names a feed-controlled value goes
/// through here; the parser's 8 KiB cell cap alone still allowed
/// ~16 KiB of name+amount in one message, and a corrupt
/// deserialised category name is not capped at all.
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

/// `50`, `50%`, `12.5%` → basis points (5000, 5000, 1250). At most two
/// decimal places; above 100% is refused.
fn parse_percent_basis_points(raw: &str) -> Option<u32> {
    // At most one trailing percent sign: `trim_end_matches('%')` ate
    // every one, so a malformed `50%%` passed as a clean 50%.
    let trimmed = raw.trim();
    let text = trimmed.strip_suffix('%').unwrap_or(trimmed).trim();
    let (whole_raw, frac_raw) = match text.split_once('.') {
        // A printed decimal point needs digits after it: `50.` is a
        // malformed print, not 50%.
        Some((w, f)) if !f.is_empty() => (w, f),
        Some(_) => return None,
        None => (text, ""),
    };
    if whole_raw.is_empty()
        || !whole_raw.chars().all(|c| c.is_ascii_digit())
        || frac_raw.len() > 2
        || !frac_raw.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: u32 = whole_raw.parse().ok()?;
    let frac: u32 = match frac_raw.len() {
        0 => 0,
        1 => frac_raw.parse::<u32>().ok()? * 10,
        _ => frac_raw.parse().ok()?,
    };
    let basis_points = whole.checked_mul(100)?.checked_add(frac)?;
    if basis_points > 10_000 {
        return None;
    }
    Some(basis_points)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(academic_year: Option<&str>) -> String {
        let year = academic_year
            .map(|year| format!("Academic-Year: {year}\n"))
            .unwrap_or_default();
        format!(
            "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n{year}\
             Total: 1000\ncategory | Open | 1000 | |\n"
        )
    }

    #[test]
    fn printed_academic_year_must_be_a_real_academic_year() {
        let ok = parse_fee_structure(&body(Some("2026-27")), 0).expect("valid year parses");
        assert_eq!(ok.academic_year.as_deref(), Some("2026-27"));
        // Absent stays absent: the header is optional.
        let absent = parse_fee_structure(&body(None), 0).expect("no year parses");
        assert_eq!(absent.academic_year, None);
        for bad in ["2026-99", "2026-2028", "FY 2026-27", "next year"] {
            assert!(
                parse_fee_structure(&body(Some(bad)), 0).is_err(),
                "{bad} must be refused"
            );
        }
    }

    #[test]
    fn concession_percent_is_one_percent_sign_and_a_real_fraction() {
        // `trim_end_matches('%')` ate every trailing percent sign, so
        // `50%%` parsed as a clean 50% concession; a trailing dot
        // (`50.`) likewise passed as 50%. Both are malformed prints,
        // refused like any other unreadable percent.
        for bad in ["50%%", "50.", "50.%", ".5%", "50 % %"] {
            let text = format!(
                "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n\
                 Total: 1000\ncategory | Open | | {bad} |\n"
            );
            assert!(
                parse_fee_structure(&text, 0).is_err(),
                "{bad} must be refused"
            );
        }
        for good in ["50", "50%", "50 %", "12.5%", "0%", "100%"] {
            let text = format!(
                "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n\
                 Total: 1000\ncategory | Open | | {good} |\n"
            );
            assert!(parse_fee_structure(&text, 0).is_ok(), "{good} parses");
        }
    }

    #[test]
    fn estimate_refuses_corrupt_duplicate_category_and_bad_stamp() {
        // A deserialised/corrupt structure bypasses the parser's
        // duplicate and stamp checks: two matching categories must not
        // silently resolve to the first, and a malformed academic
        // year / published date / source URL must not ride onto the
        // estimate as its currency/source label.
        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.categories.push(FeeCategoryRow {
            category: "open".to_string(),
            payable_paise: Some(1),
            concession_basis_points: None,
            note: None,
        });
        assert!(structure.estimate("Open").is_err(), "duplicate category");

        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.academic_year = Some("2026-99".to_string());
        assert!(structure.estimate("Open").is_err(), "bad academic year");

        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.source.published_on = Some("not-a-date".to_string());
        assert!(structure.estimate("Open").is_err(), "bad published date");

        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.source.source_url = Some("javascript:alert(1)".to_string());
        assert!(structure.estimate("Open").is_err(), "unsafe source url");

        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.scholarships_url = Some("https://example.invalid/pay".to_string());
        assert!(
            structure.estimate("Open").is_err(),
            "payment scholarships url"
        );

        // `Published:` is mandatory for fees and the source label is
        // guarded in the parser; a corrupt copy missing either must
        // not label an estimate as sourced/dated when it is neither.
        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.source.published_on = None;
        assert!(
            structure.estimate("Open").is_err(),
            "missing published date"
        );

        // A whitespace-padded date is not the stamp the parser prints.
        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.source.published_on = Some(" 2026-04-01 ".to_string());
        assert!(structure.estimate("Open").is_err(), "padded published date");

        // The full set `source_stamp` refuses, including the bidi
        // isolates / Arabic letter mark / Mongolian vowel separator
        // this guard used to miss.
        for label in [
            "",
            "   ",
            "Mock\u{202e}evil",
            "Mock\nlabel",
            "Mock\u{2066}evil",
            "Mock\u{061c}evil",
            "Mock\u{180e}evil",
        ] {
            let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
            structure.source.source_label = label.to_string();
            assert!(
                structure.estimate("Open").is_err(),
                "bad source label {label:?}"
            );
        }
        let mut structure = parse_fee_structure(&body(Some("2026-27")), 0).expect("parses");
        structure.source.source_label = "x".repeat(257);
        assert!(
            structure.estimate("Open").is_err(),
            "over-long source label"
        );

        // Components that do not sum to the total refuse the whole
        // structure in the parser; estimating from the total anyway
        // would bypass that guard on a corrupt copy.
        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        structure.components = vec![FeeComponent {
            name: "Mock A".to_string(),
            amount_paise: 1,
        }];
        assert!(
            structure.estimate("Open").is_err(),
            "component sum mismatch"
        );
    }

    #[test]
    fn unlisted_category_error_is_bounded() {
        // The error used to join every listed category name: a feed
        // with many/long names poured megabytes into a displayed or
        // logged message for one typo'd category.
        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        for index in 0..50 {
            structure.categories.push(FeeCategoryRow {
                category: format!("Mock {index} {}", "x".repeat(500)),
                payable_paise: Some(1),
                concession_basis_points: None,
                note: None,
            });
        }
        let error = structure
            .estimate(&"y".repeat(500))
            .expect_err("unlisted category")
            .to_string();
        assert!(
            error.len() < 1_000,
            "bounded error, got {} bytes",
            error.len()
        );
        assert!(error.contains("more"), "{error}");
    }

    #[test]
    fn every_fee_error_bounds_and_sanitises_feed_controlled_names() {
        // The duplicate/out-of-range errors used to embed the full
        // (corrupt-copy-controlled, uncapped) category name, and the
        // unlisted error joined listed names raw, control/bidi
        // characters included, into a displayed/logged message.
        let long = "x".repeat(5_000);
        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        structure.categories = vec![
            FeeCategoryRow {
                category: long.clone(),
                payable_paise: Some(1),
                concession_basis_points: None,
                note: None,
            },
            FeeCategoryRow {
                category: long.clone(),
                payable_paise: Some(2),
                concession_basis_points: None,
                note: None,
            },
        ];
        let error = structure
            .estimate(&long)
            .expect_err("duplicate category")
            .to_string();
        assert!(
            error.len() < 300,
            "bounded error, got {} bytes",
            error.len()
        );

        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        structure.categories[0].category = "Mock\n\u{202e}evil".to_string();
        let error = structure
            .estimate("Unlisted")
            .expect_err("unlisted category")
            .to_string();
        assert!(!error.contains('\n'), "{error:?}");
        assert!(!error.contains('\u{202e}'), "{error:?}");

        // Parser errors name feed cells (8 KiB each) the same way.
        let text = format!(
            "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n\
             Total: 1000\ncomponent | {long} | not-money\n"
        );
        let error = parse_fee_structure(&text, 0)
            .expect_err("bad component amount")
            .to_string();
        assert!(
            error.len() < 300,
            "bounded error, got {} bytes",
            error.len()
        );
    }

    #[test]
    fn double_spaced_category_is_one_category() {
        // Extraction double-spacing bypassed the duplicate guard
        // (two rows, first silently wins) and missed the
        // single-spaced estimate query for the printed row.
        let duplicate = parse_fee_structure(
            "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n\
             Total: 1000\ncategory | Open  Category | 1000 | |\n\
             category | Open Category | 500 | |\n",
            0,
        );
        assert!(duplicate.is_err(), "double-spaced duplicate refused");

        let structure = parse_fee_structure(
            "Source: Mock fee structure [MOCK]\nPublished: 2026-04-01\n\
             Total: 1000\ncategory | Open  Category | 1000 | |\n",
            0,
        )
        .expect("parses");
        assert_eq!(
            structure
                .estimate("open category")
                .expect("estimate")
                .amount_paise,
            100_000
        );
    }

    #[test]
    fn estimate_category_match_is_unicode_and_empty_matches_nothing() {
        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        structure.categories[0].category = "Mock CAFÉ".to_string();
        assert_eq!(
            structure
                .estimate("mock café")
                .expect("unicode case-insensitive match")
                .amount_paise,
            100_000
        );
        // An empty query must not resolve to a corrupt
        // whitespace-only category row.
        structure.categories[0].category = "   ".to_string();
        assert!(structure.estimate("").is_err(), "empty category query");
        assert!(structure.estimate("   ").is_err(), "blank category query");
    }

    #[test]
    fn negative_component_cannot_make_the_sum_match() {
        // The parser never prints a negative component, but a corrupt
        // deserialised structure could pair one with an over-total
        // component so the arithmetic sum still equals the total.
        let mut structure = parse_fee_structure(&body(None), 0).expect("parses");
        structure.components = vec![
            FeeComponent {
                name: "Mock A".to_string(),
                amount_paise: 150_000,
            },
            FeeComponent {
                name: "Mock B".to_string(),
                amount_paise: -50_000,
            },
        ];
        assert_eq!(structure.components_total_paise(), None);
        assert_eq!(structure.components_sum_matches_total(), Some(false));
    }
}
