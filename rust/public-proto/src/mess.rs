//! Mess menu with currency label (PLAN.md P9).
//!
//! The public mess-menu PDF exists but is dated **2024-25** (verified
//! 21 Dec 2026). The stale-menu guard is structural: a menu carries its
//! academic year, [`MessMenu::currency`] compares it with the current
//! academic year, and [`MessMenu::display_label`] always names the
//! menu's year — a non-current menu is labelled stale or hidden, never
//! presented as today's menu. There is no ERP mess module; this public
//! PDF is the only source.
//!
//! Input is text extracted from the menu PDF, normalised to the line
//! format in [`crate::common`]: headers `Source:`, `Published:`
//! (mandatory), `Academic-Year:` (mandatory — an undated menu cannot be
//! currency-checked, so it is refused), then rows
//! `weekday | breakfast | lunch | snacks | dinner`
//! (meal cells optional, items as printed).

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, Weekday, academic_year_start, check_row_width, opt_cell, require_cell,
    source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "mess-menu";

/// The academic year of the mess-menu PDF found in the second pass
/// (21 Dec 2026). Reference for the stale guard's documentation/tests —
/// a parsed menu's own printed year is what gets checked.
pub const KNOWN_STALE_MENU_YEAR: &str = "2024-25";

/// How current a menu is against the running academic year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum MenuCurrency {
    /// Menu year == current academic year: safe to show as current.
    Current,
    /// Menu predates the current academic year: label stale or hide.
    Stale {
        menu_year: String,
        current_year: String,
    },
    /// Menu is dated after the current year (next year's menu published
    /// early, or a wrong year label): show its year, never as today's.
    Future {
        menu_year: String,
        current_year: String,
    },
    /// Either year label carries no parseable start year.
    Unknown,
}

/// One day's menu as printed. Missing meals stay `None` — a blank cell
/// in the PDF is not an invented dish.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessDay {
    pub weekday: Weekday,
    pub breakfast: Option<String>,
    pub lunch: Option<String>,
    pub snacks: Option<String>,
    pub dinner: Option<String>,
}

/// A parsed mess menu, year- and source-stamped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessMenu {
    /// Academic year as printed on the menu, e.g. `2024-25`.
    pub academic_year: String,
    pub source: SourceStamp,
    pub days: Vec<MessDay>,
    pub fetched_at_unix: u64,
}

impl MessMenu {
    pub fn day(&self, weekday: &Weekday) -> Option<&MessDay> {
        self.days.iter().find(|d| &d.weekday == weekday)
    }

    /// Currency of this menu against the current academic-year label
    /// (e.g. `2026-27`), compared by start year.
    pub fn currency(&self, current_academic_year: &str) -> MenuCurrency {
        let (Some(menu_start), Some(current_start)) = (
            academic_year_start(&self.academic_year),
            academic_year_start(current_academic_year),
        ) else {
            return MenuCurrency::Unknown;
        };
        match menu_start.cmp(&current_start) {
            std::cmp::Ordering::Equal => MenuCurrency::Current,
            std::cmp::Ordering::Less => MenuCurrency::Stale {
                menu_year: self.academic_year.clone(),
                current_year: current_academic_year.to_string(),
            },
            std::cmp::Ordering::Greater => MenuCurrency::Future {
                menu_year: self.academic_year.clone(),
                current_year: current_academic_year.to_string(),
            },
        }
    }

    /// True only when the menu is for the current academic year — the
    /// one state in which it may be shown as today's menu.
    pub fn is_current_for(&self, current_academic_year: &str) -> bool {
        matches!(self.currency(current_academic_year), MenuCurrency::Current)
    }

    /// Stale warning to show instead of presenting the menu as current,
    /// `None` when the menu is current.
    pub fn stale_warning(&self, current_academic_year: &str) -> Option<String> {
        match self.currency(current_academic_year) {
            MenuCurrency::Current => None,
            MenuCurrency::Stale {
                menu_year,
                current_year,
            } => Some(format!(
                "This is the {menu_year} mess menu — it may not be the current ({current_year}) menu."
            )),
            MenuCurrency::Future { menu_year, .. } => Some(format!(
                "This menu is labelled {menu_year}, which is not the current academic year."
            )),
            MenuCurrency::Unknown => Some(format!(
                "This menu is labelled {} — its currency could not be verified.",
                self.academic_year
            )),
        }
    }

    /// True when all seven weekdays are present. A partial menu (PDF
    /// extraction dropped days) must be labelled partial, never shown
    /// as a complete week.
    pub fn is_complete_week(&self) -> bool {
        [
            Weekday::Mon,
            Weekday::Tue,
            Weekday::Wed,
            Weekday::Thu,
            Weekday::Fri,
            Weekday::Sat,
            Weekday::Sun,
        ]
        .iter()
        .all(|day| self.day(day).is_some())
    }

    /// On-screen label, always naming the menu's year and source.
    pub fn display_label(&self, current_academic_year: &str) -> String {
        let label = match self.currency(current_academic_year) {
            MenuCurrency::Current => format!(
                "Mess menu {} · {}",
                self.academic_year,
                self.source.display_line()
            ),
            _ => format!(
                "Mess menu {} (not current) · {}",
                self.academic_year,
                self.source.display_line()
            ),
        };
        if self.is_complete_week() {
            label
        } else {
            format!("{label} · partial week ({} days)", self.days.len())
        }
    }
}

/// Parses mess-menu PDF text. `Source:`, `Published:` and
/// `Academic-Year:` headers are all mandatory: without the year the
/// stale guard cannot run, so an undated menu is refused outright.
pub fn parse_mess_menu(text: &str, fetched_at_unix: u64) -> PublicResult<MessMenu> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, true)?;
    let academic_year = headers.require(FEED, "academic-year")?.to_string();
    if academic_year_start(&academic_year).is_none() {
        return Err(PublicError::validation(
            FEED,
            format!(
                "academic year {academic_year:?} carries no start year — currency cannot be checked"
            ),
        ));
    }
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no day rows found"));
    }
    let mut days: Vec<MessDay> = Vec::new();
    for row in &rows {
        check_row_width(FEED, row, 5)?;
        let weekday = Weekday::parse(require_cell(FEED, row, 0, "weekday")?);
        if let Weekday::Other(label) = &weekday {
            // An unrecognised day label is layout drift, not an eighth
            // day of the week to render beside the real seven.
            return Err(PublicError::layout(
                FEED,
                format!("mess-menu weekday is not a weekday: {label:?}"),
            ));
        }
        if (1..=4).all(|index| opt_cell(row, index).is_none()) {
            return Err(PublicError::validation(
                FEED,
                format!("mess-menu day {} prints no meals at all", weekday.label()),
            ));
        }
        if days.iter().any(|d: &MessDay| {
            d.weekday == weekday || d.weekday.label().eq_ignore_ascii_case(weekday.label())
        }) {
            return Err(PublicError::validation(
                FEED,
                format!("duplicate mess-menu day: {}", weekday.label()),
            ));
        }
        days.push(MessDay {
            weekday,
            breakfast: opt_cell(row, 1),
            lunch: opt_cell(row, 2),
            snacks: opt_cell(row, 3),
            dinner: opt_cell(row, 4),
        });
    }
    Ok(MessMenu {
        academic_year,
        source,
        days,
        fetched_at_unix,
    })
}
