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
//! `Published:` (mandatory), `Academic-Year:`, `Total:` (as printed),
//! optional `Scholarships-Url:` (MahaDBT 2.0 link-out), then rows
//! `component | name | amount` and
//! `category | name | payable | concession-percent | note`
//! (`payable` may be empty when only a concession percent is printed,
//! and vice versa; at least one of the two is required).

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, format_inr, opt_cell, parse_rupees_to_paise, require_cell, source_stamp,
    split_feed,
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
    pub fn components_total_paise(&self) -> Option<i64> {
        if self.components.is_empty() {
            return None;
        }
        Some(
            self.components
                .iter()
                .fold(0i64, |acc, c| acc.saturating_add(c.amount_paise)),
        )
    }

    /// True when printed components sum exactly to the printed total.
    /// `None` when no components were published (nothing to check).
    pub fn components_sum_matches_total(&self) -> Option<bool> {
        self.components_total_paise()
            .map(|sum| sum == self.total_paise)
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
        let row = self
            .categories
            .iter()
            .find(|c| c.category.eq_ignore_ascii_case(category.trim()))
            .ok_or_else(|| {
                PublicError::InvalidArgument(format!(
                    "category {category:?} is not in the published fee structure (listed: {})",
                    self.category_names().join(", ")
                ))
            })?;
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
                        row.category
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

/// Parses a published fee structure. Refuses: no source/date stamp, no
/// printed total, components that do not sum to the printed total (a
/// structure that does not add up is shown to nobody), and category
/// rows with neither payable nor concession.
pub fn parse_fee_structure(text: &str, fetched_at_unix: u64) -> PublicResult<FeeStructure> {
    let (headers, rows) = split_feed(text);
    let source = source_stamp(FEED, &headers, fetched_at_unix, true)?;
    let total_raw = headers.require(FEED, "total")?;
    let total_paise = parse_rupees_to_paise(total_raw).ok_or_else(|| {
        PublicError::layout(FEED, format!("`Total:` is not an amount: {total_raw:?}"))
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
    for row in &rows {
        let row_kind = require_cell(FEED, row, 0, "row kind")?.to_ascii_lowercase();
        match row_kind.as_str() {
            "component" => {
                let name = require_cell(FEED, row, 1, "component name")?.to_string();
                let amount_raw = require_cell(FEED, row, 2, "component amount")?;
                let amount_paise = parse_rupees_to_paise(amount_raw).ok_or_else(|| {
                    PublicError::layout(
                        FEED,
                        format!("component {name:?} amount is not an amount: {amount_raw:?}"),
                    )
                })?;
                components.push(FeeComponent { name, amount_paise });
            }
            "category" => {
                let category = require_cell(FEED, row, 1, "category name")?.to_string();
                let payable_paise = match opt_cell(row, 2) {
                    Some(raw) => Some(parse_rupees_to_paise(&raw).ok_or_else(|| {
                        PublicError::layout(
                            FEED,
                            format!("category {category:?} payable is not an amount: {raw:?}"),
                        )
                    })?),
                    None => None,
                };
                let concession_basis_points = match opt_cell(row, 3) {
                    Some(raw) => Some(parse_percent_basis_points(&raw).ok_or_else(|| {
                        PublicError::layout(
                            FEED,
                            format!("category {category:?} concession is not a percent: {raw:?}"),
                        )
                    })?),
                    None => None,
                };
                if categories
                    .iter()
                    .any(|row: &FeeCategoryRow| row.category.eq_ignore_ascii_case(&category))
                {
                    return Err(PublicError::validation(
                        FEED,
                        format!("category {category:?} is listed twice"),
                    ));
                }
                if payable_paise.is_some_and(|payable| payable > total_paise) {
                    return Err(PublicError::validation(
                        FEED,
                        format!("category {category:?} payable exceeds the printed total"),
                    ));
                }
                if payable_paise.is_none() && concession_basis_points.is_none() {
                    return Err(PublicError::validation(
                        FEED,
                        format!(
                            "category {category:?} prints neither a payable amount nor a concession"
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
                    format!("unknown fee row kind {other:?} (expected component/category)"),
                ));
            }
        }
    }
    let structure = FeeStructure {
        academic_year: headers.get("academic-year").map(str::to_string),
        total_paise,
        components,
        categories,
        scholarships_url: headers.get("scholarships-url").map(str::to_string),
        source,
        fetched_at_unix,
    };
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

/// `50`, `50%`, `12.5%` → basis points (5000, 5000, 1250). At most two
/// decimal places; above 100% is refused.
fn parse_percent_basis_points(raw: &str) -> Option<u32> {
    let text = raw.trim().trim_end_matches('%').trim();
    let (whole_raw, frac_raw) = match text.split_once('.') {
        Some((w, f)) => (w, f),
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
