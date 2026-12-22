//! The forms' rules: each field's problem as the student reads it, and where the general
//! form's times start.

use vtop_proto::outing::{
    self, DayProblem, GeneralRules, LeavingProblem, ReturningProblem, TextProblem, WeekendRules,
    check_general, check_weekend,
};

use super::time::{at, clock, day_of, format_day, minute_of};
use super::{
    GeneralOutingCheck, GeneralOutingRules, OutingKind, OutingMoment, WeekendOutingCheck,
    WeekendOutingRules,
};

impl GeneralOutingRules {
    /// The rules as `vtop-proto` checks them.
    pub fn shared(&self) -> GeneralRules<'_> {
        GeneralRules {
            kind: match self.kind {
                OutingKind::Vacation => outing::OutingKind::Vacation,
                OutingKind::General | OutingKind::Weekend => outing::OutingKind::General,
            },
            out_hours: &self.out_hours,
            in_hours: &self.in_hours,
            place_max_length: self.place_max_length,
            purpose_max_length: self.purpose_max_length,
            max_days_ahead: self.max_days_ahead,
            max_days_away: self.max_days_away,
        }
    }
}

/// The earliest and latest times a general outing form offers for `hours`.
/// The page's select order is not trusted: `vtop-proto`'s `offered` reads
/// the latest hour wherever it sits in the list, so the window is the
/// min/max, not the first/last entries (an unsorted list read backwards
/// here, and the form started outside the hours it offered).
pub fn window(hours: &[u8]) -> Option<(i32, i32)> {
    // An hour past 23 is drift (a cached or hand-built rule): it is not a
    // time of day, and as the window's end it wrapped the clock label and
    // started the form at minute 1440+, which no check accepts.
    let valid = || hours.iter().filter(|hour| **hour < 24);
    Some((
        i32::from(*valid().min()?) * 60,
        i32::from(*valid().max()?) * 60,
    ))
}

fn text_error(problem: Option<TextProblem>, missing: &str) -> Option<String> {
    problem.map(|problem| match problem {
        TextProblem::Missing => missing.to_string(),
        TextProblem::TooLong { max_length } => format!("At most {max_length} characters"),
    })
}

impl GeneralOutingCheck {
    pub fn first(&self) -> Option<String> {
        [&self.place, &self.purpose, &self.leaving, &self.returning]
            .into_iter()
            .flatten()
            .next()
            .cloned()
    }
}

impl WeekendOutingCheck {
    pub fn first(&self) -> Option<String> {
        [&self.purpose, &self.day, &self.contact]
            .into_iter()
            .flatten()
            .next()
            .cloned()
    }
}

pub fn general_check(
    rules: &GeneralOutingRules,
    place: &str,
    purpose: &str,
    leaving: OutingMoment,
    returning: OutingMoment,
    now: (i32, i32),
) -> GeneralOutingCheck {
    let problems = check_general(
        &rules.shared(),
        place,
        purpose,
        at(leaving),
        at(returning),
        i64::from(now.0) * 1440 + i64::from(now.1),
    );
    let leaving_error = problems.leaving.and_then(|problem| match problem {
        LeavingProblem::TooFarAhead { last_day } => Some(format!(
            "You can apply up to {} days ahead (by {}).",
            rules.max_days_ahead,
            format_day(
                last_day.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                "d MMM"
            )
        )),
        // Never let the problem vanish when no valid window can be
        // named (every offered hour drifted past 23).
        LeavingProblem::OutsideHours => Some(window(&rules.out_hours).map_or_else(
            || "Leave at one of the offered times".to_string(),
            |(a, b)| format!("Leave between {} and {}", clock(a), clock(b)),
        )),
        LeavingProblem::TooSoon { earliest } => Some(format!(
            "{}: leave after {}, {}",
            if rules.shared().notice_minutes() > 0 {
                "Needs 24 h notice"
            } else {
                "That time has passed"
            },
            format_day(day_of(earliest), "EEE d MMM"),
            clock(minute_of(earliest))
        )),
    });
    let returning_error = problems.returning.and_then(|problem| match problem {
        ReturningProblem::OutsideHours => Some(window(&rules.in_hours).map_or_else(
            || "Be back at one of the offered times".to_string(),
            |(a, b)| format!("Be back between {} and {}", clock(a), clock(b)),
        )),
        ReturningProblem::NotAfterLeaving => {
            Some("Return time must be after your leaving time.".into())
        }
        ReturningProblem::TooLong { last_day } => Some(format!(
            "You can stay up to {} days (back by {}).",
            rules.max_days_away,
            format_day(
                last_day.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32,
                "d MMM"
            )
        )),
    });
    let away = (leaving_error.is_none() && returning_error.is_none())
        .then(|| trip_length(at(returning) - at(leaving)))
        .filter(|length| !length.is_empty())
        .map(|length| format!("Away for {length}"));
    GeneralOutingCheck {
        place: text_error(problems.place, "Add where you're going"),
        purpose: text_error(problems.purpose, "Add why you're going"),
        leaving: leaving_error,
        returning: returning_error,
        away,
    }
}

/// "1 d 3 h", "5 h 30 min".
pub fn trip_length(span: i64) -> String {
    if span <= 0 {
        return String::new();
    }
    let (days, hours, minutes) = (span / 1440, span / 60 % 24, span % 60);
    [
        (days > 0).then(|| format!("{days} d")),
        (hours > 0).then(|| format!("{hours} h")),
        // Minutes count past a day too: 1 d 30 min is not "1 d".
        (minutes > 0).then(|| format!("{minutes} min")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ")
}

/// A leaving time VTOP will accept: just over the notice from now (ten
/// minutes of slack while the form is filled in), on the next half hour,
/// moved into the offered hours.
pub fn earliest_leaving(rules: &GeneralOutingRules, (today, minute): (i32, i32)) -> OutingMoment {
    let notice = i64::from(today) * 1440 + i64::from(minute) + rules.shared().notice_minutes() + 10;
    // Up to the next half hour, exact halves kept; `rem_euclid` so a
    // pre-1970 moment rounds the same way instead of skipping a half.
    let candidate = notice + (30 - notice.rem_euclid(30)) % 30;
    let (day, minute) = (day_of(candidate), minute_of(candidate));
    let Some((earliest, latest)) = window(&rules.out_hours) else {
        return OutingMoment { day, minute };
    };
    if minute < earliest {
        return OutingMoment {
            day,
            minute: earliest,
        };
    }
    if minute > latest {
        return OutingMoment {
            day: day.saturating_add(1),
            minute: earliest,
        };
    }
    // Inside the window is not enough when the offered hours have gaps
    // (only 6 and 22 listed): the form must start at an hour `offered`
    // accepts, so move to the next listed hour, or tomorrow's earliest.
    if vtop_proto::outing::offered(&rules.out_hours, minute) {
        return OutingMoment { day, minute };
    }
    match rules
        .out_hours
        .iter()
        .map(|hour| i32::from(*hour) * 60)
        .filter(|hour| *hour > minute && *hour < 24 * 60)
        .min()
    {
        Some(next) => OutingMoment { day, minute: next },
        None => OutingMoment {
            day: day.saturating_add(1),
            minute: earliest,
        },
    }
}

/// The latest return VTOP offers on the leaving day, else the next day.
pub fn default_return(rules: &GeneralOutingRules, leaving: OutingMoment) -> OutingMoment {
    let latest = window(&rules.in_hours).map_or(20 * 60, |(_, latest)| latest);
    let same_day = OutingMoment {
        day: leaving.day,
        minute: latest,
    };
    if at(same_day) > at(leaving) {
        same_day
    } else {
        OutingMoment {
            day: leaving.day.saturating_add(1),
            minute: latest,
        }
    }
}

impl WeekendOutingRules {
    fn shared(&self) -> WeekendRules<'_> {
        WeekendRules {
            purpose_max_length: self.purpose_max_length,
            max_days_ahead: self.max_days_ahead,
            weekdays: &self.weekdays,
        }
    }
}

/// [`outing::weekend_dates`] as epoch days.
pub fn weekend_dates(rules: &WeekendOutingRules, today: i32) -> Vec<i32> {
    outing::weekend_dates(&rules.shared(), i64::from(today))
        .into_iter()
        // A day past i32::MAX cast down wraps to a date in the past.
        .filter_map(|day| i32::try_from(day).ok())
        .collect()
}

pub fn weekend_check(
    rules: &WeekendOutingRules,
    purpose: &str,
    day: Option<i32>,
    contact: &str,
    today: i32,
) -> WeekendOutingCheck {
    let problems = check_weekend(
        &rules.shared(),
        purpose,
        day.map(i64::from),
        contact,
        i64::from(today),
    );
    WeekendOutingCheck {
        purpose: text_error(problems.purpose, "Add why you're going"),
        day: problems.day.map(|problem| match problem {
            DayProblem::Missing => "Pick a day".into(),
            DayProblem::NotOffered => "VTOP doesn't allow weekend outings on this day.".into(),
        }),
        contact: problems
            .contact
            .map(|_| "Enter a 10-digit mobile number.".into()),
    }
}
