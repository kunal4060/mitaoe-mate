//! Calendar arithmetic the domain itself needs: civil dates as day numbers
//! (days since 1970-01-01) and India Standard Time (UTC+5:30, no DST) for
//! turning a unix timestamp into the local day and minute a student sees.
//!
//! Deliberately small — only what the client-config ETA formatting and
//! calendar arithmetic use. All maths runs in `i128` and clamps to `i64` at the
//! end, so a corrupt or hostile input saturates instead of overflowing.

/// Full English month names, January first.
pub const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

const MONTH_SHORTS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

const DAY_MS: i64 = 86_400_000;
const IST_OFFSET_MS: i64 = 19_800_000; // 5h30m ahead of UTC, year-round.

/// Day of the week, Monday first so [`Weekday::iso`] is a plain `+1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Weekday {
    Monday = 0,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    /// All seven days, Monday first.
    pub const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];

    /// ISO-8601 number: 1 = Monday .. 7 = Sunday.
    pub const fn iso(self) -> u8 {
        self as u8 + 1
    }

    /// Full English name ("Monday" .. "Sunday").
    pub const fn name(self) -> &'static str {
        match self {
            Self::Monday => "Monday",
            Self::Tuesday => "Tuesday",
            Self::Wednesday => "Wednesday",
            Self::Thursday => "Thursday",
            Self::Friday => "Friday",
            Self::Saturday => "Saturday",
            Self::Sunday => "Sunday",
        }
    }

    /// Three-letter English abbreviation ("Mon" .. "Sun").
    pub const fn short(self) -> &'static str {
        match self {
            Self::Monday => "Mon",
            Self::Tuesday => "Tue",
            Self::Wednesday => "Wed",
            Self::Thursday => "Thu",
            Self::Friday => "Fri",
            Self::Saturday => "Sat",
            Self::Sunday => "Sun",
        }
    }

    /// Splits a leading three-letter weekday abbreviation (any ASCII case)
    /// off `text`: `"Thursday 1, 15"` gives `(Thursday, "rsday 1, 15")`, and
    /// the caller decides whether what follows is a real spelling. `None`
    /// when the first three bytes are no weekday or not a char boundary.
    pub fn strip_prefix_ascii_ci(text: &str) -> Option<(Self, &str)> {
        let (head, rest) = text.split_at_checked(3)?;
        let day = Self::ALL
            .into_iter()
            .find(|day| day.short().eq_ignore_ascii_case(head))?;
        Some((day, rest))
    }
}

/// Three-letter abbreviation for month 1..=12 ("Jan" .. "Dec").
pub fn month_short(month: i64) -> Option<&'static str> {
    let index = usize::try_from(month.checked_sub(1)?).ok()?;
    MONTH_SHORTS.get(index).copied()
}

/// Days in `(year, month)` of the proleptic Gregorian calendar, or `None`
/// for a month outside 1..=12.
pub fn days_in_month(year: i64, month: i64) -> Option<i64> {
    const LENGTHS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let index = usize::try_from(month.checked_sub(1)?).ok()?;
    let base = *LENGTHS.get(index)?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    Some(if month == 2 && leap { base + 1 } else { base })
}

/// Day number (days since 1970-01-01) of a civil date. The caller checks
/// the date is real ([`days_in_month`]); out-of-range components still
/// produce a clamped number rather than panicking.
pub fn day_number(day: i64, month: i64, year: i64) -> i64 {
    // Count from 1 March so the leap day ends the shifted year: January and
    // February belong to the previous shifted year, which makes month
    // lengths follow one 153-day-per-5-months pattern with no table.
    let shifted_year = i128::from(year) - i128::from(month <= 2);
    let era = shifted_year.div_euclid(400);
    let year_in_era = shifted_year.rem_euclid(400); // 0..=399
    let month_from_march = (i128::from(month) + 9).rem_euclid(12); // Mar=0 .. Feb=11
    let day_in_year = (153 * month_from_march + 2) / 5 + i128::from(day) - 1;
    let day_in_era = year_in_era * 365 + year_in_era / 4 - year_in_era / 100 + day_in_year;
    clamp_i64(era * 146_097 + day_in_era - 719_468)
}

/// Civil `(year, month, day)` of a day number; inverse of [`day_number`].
pub fn civil_date(days: i64) -> (i64, i64, i64) {
    // Undo the March shift: 719_468 is the day number of 0000-03-01, so
    // adding it counts days from a March-start era boundary.
    let since_march_epoch = i128::from(days) + 719_468;
    let era = since_march_epoch.div_euclid(146_097);
    let day_in_era = since_march_epoch.rem_euclid(146_097); // 0..=146_096
    let year_in_era =
        (day_in_era - day_in_era / 1_460 + day_in_era / 36_524 - day_in_era / 146_096) / 365;
    let day_in_year = day_in_era - (365 * year_in_era + year_in_era / 4 - year_in_era / 100);
    let month_from_march = (5 * day_in_year + 2) / 153; // Mar=0 .. Feb=11
    let day = day_in_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_in_era + era * 400 + i128::from(month <= 2);
    (clamp_i64(year), clamp_i64(month), clamp_i64(day))
}

/// Day number of a strict ISO date (`YYYY-MM-DD`, a real calendar
/// date, year ≥ 1), or `None` for anything else — raw ERP text, an
/// ISO-shaped impossibility (`2027-02-31`), a padded variant. The
/// one honesty check every date-ordered record shares: a date that
/// cannot sit on the calendar must not sort as if it could.
pub fn iso_day_number(date: &str) -> Option<i64> {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let digit = |index: usize| -> Option<i64> {
        bytes
            .get(index)
            .filter(|byte| byte.is_ascii_digit())
            .map(|byte| i64::from(byte - b'0'))
    };
    let year = digit(0)? * 1000 + digit(1)? * 100 + digit(2)? * 10 + digit(3)?;
    let month = digit(5)? * 10 + digit(6)?;
    let day = digit(8)? * 10 + digit(9)?;
    if year == 0 || day == 0 || day > days_in_month(year, month)? {
        return None;
    }
    Some(day_number(day, month, year))
}

/// Weekday of a day number (day 0, 1970-01-01, was a Thursday).
pub fn weekday(days: i64) -> Weekday {
    let monday_first = (days.rem_euclid(7) + 3).rem_euclid(7);
    // The remainder is in 0..=6, so the lookup always lands; Monday is
    // only the type-level fallback.
    Weekday::ALL
        .get(monday_first as usize)
        .copied()
        .unwrap_or(Weekday::Monday)
}

/// IST day number and minute of day (0..=1439) at unix time `unix_ms`.
pub fn ist_day_and_minute(unix_ms: i64) -> (i64, i32) {
    let local_ms = unix_ms.saturating_add(IST_OFFSET_MS);
    (
        local_ms.div_euclid(DAY_MS),
        (local_ms.rem_euclid(DAY_MS) / 60_000) as i32,
    )
}

fn clamp_i64(value: i128) -> i64 {
    i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates_have_known_day_numbers() {
        assert_eq!(day_number(1, 1, 1970), 0);
        assert_eq!(day_number(31, 12, 1969), -1);
        assert_eq!(day_number(22, 12, 2026), 20_809);
        assert_eq!(day_number(29, 2, 2024), 19_782);
        assert_eq!(day_number(29, 2, 2000), 11_016);
        assert_eq!(day_number(1, 3, 1900), -25_508);
        assert_eq!(civil_date(0), (1970, 1, 1));
        assert_eq!(civil_date(-1), (1969, 12, 31));
        assert_eq!(civil_date(20_809), (2026, 12, 22));
        assert_eq!(civil_date(19_782), (2024, 2, 29));
    }

    #[test]
    fn iso_day_number_accepts_only_real_iso_dates() {
        assert_eq!(iso_day_number("1970-01-01"), Some(0));
        assert_eq!(iso_day_number("2026-12-22"), Some(20_809));
        assert_eq!(iso_day_number("2024-02-29"), Some(19_782));
        // ISO-shaped impossibilities and raw ERP text sit nowhere.
        for raw in [
            "2027-02-31",
            "2026-02-29",
            "0000-01-01",
            "2026-13-01",
            "2026-00-10",
            "2026-12-00",
            "22-12-2026",
            "2026/12/22",
            "2026-12-2",
            " 2026-12-22",
            "",
        ] {
            assert_eq!(iso_day_number(raw), None, "{raw}");
        }
    }

    #[test]
    fn civil_conversion_round_trips_across_eras() {
        for days in -200_000..=200_000 {
            let (year, month, day) = civil_date(days);
            assert!((1..=12).contains(&month), "month for day {days}");
            assert!(
                day >= 1 && day <= days_in_month(year, month).unwrap_or(0),
                "day-of-month for day {days}"
            );
            assert_eq!(day_number(day, month, year), days);
        }
    }

    #[test]
    fn month_lengths_follow_the_leap_rule() {
        let lengths_2026: Vec<i64> = (1..=12)
            .map(|month| days_in_month(2026, month).unwrap_or(0))
            .collect();
        assert_eq!(
            lengths_2026,
            [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
        );
        assert_eq!(days_in_month(2024, 2), Some(29));
        assert_eq!(days_in_month(2000, 2), Some(29)); // divisible by 400
        assert_eq!(days_in_month(1900, 2), Some(28)); // century, not by 400
        assert_eq!(days_in_month(2100, 2), Some(28));
        assert_eq!(days_in_month(2026, 0), None);
        assert_eq!(days_in_month(2026, 13), None);
        assert_eq!(days_in_month(2026, -1), None);
    }

    #[test]
    fn month_names_and_shorts_line_up() {
        assert_eq!(MONTH_NAMES[0], "January");
        assert_eq!(MONTH_NAMES[11], "December");
        for (index, full) in MONTH_NAMES.iter().enumerate() {
            let month = index as i64 + 1;
            assert_eq!(month_short(month), Some(&full[..3]));
        }
        assert_eq!(month_short(0), None);
        assert_eq!(month_short(13), None);
        assert_eq!(month_short(i64::MIN), None);
    }

    #[test]
    fn weekdays_advance_and_wrap() {
        assert_eq!(weekday(0), Weekday::Thursday);
        assert_eq!(weekday(0).iso(), 4);
        assert_eq!(weekday(-1), Weekday::Wednesday);
        assert_eq!(weekday(20_809), Weekday::Tuesday); // 2026-12-22
        assert_eq!(weekday(20_809).iso(), 2);
        assert_eq!(weekday(20_809).name(), "Tuesday");
        assert_eq!(weekday(20_809).short(), "Tue");
        for days in -1_000..1_000 {
            let today = weekday(days).iso();
            let tomorrow = weekday(days + 1).iso();
            assert_eq!(tomorrow, today % 7 + 1, "day {days}");
        }
        assert_eq!(Weekday::ALL.map(Weekday::iso), [1, 2, 3, 4, 5, 6, 7]);
    }

    #[test]
    fn weekday_prefix_splits_only_a_real_abbreviation() {
        assert_eq!(
            Weekday::strip_prefix_ascii_ci("Thu\n1, 15, 29"),
            Some((Weekday::Thursday, "\n1, 15, 29"))
        );
        assert_eq!(
            Weekday::strip_prefix_ascii_ci("thursday"),
            Some((Weekday::Thursday, "rsday"))
        );
        assert_eq!(
            Weekday::strip_prefix_ascii_ci("WED / 11"),
            Some((Weekday::Wednesday, " / 11"))
        );
        // A dish word still splits here; rejecting "dae" as a weekday
        // spelling is the caller's job.
        assert_eq!(
            Weekday::strip_prefix_ascii_ci("Sundae 2"),
            Some((Weekday::Sunday, "dae 2"))
        );
        assert_eq!(
            Weekday::strip_prefix_ascii_ci("Satay 1"),
            Some((Weekday::Saturday, "ay 1"))
        );
        assert_eq!(Weekday::strip_prefix_ascii_ci("Xyz 1"), None);
        assert_eq!(Weekday::strip_prefix_ascii_ci("Th"), None);
        assert_eq!(Weekday::strip_prefix_ascii_ci(""), None);
        assert_eq!(Weekday::strip_prefix_ascii_ci("ééé"), None);
    }

    #[test]
    fn ist_day_and_minute_match_local_clock() {
        // Unix epoch is 05:30 IST on day 0.
        assert_eq!(ist_day_and_minute(0), (0, 330));
        // 2026-12-22 00:00 IST is 2026-12-21 18:30 UTC.
        assert_eq!(ist_day_and_minute(1_797_877_800_000), (20_809, 0));
        // One minute earlier is still 23:59 on the previous IST day.
        assert_eq!(
            ist_day_and_minute(1_797_877_800_000 - 60_000),
            (20_808, 1_439)
        );
        // Before the epoch: 1969-12-31 18:29 UTC is 23:59 IST that day.
        assert_eq!(ist_day_and_minute(-19_860_000), (-1, 1_439));
        assert_eq!(ist_day_and_minute(-19_800_000), (0, 0));
    }

    #[test]
    fn extreme_inputs_saturate_instead_of_overflowing() {
        assert_eq!(day_number(1, 1, i64::MAX), i64::MAX);
        assert_eq!(day_number(1, 1, i64::MIN), i64::MIN);
        for days in [i64::MIN, i64::MAX] {
            let (year, month, day) = civil_date(days);
            assert!((1..=12).contains(&month));
            assert!((1..=31).contains(&day));
            assert_eq!(day_number(day, month, year), days);
            let (ist_day, minute) = ist_day_and_minute(days);
            assert_eq!(ist_day.signum(), days.signum());
            assert!((0..1_440).contains(&minute));
        }
        assert_eq!(weekday(i64::MAX), weekday(0)); // i64::MAX mod 7 == 0
    }
}
