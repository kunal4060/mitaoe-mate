//! Biometric history: each day's face and fingerprint punches, newest first,
//! as entries, exits or plain punches with their place.

use vtop_proto::dates;
use vtop_proto::types::{BiometricData, BiometricRecord};
use vtop_proto::{VtopError, VtopResult};

/// The most days a range covers.
pub const MAX_RANGE_DAYS: i32 = 14;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct BiometricDay {
    /// Days since 1970-01-01, in India.
    pub day: i32,
    /// Unix seconds.
    pub updated_at: i64,
    /// Fetched after the day ended in India: VTOP adds no more punches, so
    /// a range serves it from the cache.
    pub complete: bool,
    /// Newest first.
    pub punches: Vec<Punch>,
    pub entries: i32,
    pub exits: i32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Punch {
    /// Minutes since midnight; none when VTOP's time doesn't read as one.
    pub minute: Option<i32>,
    /// VTOP's time ("13:16:05"), for when `minute` is none.
    pub time: String,
    pub kind: PunchKind,
    /// "MH2" of "MH2-FACE-IN-5".
    pub place: String,
    /// VTOP's venue, as given.
    pub venue: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PunchKind {
    Entry,
    Exit,
    Other,
}

/// `from..=to`, checked to be 1..=[`MAX_RANGE_DAYS`] days.
pub fn validate_range(from: i32, to: i32) -> VtopResult<std::ops::RangeInclusive<i32>> {
    // i64 arithmetic: `to - from` overflows (panics in debug) for
    // extreme caller-supplied endpoints such as i32::MIN..=i32::MAX.
    if to < from || i64::from(to) - i64::from(from) >= i64::from(MAX_RANGE_DAYS) {
        return Err(VtopError::ConfigurationError(format!(
            "Pick a range between 1 and {MAX_RANGE_DAYS} days."
        )));
    }
    Ok(from..=to)
}

/// Days since 1970-01-01 → VTOP's "DD/MM/YYYY".
pub fn vtop_date(day: i32) -> String {
    let (year, month, date) = dates::civil_date(i64::from(day));
    format!("{date:02}/{month:02}/{year:04}")
}

/// Fetched once `day` was over in India. An `update_time` past
/// `i64::MAX` is corrupt, not proof of a fetch after the day: treating
/// it as the far future would serve the day from cache forever.
pub fn is_complete(day: i32, data: &BiometricData) -> bool {
    i64::try_from(data.update_time)
        .is_ok_and(|secs| dates::ist_day_from_secs(secs) > i64::from(day))
}

impl BiometricDay {
    pub fn new(day: i32, data: &BiometricData) -> Self {
        let mut punches: Vec<(i32, Punch)> = data
            .records
            .iter()
            .map(|record| (seconds(&record.punch_time), Punch::from(record)))
            .collect();
        punches.sort_by_key(|(seconds, _)| std::cmp::Reverse(*seconds));
        let punches: Vec<Punch> = punches.into_iter().map(|(_, punch)| punch).collect();
        let count = |kind| punches.iter().filter(|punch| punch.kind == kind).count() as i32;
        Self {
            day,
            // Corrupt stamp past i64::MAX reads as epoch (stale), never
            // the far future: MAX would look freshly fetched forever.
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            complete: is_complete(day, data),
            entries: count(PunchKind::Entry),
            exits: count(PunchKind::Exit),
            punches,
        }
    }
}

impl From<&BiometricRecord> for Punch {
    fn from(record: &BiometricRecord) -> Self {
        let venue = record.venue.trim().to_string();
        let upper = venue.to_uppercase();
        let has_token = |want: &str| {
            upper
                .split(|c: char| !c.is_ascii_alphanumeric())
                .any(|token| token == want)
        };
        // Both tokens ("IN-OUT GATE") name a place, not a direction:
        // guessing Exit would skew the entry/exit counts.
        let kind = match (has_token("IN"), has_token("OUT")) {
            (true, false) => PunchKind::Entry,
            (false, true) => PunchKind::Exit,
            _ => PunchKind::Other,
        };
        Self {
            minute: minute(&record.punch_time),
            time: record.punch_time.trim().to_string(),
            kind,
            place: venue
                .split('-')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string(),
            venue,
        }
    }
}

/// "13:16:05" → 796; VTOP sometimes drops the minute's leading zero ("13:1").
/// A present-but-invalid seconds field ("13:16:99") or extra fields make
/// the whole time unreadable, not a valid minute.
fn minute(time: &str) -> Option<i32> {
    let (hour, minute, _) = parse_time(time)?;
    Some(hour * 60 + minute)
}

/// `HH:MM[:SS]`, each field one or two digits. Signed fields
/// ("+13:+05", "-0:00") parse as integers but are not times VTOP
/// writes; accepting them invents a minute for a corrupt punch.
fn parse_time(time: &str) -> Option<(i32, i32, i32)> {
    let field = |part: &str| {
        let part = part.trim();
        (!part.is_empty() && part.len() <= 2 && part.bytes().all(|byte| byte.is_ascii_digit()))
            .then(|| part.parse::<i32>().ok())
            .flatten()
    };
    let mut parts = time.trim().split(':');
    let hour = field(parts.next()?)?;
    let minute = field(parts.next()?)?;
    let second = match parts.next() {
        Some(second) => field(second)?,
        None => 0,
    };
    if parts.next().is_some()
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(0..60).contains(&second)
    {
        return None;
    }
    Some((hour, minute, second))
}

/// Seconds since midnight, for ordering. Unreadable or out-of-range
/// times ("?", "25:99:99") sort last (-1), never ahead of a real
/// late punch or tied with a real midnight punch.
fn seconds(time: &str) -> i32 {
    parse_time(time).map_or(-1, |(hour, minute, second)| {
        hour * 3600 + minute * 60 + second
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(time: &str, venue: &str) -> BiometricRecord {
        BiometricRecord {
            serial: "1".into(),
            punch_date: "18/07/2026".into(),
            punch_time: time.into(),
            venue: venue.into(),
        }
    }

    /// 2026-07-18.
    const DAY: i32 = 20_652;

    fn data(records: Vec<BiometricRecord>, update_time: u64) -> BiometricData {
        BiometricData {
            records,
            requested_date: "18/07/2026".into(),
            update_time,
        }
    }

    #[test]
    fn dates_read_as_vtop_writes_them() {
        assert_eq!(vtop_date(DAY), "18/07/2026");
        assert_eq!(vtop_date(0), "01/01/1970");
        assert!(vtop_proto::inputs::BiometricDate::parse(&vtop_date(DAY)).is_ok());
    }

    #[test]
    fn punches_sort_newest_first_with_kind_and_place() {
        let day = BiometricDay::new(
            DAY,
            &data(
                vec![
                    record("08:05:00", "AB1-FACE-IN-2"),
                    record("19:38", "MH2-IN-6-(349)"),
                    record("13:1", "MH2-FACE-OUT-5"),
                    record("?", "LIBRARY"),
                ],
                0,
            ),
        );
        let times: Vec<_> = day.punches.iter().map(|p| p.minute).collect();
        assert_eq!(times, [Some(1178), Some(781), Some(485), None]);
        let kinds: Vec<_> = day.punches.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                PunchKind::Entry,
                PunchKind::Exit,
                PunchKind::Entry,
                PunchKind::Other
            ]
        );
        assert_eq!(day.punches[0].place, "MH2");
        assert_eq!(day.punches[3].place, "LIBRARY");
        assert_eq!(day.punches[3].time, "?");
        assert_eq!((day.entries, day.exits), (2, 1));
    }

    #[test]
    fn punch_kind_matches_word_and_hyphen_boundaries_without_false_positives() {
        for (venue, expected) in [
            ("MH2-IN", PunchKind::Entry),
            ("GATE OUT", PunchKind::Exit),
            ("AB1-FACE-IN-2", PunchKind::Entry),
            ("OUT-GATE", PunchKind::Exit),
            ("MAIN-GATE", PunchKind::Other),
            ("ADMIN-BLOCK", PunchKind::Other),
            ("MH2-IN-OUT-GATE", PunchKind::Other),
        ] {
            let punch = Punch::from(&record("10:00", venue));
            assert_eq!(punch.kind, expected, "{venue}");
        }
    }

    #[test]
    fn a_day_is_complete_once_fetched_after_it_ended_in_india() {
        // 2026-07-18 23:59 IST and 2026-07-19 00:00 IST.
        let last_minute = (i64::from(DAY + 1) * 86_400 - 19_800 - 60) as u64;
        assert!(!is_complete(DAY, &data(vec![], last_minute)));
        assert!(is_complete(DAY, &data(vec![], last_minute + 60)));
    }

    #[test]
    fn ranges_are_one_to_fourteen_days() {
        assert_eq!(validate_range(DAY, DAY).unwrap().count(), 1);
        assert_eq!(validate_range(DAY, DAY + 13).unwrap().count(), 14);
        assert!(validate_range(DAY, DAY + 14).is_err());
        assert!(validate_range(DAY, DAY - 1).is_err());
        // Extreme endpoints must error, not overflow.
        assert!(validate_range(i32::MIN, i32::MAX).is_err());
    }

    #[test]
    fn unreadable_times_sort_after_midnight_not_before_late_punches() {
        let day = BiometricDay::new(
            DAY,
            &data(
                vec![
                    record("?", "LIBRARY"),
                    record("00:00:00", "MH2-IN-1"),
                    record("25:99:99", "MH2-OUT-1"),
                    record("23:59:59", "MH2-OUT-2"),
                    record("13:16:99", "MH2-IN-2"),
                ],
                0,
            ),
        );
        let times: Vec<_> = day.punches.iter().map(|p| p.time.as_str()).collect();
        assert_eq!(times[0], "23:59:59");
        assert_eq!(times[1], "00:00:00");
        assert!(day.punches[2..].iter().all(|p| p.minute.is_none()));
    }

    #[test]
    fn signed_fields_are_not_times_and_a_corrupt_stamp_is_not_complete() {
        for time in ["+13:+05", "-0:00", "13:-1", "013:16"] {
            assert_eq!(minute(time), None, "{time}");
            assert_eq!(seconds(time), -1, "{time}");
        }
        assert_eq!(minute("13:1"), Some(781));
        assert!(!is_complete(DAY, &data(vec![], u64::MAX)));
        assert_eq!(
            BiometricDay::new(DAY, &data(vec![], u64::MAX)).updated_at,
            0
        );
    }
}
