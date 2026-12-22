//! VIT-AP monthly mess menu spreadsheet parser, dish variant resolution, and meal serving windows.
//!
//! One sheet per menu ("Veg & Non-Veg", "Special"),
//! a header row of meals, and day blocks whose first cell names the weekday and dates it covers
//! ("Thu\n1, 15, 29"). Spreadsheet zip/XML decoding stays in Kotlin (`Spreadsheet.kt`).

use std::collections::BTreeMap;
use std::fmt;

use crate::foundations::docs::Doc;
use vtop_proto::dates::{MONTH_NAMES, Weekday, day_number, days_in_month, weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum Meal {
    Breakfast,
    Lunch,
    Snacks,
    Dinner,
}

impl Meal {
    pub const ALL: [Self; 4] = [Self::Breakfast, Self::Lunch, Self::Snacks, Self::Dinner];

    fn from_header(lower: &str) -> Option<Self> {
        match lower {
            "breakfast" => Some(Self::Breakfast),
            "lunch" => Some(Self::Lunch),
            "snacks" => Some(Self::Snacks),
            "dinner" => Some(Self::Dinner),
            _ => None,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Breakfast => 0,
            Self::Lunch => 1,
            Self::Snacks => 2,
            Self::Dinner => 3,
        }
    }
}

#[cfg_attr(feature = "ffi", boltffi::data(impl))]
impl Meal {
    pub fn label(&self) -> String {
        match self {
            Self::Breakfast => "Breakfast",
            Self::Lunch => "Lunch",
            Self::Snacks => "Snacks",
            Self::Dinner => "Dinner",
        }
        .to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessItem {
    pub name: String,
    pub non_veg: bool,
}

pub use crate::policy::settings_rows::MealWindow;

/// One decoded spreadsheet sheet, in workbook order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessTable {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

/// One day of a parsed mess menu sheet, with its raw meal cells and shared block dates.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessDay {
    pub day: i32,
    pub block: Vec<i32>,
    pub breakfast: Vec<String>,
    pub lunch: Vec<String>,
    pub snacks: Vec<String>,
    pub dinner: Vec<String>,
}

impl MessDay {
    fn raw_meal(&self, meal: Meal) -> &[String] {
        match meal {
            Meal::Breakfast => &self.breakfast,
            Meal::Lunch => &self.lunch,
            Meal::Snacks => &self.snacks,
            Meal::Dinner => &self.dinner,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessSheet {
    pub name: String,
    /// 1–12 when the title names a month ("... FOR THE MONTH OF OCTOBER").
    pub month: Option<i32>,
    /// Days present in this sheet, sorted by day of month.
    pub days: Vec<MessDay>,
    pub instructions: Vec<String>,
}

#[cfg_attr(feature = "ffi", boltffi::data(impl))]
impl MessSheet {
    /// Whether the sheet lists day of month `day`.
    pub fn has_day(&self, day: i32) -> bool {
        self.days.iter().any(|d| d.day == day)
    }

    /// `meal`'s dishes on day of month `day`, date-specific variants resolved.
    pub fn items_for(&self, day: i32, meal: Meal) -> Vec<MessItem> {
        let Some(entry) = self.days.iter().find(|d| d.day == day) else {
            return Vec::new();
        };
        entry
            .raw_meal(meal)
            .iter()
            .filter_map(|raw| resolve_item(raw, day, &entry.block))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessMenu {
    pub sheets: Vec<MessSheet>,
    pub month: Option<i32>,
    /// The year its dates fall in ([`mess_menu_year`]); None when parsed without one.
    pub year: Option<i32>,
}

/// Why a spreadsheet failed to parse as a mess menu. Field is `reason` (not `message`) because
/// Kotlin `Exception` already declares `message`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::error)]
pub enum MessMenuError {
    Format { reason: String },
}

impl fmt::Display for MessMenuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format { reason } => f.write_str(reason),
        }
    }
}

impl std::error::Error for MessMenuError {}

/// Reads decoded sheets as the mess menu of document `name`, its year from the name or the one
/// nearest to today (`now_year`, `now_month` 1–12).
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn read_mess_menu(
    tables: Vec<MessTable>,
    name: String,
    now_year: i32,
    now_month: i32,
) -> Result<MessMenu, MessMenuError> {
    let year = mess_menu_year(detect_mess_menu_month(&tables), &name, now_year, now_month);
    parse_mess_menu(tables, Some(year))
}

/// Returns the first month (1–12) named by any mess-menu sheet in `tables`, so callers can work
/// out the menu's year before calling [`parse_mess_menu`].
pub fn detect_mess_menu_month(tables: &[MessTable]) -> Option<i32> {
    tables
        .iter()
        .find_map(|table| detect_sheet_month(&table.rows))
}

/// Parses decoded sheets (in workbook order); sheets that don't look like a mess menu are skipped.
/// With `year`, dates that fall on another weekday than their block's day are dropped, and unlisted
/// dates take the block two weeks before or after on the same weekday.
pub fn parse_mess_menu(
    tables: Vec<MessTable>,
    year: Option<i32>,
) -> Result<MessMenu, MessMenuError> {
    let sheets: Vec<MessSheet> = tables
        .into_iter()
        .filter_map(|table| parse_sheet(&table.name, &table.rows, year))
        .collect();
    if sheets.is_empty() {
        return Err(MessMenuError::Format {
            reason: "This spreadsheet doesn't look like a mess menu.".into(),
        });
    }
    let month = sheets.iter().find_map(|sheet| sheet.month);
    Ok(MessMenu {
        sheets,
        month,
        year,
    })
}

/// "Aloo Mutter Curry (1), Chickpea Masala (15, 29)" on the 15th → "Chickpea Masala"; None when
/// no variant falls on `day`. Numbers in brackets only count as dates when all belong to `block`.
pub fn resolve_mess_item(raw: String, day: i32, block: Vec<i32>) -> Option<MessItem> {
    resolve_item(&raw, day, &block)
}

/// VIT-AP mess serving hours, Breakfast to Dinner; editable in Settings → Mess Timings.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn default_meal_windows() -> Vec<MealWindow> {
    DEFAULT_WINDOWS.to_vec()
}

const DEFAULT_WINDOWS: [MealWindow; 4] = [
    MealWindow {
        start: 7 * 60 + 15,
        end: 9 * 60,
    },
    MealWindow {
        start: 12 * 60 + 30,
        end: 14 * 60,
    },
    MealWindow {
        start: 16 * 60 + 30,
        end: 18 * 60 + 15,
    },
    MealWindow {
        start: 19 * 60 + 15,
        end: 21 * 60,
    },
];

/// The meal being served at `minute` of the day, else the next one; None after dinner.
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn current_or_next_meal(minute: i32, windows: Vec<MealWindow>) -> Option<Meal> {
    // The earliest-ending window still ahead, not the first in meal order:
    // a partial custom set (one legacy window) mixes with the defaults for
    // the missing meals, so meal order is not always time order and the
    // first meal could pin the surface hours past a sooner meal.
    Meal::ALL
        .into_iter()
        .filter(|meal| minute < window_at(&windows, *meal).end)
        .min_by(|a, b| {
            window_at(&windows, *a)
                .end
                .cmp(&window_at(&windows, *b).end)
                .then_with(|| a.index().cmp(&b.index()))
        })
}

/// The menu only names the month; the year comes from the document name ("… October 2026") or is
/// the one nearest to today (`now_year`, `now_month` 1–12).
pub fn mess_menu_year(month: Option<i32>, name: &str, now_year: i32, now_month: i32) -> i32 {
    if let Some(year) = find_four_digit_20xx(name) {
        return year;
    }
    let Some(month) = month else {
        return now_year;
    };
    if month - now_month > 6 {
        return now_year - 1;
    }
    if now_month - month > 6 {
        return now_year + 1;
    }
    now_year
}

pub fn window_at(windows: &[MealWindow], meal: Meal) -> MealWindow {
    windows
        .get(meal.index())
        .or_else(|| DEFAULT_WINDOWS.get(meal.index()))
        .copied()
        .unwrap_or(MealWindow { start: 0, end: 0 })
}

struct Block {
    weekday: i32,
    dates: Vec<i32>,
    meals: [Vec<String>; 4],
}

/// The month a title cell names: the first whole month name in the cell, so
/// "MENU FOR OCTOBER (November menu follows)" is October, and a month name
/// buried in another word ("Octoberfest") names nothing.
fn menu_month_in_cell(lower: &str) -> Option<i32> {
    if !lower.contains("menu") {
        return None;
    }
    let mut best: Option<(usize, i32)> = None;
    for (m, label) in MONTH_NAMES.iter().enumerate() {
        let needle = label.to_ascii_lowercase();
        let mut from = 0usize;
        while let Some(rel) = lower.get(from..).and_then(|rest| rest.find(&needle)) {
            let at = from + rel;
            let before = lower.get(..at).and_then(|s| s.chars().next_back());
            let after = lower
                .get(at + needle.len()..)
                .and_then(|s| s.chars().next());
            if before.is_none_or(|c| !c.is_alphabetic()) && after.is_none_or(|c| !c.is_alphabetic())
            {
                if best.is_none_or(|(earliest, _)| at < earliest) {
                    best = Some((at, (m + 1) as i32));
                }
                break;
            }
            from = at + needle.len();
        }
    }
    best.map(|(_, month)| month)
}

fn detect_sheet_month(rows: &[Vec<String>]) -> Option<i32> {
    let mut month = None;
    let mut header_seen = false;
    for row in rows {
        if header_seen {
            // Only a sheet `parse_sheet` would accept (a day block after the
            // header) may name the menu's month: a cover/notes sheet with a
            // meal header and another month in its title would otherwise set
            // the year for the real menu and weekday-filter its dates away.
            if row.iter().any(|cell| parse_day_cell(cell.trim()).is_some()) {
                return month;
            }
            continue;
        }
        for cell in row {
            if month.is_none() {
                month = menu_month_in_cell(&cell.to_lowercase());
            }
        }
        header_seen = distinct_meals(&find_meal_columns(row)) >= 3;
    }
    None
}

/// How many different meals a header row names: three "Breakfast" columns are
/// one meal, not a menu header.
fn distinct_meals(found: &[(usize, Meal)]) -> usize {
    let mut seen = [false; 4];
    for (_, meal) in found {
        if let Some(slot) = seen.get_mut(meal.index()) {
            *slot = true;
        }
    }
    seen.into_iter().filter(|yes| *yes).count()
}

fn find_meal_columns(row: &[String]) -> Vec<(usize, Meal)> {
    let mut found = Vec::new();
    for (col, cell) in row.iter().enumerate() {
        let lower = cell.trim().to_lowercase();
        if let Some(meal) = Meal::from_header(&lower) {
            found.push((col, meal));
        }
    }
    found
}

/// The first instruction on an "Instructions" heading row ("Instructions:
/// carry your ID" carries one), or None when the row is no heading.
fn instruction_heading(row: &[String]) -> Option<String> {
    for cell in row {
        let text = cell.trim();
        let lower = text.to_lowercase();
        for prefix in ["instructions", "instruction"] {
            if lower == prefix {
                return Some(String::new());
            }
            if let Some(rest) = lower.strip_prefix(prefix) {
                let rest = rest.trim_start();
                if rest.starts_with([':', '-']) {
                    let first = text
                        .split_once([':', '-'])
                        .map_or("", |(_, after)| after.trim());
                    return Some(strip_instruction_number(first).to_owned());
                }
            }
        }
        if lower.ends_with(" instructions") && lower.split_whitespace().count() <= 3 {
            return Some(String::new());
        }
    }
    None
}

fn parse_sheet(name: &str, rows: &[Vec<String>], year: Option<i32>) -> Option<MessSheet> {
    let mut month: Option<i32> = None;
    let mut header_row: Option<usize> = None;
    let mut meal_columns: Vec<(usize, Meal)> = Vec::new();

    for (r, row) in rows.iter().enumerate() {
        for cell in row {
            if month.is_none() {
                month = menu_month_in_cell(&cell.to_lowercase());
            }
        }
        let found = find_meal_columns(row);
        if distinct_meals(&found) >= 3 {
            header_row = Some(r);
            meal_columns = found;
            break;
        }
    }

    let header = header_row?;
    let mut blocks: Vec<Block> = Vec::new();
    let mut instructions: Vec<String> = Vec::new();
    let mut in_instructions = false;

    for row in rows.iter().skip(header + 1) {
        // Only a heading row opens the instructions: a day row whose dish
        // mentions instructions must not swallow the rest of the menu.
        if !row.iter().any(|cell| parse_day_cell(cell.trim()).is_some())
            && let Some(first) = instruction_heading(row)
        {
            in_instructions = true;
            if !first.is_empty() {
                instructions.push(first);
            }
            continue;
        }
        if in_instructions {
            for cell in row {
                for line in cell.split('\n') {
                    let cleaned = strip_instruction_number(line.trim());
                    if !cleaned.is_empty() {
                        instructions.push(cleaned.to_owned());
                    }
                }
            }
            continue;
        }
        for cell in row {
            if let Some((weekday, dates)) = parse_day_cell(cell.trim()) {
                blocks.push(Block {
                    weekday,
                    dates,
                    meals: [Vec::new(), Vec::new(), Vec::new(), Vec::new()],
                });
                break;
            }
        }
        let Some(block) = blocks.last_mut() else {
            continue;
        };
        for &(column, meal) in &meal_columns {
            let text = row.get(column).map_or("", |s| s.trim());
            if !text.is_empty()
                && let Some(slot) = block.meals.get_mut(meal.index())
            {
                slot.push(text.to_owned());
            }
        }
    }

    if let (Some(year), Some(m)) = (year, month) {
        assign_dates(&mut blocks, year, m);
    }

    let mut days_map: BTreeMap<i32, MessDay> = BTreeMap::new();
    for block in &blocks {
        for &d in &block.dates {
            days_map.entry(d).or_insert_with(|| MessDay {
                day: d,
                block: block.dates.clone(),
                breakfast: block.meals.first().cloned().unwrap_or_default(),
                lunch: block.meals.get(1).cloned().unwrap_or_default(),
                snacks: block.meals.get(2).cloned().unwrap_or_default(),
                dinner: block.meals.get(3).cloned().unwrap_or_default(),
            });
        }
    }

    if days_map.is_empty() {
        return None;
    }

    Some(MessSheet {
        name: name.trim().to_owned(),
        month,
        days: days_map.into_values().collect(),
        instructions,
    })
}

/// Keeps each block's dates on its weekday, then gives unlisted dates the block two weeks away.
fn assign_dates(blocks: &mut [Block], year: i32, month: i32) {
    let Some(length) = days_in_month(i64::from(year), i64::from(month)).map(|d| d as i32) else {
        return;
    };
    let first_day = day_number(1, i64::from(month), i64::from(year));
    let weekday_of = |day: i32| i32::from(weekday(first_day + i64::from(day - 1)).iso());

    for block in blocks.iter_mut() {
        block
            .dates
            .retain(|&d| d <= length && weekday_of(d) == block.weekday);
    }
    // Repeat until stable: one ascending pass chains forwards from an early
    // anchor (1 -> 15 -> 29) but not backwards from a late one (29 fills 15,
    // and 1 was already passed), leaving the earlier fortnight unlisted.
    loop {
        let mut filled = false;
        for day in 1..=length {
            if blocks.iter().any(|b| b.dates.contains(&day)) {
                continue;
            }
            let target_weekday = weekday_of(day);
            if let Some(block) = blocks.iter_mut().find(|b| {
                b.weekday == target_weekday
                    && (b.dates.contains(&(day - 14)) || b.dates.contains(&(day + 14)))
            }) {
                block.dates.push(day);
                block.dates.sort_unstable();
                filled = true;
            }
        }
        if !filled {
            break;
        }
    }
}

/// A weekday (abbreviated or full) and its dates: "Thu\n1, 15, 29", "Wed / 11, 26".
/// Only a real weekday spelling counts — a dish cell like "Sundae 2" or
/// "Satay 1" is food, not a day block — and a date is one or two digits, so
/// "Thu 2026" does not split into the 20th and 26th.
fn parse_day_cell(trimmed: &str) -> Option<(i32, Vec<i32>)> {
    let lower = trimmed.to_lowercase();
    let (weekday, mut rest) = Weekday::strip_prefix_ascii_ci(&lower)?;
    let weekday = i32::from(weekday.iso());
    let suffix_len = rest.bytes().take_while(u8::is_ascii_lowercase).count();
    let suffix = rest.get(..suffix_len)?;
    if !matches!(
        suffix,
        "" | "s"
            | "es"
            | "r"
            | "rs"
            | "day"
            | "days"
            | "sday"
            | "sdays"
            | "nes"
            | "nesday"
            | "nesdays"
            | "rsday"
            | "rsdays"
            | "urday"
            | "urdays"
    ) {
        return None;
    }
    rest = rest.get(suffix_len..)?;
    if let Some(after_dot) = rest.strip_prefix('.') {
        rest = after_dot;
    }
    rest =
        rest.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | '/' | '-'));
    if rest.is_empty() {
        return None;
    }

    let mut dates = Vec::new();
    while !rest.is_empty() {
        let digit_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digit_len == 0 || digit_len > 2 {
            return None;
        }
        let num_str = rest.get(..digit_len)?;
        let n = num_str.parse::<i32>().ok()?;
        if (1..=31).contains(&n) && !dates.contains(&n) {
            dates.push(n);
        }
        rest = rest.get(digit_len..)?;
        // An ordinal suffix ("1st, 15th") is part of the date, not a new word.
        for ordinal in ["st", "nd", "rd", "th"] {
            if let Some(after) = rest.strip_prefix(ordinal)
                && (after.is_empty()
                    || after.starts_with(|c: char| {
                        c.is_whitespace() || matches!(c, ',' | '&' | '/' | ';')
                    }))
            {
                rest = after;
                break;
            }
        }
        rest = rest.trim_start_matches(|c: char| {
            c.is_whitespace() || matches!(c, ',' | '&' | '/' | ';')
        });
        // The joining word is "and" whole: trimming the letters a/n/d one by
        // one also ate words made of them ("Thu 1 anda 15" is a dish cell,
        // not a Thursday block).
        if let Some(after) = rest.strip_prefix("and")
            && (after.is_empty()
                || after.starts_with(|c: char| {
                    c.is_whitespace() || matches!(c, ',' | '&' | '/' | ';')
                }))
        {
            rest = after.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, ',' | '&' | '/' | ';')
            });
        }
    }
    // A block with no usable date ("Thu 32") would only swallow the meal rows
    // that follow it.
    (!dates.is_empty()).then_some((weekday, dates))
}

fn strip_instruction_number(s: &str) -> &str {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    // A list number, not a quantity ("1.5 litre") or a year ("2026. Note").
    if digits == 0 || digits > 3 {
        return s;
    }
    let Some(after_digits) = s.get(digits..) else {
        return s;
    };
    let Some(after_dot) = after_digits.strip_prefix('.') else {
        return s;
    };
    if after_dot
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace() && !c.is_alphabetic())
    {
        return s;
    }
    after_dot.trim_start()
}

fn resolve_item(raw: &str, day: i32, block: &[i32]) -> Option<MessItem> {
    let text = collapse_spaces(raw).trim().to_owned();

    let matches = find_dates_in_parens(&text);
    let variants = !matches.is_empty()
        && matches
            .iter()
            .all(|m| m.dates.iter().all(|d| block.contains(d)));

    if !variants {
        let (stripped, non_veg) = strip_diet_tags(&text);
        let final_text = collapse_spaces(&stripped);
        return (!final_text.is_empty()).then_some(MessItem {
            name: final_text,
            non_veg,
        });
    }

    // A diet tag belongs to the variant it sits with: "Egg Curry (Non-Veg)
    // (1), Paneer (15)" is non-veg on the 1st only, never on the 15th.
    let mut picked = Vec::new();
    let mut non_veg = false;
    let mut start = 0usize;
    let mut previous_picked = false;
    for m in &matches {
        let mut segment = text.get(start..m.start).unwrap_or("");
        // "Egg (1) (Non-Veg), Paneer (15)": a tag opening the segment and
        // closed by the separator describes the previous variant.
        if previous_picked
            && let Some((rest, tag_non_veg)) = strip_leading_diet_tag(segment)
            && (rest.trim().is_empty() || rest.trim_start().starts_with([',', '&', '/']))
        {
            non_veg |= tag_non_veg;
            segment = rest;
        } else if !previous_picked
            && start > 0
            && let Some((rest, _)) = strip_leading_diet_tag(segment)
            && (rest.trim().is_empty() || rest.trim_start().starts_with([',', '&', '/']))
        {
            // The same tag after a variant that is not served today: drop it
            // rather than marking today's dish.
            segment = rest;
        }
        let (label, segment_non_veg) = strip_diet_tags(strip_variant_prefix(segment));
        let label = strip_variant_prefix(&label).to_owned();
        previous_picked = m.dates.contains(&day);
        if previous_picked && !label.is_empty() {
            non_veg |= segment_non_veg;
            picked.push(label);
        }
        start = m.end;
    }
    if picked.is_empty() {
        return None;
    }
    let mut tail = text.get(start..).unwrap_or("").trim();
    // A tag opening the tail describes the last variant, picked or not.
    if let Some((rest, tag_non_veg)) = strip_leading_diet_tag(tail) {
        if previous_picked {
            non_veg |= tag_non_veg;
        }
        tail = rest.trim();
    }
    let (tail, tail_non_veg) = strip_diet_tags(tail);
    non_veg |= tail_non_veg;
    let tail = strip_variant_prefix(&tail);
    let joined = picked.join(", ");
    let final_text = collapse_spaces(&if tail.is_empty() {
        joined
    } else {
        format!("{joined} {tail}")
    });
    (!final_text.is_empty()).then_some(MessItem {
        name: final_text,
        non_veg,
    })
}

/// A `(Non-Veg)`/`(Veg)` tag at the very start of `s`: the rest, and whether
/// the tag was non-veg.
fn strip_leading_diet_tag(s: &str) -> Option<(&str, bool)> {
    let rest = s.trim_start().strip_prefix('(')?;
    let (inner, after) = rest.split_once(')')?;
    if inner.contains('(') {
        return None;
    }
    diet_tag_non_veg(inner).map(|non_veg| (after, non_veg))
}

fn collapse_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Strips diet tags — `(Non-Veg)`, `(NV)`, `(Veg)`, and the Special sheet's
/// `(Special Non-Veg)`/`(Special Veg)` — and reports whether any non-veg tag
/// was present.
fn strip_diet_tags(s: &str) -> (String, bool) {
    let mut out = String::with_capacity(s.len());
    let mut non_veg = false;
    let mut cursor = 0usize;

    while let Some(rest) = s.get(cursor..) {
        let Some(rel_open) = rest.find('(') else {
            out.push_str(rest);
            break;
        };
        let open = cursor + rel_open;
        let Some(after_open) = s.get(open + 1..) else {
            out.push_str(rest);
            break;
        };
        let Some(rel_close) = after_open.find(')') else {
            out.push_str(rest);
            break;
        };
        let inner = after_open.get(..rel_close).unwrap_or("");
        if inner.contains('(') {
            // Only the innermost `(...)` can be a tag; advance past this `(`.
            if let Some(prefix) = s.get(cursor..=open) {
                out.push_str(prefix);
            }
            cursor = open + 1;
            continue;
        }
        if let Some(is_nv) = diet_tag_non_veg(inner) {
            if is_nv {
                non_veg = true;
            }
            if let Some(before) = s.get(cursor..open) {
                out.push_str(before);
            }
            cursor = open + 1 + rel_close + 1;
        } else {
            let end = open + 1 + rel_close + 1;
            if let Some(span) = s.get(cursor..end) {
                out.push_str(span);
            }
            cursor = end;
        }
    }

    (out, non_veg)
}

/// Whether a parenthesised tag is a diet tag, and if so whether it is the
/// non-veg one: `Some(true)` non-veg, `Some(false)` veg, `None` no tag.
fn diet_tag_non_veg(inner: &str) -> Option<bool> {
    let trimmed = inner.trim().to_ascii_lowercase();
    let body = match trimmed.strip_prefix("special") {
        Some(rest)
            if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '-') =>
        {
            rest.trim_start_matches(|c: char| c.is_whitespace() || c == '-')
        }
        _ => trimmed.as_str(),
    };
    if body == "veg" {
        Some(false)
    } else if is_non_veg_tag(body) {
        Some(true)
    } else {
        None
    }
}

fn is_non_veg_tag(inner: &str) -> bool {
    let trimmed = inner.trim().to_ascii_lowercase();
    if trimmed == "nv" {
        return true;
    }
    let Some(mid) = trimmed
        .strip_prefix("non")
        .and_then(|s| s.strip_suffix("veg"))
    else {
        return false;
    };
    mid.chars().all(|c| c.is_whitespace() || c == '-')
}

struct ParenDates {
    start: usize,
    end: usize,
    dates: Vec<i32>,
}

/// Finds non-overlapping parenthesised date lists: `(1, 15)`, `( 1 15 )`.
fn find_dates_in_parens(s: &str) -> Vec<ParenDates> {
    let mut out = Vec::new();
    let mut cursor = 0usize;

    while let Some(rest) = s.get(cursor..) {
        let Some(rel_open) = rest.find('(') else {
            break;
        };
        let open = cursor + rel_open;
        let Some(after_open) = s.get(open + 1..) else {
            break;
        };
        let Some(rel_close) = after_open.find(')') else {
            break;
        };
        let inner = after_open.get(..rel_close).unwrap_or("");
        if inner.contains('(') {
            cursor = open + 1;
            continue;
        }
        if let Some(dates) = parse_paren_date_list(inner) {
            let end = open + 1 + rel_close + 1;
            out.push(ParenDates {
                start: open,
                end,
                dates,
            });
            cursor = end;
        } else {
            cursor = open + 1;
        }
    }
    out
}

fn parse_paren_date_list(inner: &str) -> Option<Vec<i32>> {
    // "( 1, 15 )", "(1 15)" and "(1, 15,)" are the same date list as "(1, 15)".
    let mut rest = inner.trim();
    let mut dates = Vec::new();
    loop {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 || digits > 2 {
            return None;
        }
        let n = rest.get(..digits)?.parse::<i32>().ok()?;
        dates.push(n);
        rest = rest.get(digits..)?.trim_start();
        if rest.is_empty() {
            return Some(dates);
        }
        if let Some(after) = rest.strip_prefix(',') {
            rest = after.trim_start();
            if rest.is_empty() {
                return Some(dates);
            }
        }
    }
}

/// Strips `^[\s,&/]*(and\s+)?` (case-insensitive) and trims.
fn strip_variant_prefix(s: &str) -> &str {
    let rest = s.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '&' | '/'));
    let rest = if let (Some(prefix), Some(after)) = (rest.get(..3), rest.get(3..))
        && prefix.eq_ignore_ascii_case("and")
        && after.chars().next().is_some_and(char::is_whitespace)
    {
        after.trim_start()
    } else {
        rest
    };
    rest.trim()
}

/// Finds the first standalone `20\d\d` in `s`. An underscore is a separator,
/// so a file named `mess_menu_oct_2026.xlsx` still names its year.
fn find_four_digit_20xx(s: &str) -> Option<i32> {
    let mut start: Option<usize> = None;
    for (idx, ch) in s.char_indices() {
        let is_word = ch.is_alphanumeric();
        match (start, is_word) {
            (None, true) => start = Some(idx),
            (Some(b), false) => {
                if let Some(year) = parse_20xx(s.get(b..idx).unwrap_or("")) {
                    return Some(year);
                }
                start = None;
            }
            _ => {}
        }
    }
    if let Some(b) = start
        && let Some(year) = parse_20xx(s.get(b..).unwrap_or(""))
    {
        return Some(year);
    }
    None
}

fn parse_20xx(word: &str) -> Option<i32> {
    if word.len() == 4 && word.starts_with("20") && word.bytes().all(|b| b.is_ascii_digit()) {
        word.parse::<i32>().ok()
    } else {
        None
    }
}

/// Mess sheet category, for its icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum MessKind {
    Regular,
    Special,
    Veg,
}

/// One meal's dishes on a preview sample day.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MealSample {
    pub meal: Meal,
    pub items: Vec<MessItem>,
}

/// One sheet of a mess menu file being imported.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessSheetPreview {
    pub name: String,
    pub kind: MessKind,
    pub days: i32,
    pub sample_day: i32,
    pub sample: Vec<MealSample>,
}

/// Why a file can't be saved as a table menu, or a warning before saving.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum MessIssue {
    NotAMenu,
    NotXlsx,
    Document,
    OldMonth { menu_month: i32 },
}

/// The existing menu being replaced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessReplaces {
    pub month: Option<i32>,
}

/// Preview of an imported mess menu before saving.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MessPreview {
    pub month: Option<i32>,
    pub year: i32,
    pub days: i32,
    pub sheets: Vec<MessSheetPreview>,
    pub suggested: u32,
    pub sample_today: bool,
    pub replaces: Option<MessReplaces>,
    pub issue: Option<MessIssue>,
}

/// Source of the active mess menu.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum MessSource {
    Table { menu: MessMenu, sheet: u32 },
    Document,
}

/// Where the active dated mess menu stands relative to today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum MessPhase {
    Ready,
    EndsSoon { days_left: i32, last_day: i32 },
    Ended { menu_month: i32, remind: bool },
    NotStarted { starts_day: i32 },
}

/// The active mess menu state at a moment.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum MessToday {
    NoMenu,
    Unread {
        doc: Doc,
    },
    Set {
        doc: Doc,
        source: MessSource,
        phase: MessPhase,
    },
}

#[cfg(test)]
mod tests;
