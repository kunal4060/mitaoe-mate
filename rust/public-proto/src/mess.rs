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
    MAX_FEED_CELL_BYTES, SourceStamp, Weekday, academic_year_start, bounded_name, check_row_width,
    is_iso_date, is_safe_https_url, opt_cell, require_cell, source_stamp, split_feed,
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
    #[serde(deserialize_with = "require_academic_year")]
    pub academic_year: String,
    #[serde(deserialize_with = "require_source")]
    pub source: SourceStamp,
    #[serde(deserialize_with = "require_days")]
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
                "This is the {} mess menu — it may not be the current ({}) menu.",
                bounded_name(&menu_year),
                bounded_name(&current_year)
            )),
            MenuCurrency::Future { menu_year, .. } => Some(format!(
                "This menu is labelled {}, which is not the current academic year.",
                bounded_name(&menu_year)
            )),
            MenuCurrency::Unknown => Some(format!(
                "This menu is labelled {} — its currency could not be verified.",
                bounded_name(&self.academic_year)
            )),
        }
    }

    /// True when all seven weekdays are present. A partial menu (PDF
    /// extraction dropped days) must be labelled partial, never shown
    /// as a complete week.
    pub fn is_complete_week(&self) -> bool {
        // Exactly the seven: a duplicated day beside all seven is a
        // corrupt/partial week, never a complete one.
        self.days.len() == 7
            && [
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
        // Bounded here, not via `display_line`: a hand-built stamp's
        // label/date must not pour an unbounded or bidi-reordered
        // provenance line onto the screen.
        let stamp = match &self.source.published_on {
            Some(date) => format!(
                "Source: {} · Published {}",
                bounded_name(&self.source.source_label),
                bounded_name(date)
            ),
            None => format!("Source: {}", bounded_name(&self.source.source_label)),
        };
        let label = match self.currency(current_academic_year) {
            MenuCurrency::Current => {
                format!("Mess menu {} · {stamp}", bounded_name(&self.academic_year))
            }
            _ => format!(
                "Mess menu {} (not current) · {stamp}",
                bounded_name(&self.academic_year)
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
    if source.source_url.as_deref().is_some_and(has_session_params) {
        return Err(PublicError::validation(
            FEED,
            "`Source-Url:` carries a session/credential parameter".to_string(),
        ));
    }
    let academic_year = headers.require(FEED, "academic-year")?.to_string();
    if academic_year_start(&academic_year).is_none() {
        return Err(PublicError::validation(
            FEED,
            format!(
                "academic year {:?} carries no start year — currency cannot be checked",
                bounded_name(&academic_year)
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
                format!(
                    "mess-menu weekday is not a weekday: {:?}",
                    bounded_name(label)
                ),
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

// A cached/hand-built menu never passed the parser, so loading one
// re-checks the parser's guards: an undated menu cannot be
// currency-checked, and a duplicated/unknown/meal-less day must
// not load as a week the stale guard then blesses.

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

/// A cached stamp re-checks the parser's stamp guards, with the
/// mess feed's mandatory published date: the label bounded and
/// bidi-free, the date a real ISO date, and the source URL a safe
/// https link with no session parameter.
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
        .is_some_and(|date| is_iso_date(date));
    let url_ok = source
        .source_url
        .as_deref()
        .is_none_or(|url| is_safe_https_url(url) && !has_session_params(url));
    if label_ok && published_ok && url_ok {
        Ok(source)
    } else {
        Err(serde::de::Error::custom(
            "mess menu source stamp is malformed",
        ))
    }
}

fn require_academic_year<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let year = String::deserialize(deserializer)?;
    let year = year.trim();
    if academic_year_start(year).is_none() {
        Err(serde::de::Error::custom(
            "mess menu academic year carries no start year",
        ))
    } else {
        Ok(year.to_string())
    }
}

fn require_days<'de, D>(deserializer: D) -> Result<Vec<MessDay>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let mut days = Vec::<MessDay>::deserialize(deserializer)?;
    // A week has seven days; more is corrupt before any scan of it.
    if days.len() > 7 {
        return Err(serde::de::Error::custom(
            "mess menu has more than seven day rows",
        ));
    }
    if days.is_empty() {
        return Err(serde::de::Error::custom("mess menu has no day rows"));
    }
    for day in &mut days {
        if matches!(day.weekday, Weekday::Other(_)) {
            return Err(serde::de::Error::custom(
                "mess menu weekday is not a weekday",
            ));
        }
        // A blank meal cell is a missing meal, never a dish; a real
        // one is trimmed and held to the parser's cell cap and
        // bidi/control refusal, as a parsed cell was.
        for meal in [
            &mut day.breakfast,
            &mut day.lunch,
            &mut day.snacks,
            &mut day.dinner,
        ] {
            if let Some(text) = meal.as_deref().map(|text| text.trim().to_string()) {
                if text.is_empty() {
                    *meal = None;
                } else if !clean_cached_text(&text) {
                    return Err(serde::de::Error::custom("mess menu meal cell is malformed"));
                } else {
                    *meal = Some(text);
                }
            }
        }
        if day.breakfast.is_none()
            && day.lunch.is_none()
            && day.snacks.is_none()
            && day.dinner.is_none()
        {
            return Err(serde::de::Error::custom(
                "mess menu day prints no meals at all",
            ));
        }
    }
    let mut seen: Vec<&Weekday> = Vec::new();
    for day in &days {
        if seen.contains(&&day.weekday) {
            return Err(serde::de::Error::custom("duplicate mess-menu day"));
        }
        seen.push(&day.weekday);
    }
    Ok(days)
}
