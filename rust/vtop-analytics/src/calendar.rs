//! The academic calendar: VTOP's entries classified per day, the month view,
//! and what the timetable needs (class days, Lab FATs, exams, days left).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use vtop_proto::dates::{self, Weekday};
use vtop_proto::types::{AcademicCalendarData, CalendarEntry};

use crate::records::{CalendarMark, ClassDay, epoch_day};

/// What a calendar day is.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum CalendarKind {
    /// Classes as usual; `title` names any event on the day.
    Instructional,
    /// Classes on a day that is usually off, or on another weekday's
    /// timetable: `follows` is that weekday (0 = Monday) when VTOP names it.
    WorkingDay {
        follows: Option<i32>,
    },
    /// A class day whose labs are the lab exam; theory classes meet.
    LabFat,
    Holiday,
    NoInstructional,
    /// "CAT-I", "CAT-II", "FAT".
    Exam {
        name: String,
    },
    /// Something the app does not know; no classes.
    Other,
}

/// The semester calendar, ready to draw.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct AcademicCalendar {
    pub semester_id: String,
    /// Unix seconds.
    pub updated_at: i64,
    /// Today in India, days since 1970-01-01; `days_left` counts from it.
    pub today: i32,
    /// Every month from the first listed day's to the last's.
    pub months: Vec<CalendarMonth>,
    /// Instructional days after today.
    pub days_left: i32,
    /// The next weekday holiday from today on (Sundays are always off).
    pub next_holiday: Option<CalendarDay>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarMonth {
    /// `YYYY-MM`.
    pub month: String,
    /// Every day of the month, listed or not, from the 1st.
    pub days: Vec<CalendarDay>,
    /// The rows touching this month, in date order; a run from a
    /// neighbouring month is included whole.
    pub events: Vec<CalendarEvent>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarDay {
    /// Days since 1970-01-01.
    pub day: i32,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The most notable entry's kind (exam over Lab FAT over holiday over
    /// class day); none when the calendar does not list the day.
    pub kind: Option<CalendarKind>,
    pub mark: Option<CalendarMark>,
    /// "Deepavali", "CAT-II", "Lab FAT", "No instructional day"; empty when
    /// not listed.
    pub title: String,
    /// Whether this day has its own specific name (e.g. "Deepavali"), rather than a generic
    /// "Holiday" or "No instructional day".
    pub named: bool,
    /// VTOP's text for every entry of the day: "Holiday (Deepavali)".
    pub label: String,
}

/// One row of a month's list: a day, or a run of days with the same title
/// (an exam, the Lab FAT, back-to-back days off).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarEvent {
    /// Days since 1970-01-01, ends included.
    pub first: i32,
    pub last: i32,
    /// `YYYY-MM-DD`.
    pub first_date: String,
    pub last_date: String,
    pub kind: CalendarKind,
    pub mark: CalendarMark,
    /// The row's name; "3 days off" for days off with different reasons.
    pub title: String,
    /// The reasons inside a run of days off, each over its own days (one
    /// part when they all have the same reason).
    pub parts: Vec<CalendarEventPart>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct CalendarEventPart {
    pub first: i32,
    pub last: i32,
    pub mark: CalendarMark,
    pub title: String,
}

/// One classified entry.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    kind: CalendarKind,
    mark: CalendarMark,
    title: String,
    label: String,
}

impl Entry {
    fn of(entry: &CalendarEntry, day: i32) -> Self {
        let raw = entry.kind.trim();
        // Collapse internal runs of whitespace: "Instructional  Day"
        // is the same kind as "Instructional Day".
        let kind = raw
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let note = entry.note.trim();
        // Collapse whitespace runs as in the kind above: "LAB  FAT"
        // is the Lab FAT and "Working  Day" a plain working day, not
        // a named special event. The title keeps VTOP's spelling.
        let note_lower = note
            .to_lowercase()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let plain_note =
            note.is_empty() || note_lower == "workingday" || note_lower == "working day";
        let (kind, mark, title) = if kind == "instructional day" {
            let today_wd = dates::weekday(i64::from(day));
            let follows =
                day_order(&note_lower).filter(|&order| order != i32::from(today_wd.mon0()));
            if contains_phrase(&note_lower, "lab fat") {
                (
                    CalendarKind::LabFat,
                    CalendarMark::LabFat,
                    "Lab FAT".to_string(),
                )
            } else if follows.is_some() || today_wd == Weekday::Sunday {
                let title = if plain_note { "Working day" } else { note };
                (
                    CalendarKind::WorkingDay { follows },
                    CalendarMark::Special,
                    title.to_string(),
                )
            } else if plain_note {
                (
                    CalendarKind::Instructional,
                    CalendarMark::Classes,
                    raw.to_string(),
                )
            } else {
                (
                    CalendarKind::Instructional,
                    CalendarMark::Special,
                    note.to_string(),
                )
            }
        } else if kind == "holiday" {
            let title = if note.is_empty() { "Holiday" } else { note };
            (
                CalendarKind::Holiday,
                CalendarMark::Holiday,
                title.to_string(),
            )
        } else if kind.starts_with("no instructional") {
            let title = if note.is_empty() || note_lower == "no instructional day" {
                "No instructional day"
            } else {
                note
            };
            (
                CalendarKind::NoInstructional,
                CalendarMark::NoClasses,
                title.to_string(),
            )
        } else if is_exam(&kind) || contains_phrase(&note_lower, "exam") {
            let name = exam_name(raw);
            (
                CalendarKind::Exam { name: name.clone() },
                CalendarMark::Exam,
                name,
            )
        } else {
            let title = if note.is_empty() { raw } else { note };
            (
                CalendarKind::Other,
                CalendarMark::Special,
                title.to_string(),
            )
        };
        let label = if note.is_empty() || collapse_lower(note) == collapse_lower(raw) {
            raw.to_string()
        } else {
            format!("{raw} ({note})")
        };
        Self {
            kind,
            mark,
            title,
            label,
        }
    }

    fn day_off(&self) -> bool {
        matches!(self.mark, CalendarMark::Holiday | CalendarMark::NoClasses)
    }

    /// A day off with its own name, not the weekly "Holiday" Sunday or a
    /// plain "No instructional day".
    fn named(&self) -> bool {
        // Whitespace runs collapsed, as in `Entry::of`: a generic
        // "Working  Day" title is not a named event.
        !matches!(
            collapse_lower(&self.title).as_str(),
            "holiday" | "no instructional day" | "no instructional" | "working day"
        )
    }

    /// Which day of a run of days off names it: a named holiday, then a
    /// named no-class day, then a plain holiday.
    fn day_off_rank(&self) -> u8 {
        match (self.named(), self.mark == CalendarMark::Holiday) {
            (true, true) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (false, false) => 3,
        }
    }
}

/// Lower-cased with whitespace runs collapsed to one space, so
/// spelling jitter ("Working  Day", a tab) compares equal.
fn collapse_lower(text: &str) -> String {
    text.to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The weekday (0 = Monday) a note names, e.g. "Monday Day Order",
/// "Working Day - TUE timetable".
fn day_order(note: &str) -> Option<i32> {
    note.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|word| word.len() >= 3)
        .find_map(Weekday::parse_word_ascii_ci)
        .map(|day| i32::from(day.mon0()))
}

/// Whether `phrase` occurs in `text` on word boundaries, so "example"
/// is not an exam and "lab fatality" is not a Lab FAT.
fn contains_phrase(text: &str, phrase: &str) -> bool {
    let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
    text.match_indices(phrase).any(|(at, _)| {
        boundary(text.get(..at).and_then(|head| head.chars().next_back()))
            && boundary(
                text.get(at + phrase.len()..)
                    .and_then(|tail| tail.chars().next()),
            )
    })
}

fn is_exam(kind: &str) -> bool {
    let words: Vec<&str> = kind
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    words.iter().any(|word| {
        matches!(
            *word,
            "cat" | "fat" | "exam" | "exams" | "assessment" | "test"
        ) || word.strip_prefix("cat").is_some_and(|rest| {
            // "CAT1" / "CATII" are exams; "catalogue" is not.
            !rest.is_empty()
                && (rest.chars().all(|c| c.is_ascii_digit())
                    || matches!(rest, "i" | "ii" | "iii" | "iv" | "v"))
        })
    })
}

/// One name for an exam: the calendar's "CAT - II" or "Final Assessment
/// Test", the exam schedule's "CAT2" or "FAT", all read "CAT-II" / "FAT".
pub fn exam_name(raw: &str) -> String {
    // Collapse whitespace runs: "Final  Assessment Test" is the FAT,
    // not a separate exam group from "Final Assessment Test".
    let kind = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let kind = kind.as_str();
    let lower = kind.to_lowercase();
    if lower == "final assessment test" || lower == "fat" {
        return "FAT".to_string();
    }
    if let Some(rest) = lower.strip_prefix("cat") {
        let number = rest.trim_start().trim_start_matches('-').trim();
        let roman = match number {
            "1" => Some("I"),
            "2" => Some("II"),
            "3" => Some("III"),
            "4" => Some("IV"),
            "5" => Some("V"),
            _ => None,
        };
        if let Some(roman) = roman {
            return format!("CAT-{roman}");
        }
        if matches!(number, "i" | "ii" | "iii" | "iv" | "v") {
            return format!("CAT-{}", number.to_uppercase());
        }
    }
    kind.replace(" - ", "-")
}

/// The calendar as the timetable and the month view use it.
#[derive(Debug, Default)]
pub struct SemesterCalendar {
    /// Every entry of each listed day, in VTOP's order.
    entries: BTreeMap<i32, Vec<Entry>>,
    instructional: BTreeSet<i32>,
    /// Class days marked Lab FAT: labs on them are the lab exam.
    lab_fat_days: BTreeSet<i32>,
    /// The weekday each class day follows when it is not its own.
    follows: HashMap<i32, i32>,
    /// Each exam by its first day, in date order.
    exams: Vec<(i32, String)>,
    /// Weekday holidays (Sundays are always off), in date order.
    holidays: Vec<i32>,
}

impl SemesterCalendar {
    /// Uses the "General (Semester)" entries when there are any: the
    /// combined view also lists other class groups' days.
    pub fn of(data: &AcademicCalendarData) -> Self {
        let general: Vec<&CalendarEntry> = data
            .entries
            .iter()
            .filter(|entry| {
                // Collapse whitespace runs: "General\t(Semester)" is
                // still the general group, not a reason to fall back
                // to every class group's entries.
                let group = entry
                    .group
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                group == "general" || group.starts_with("general ") || group.starts_with("general(")
            })
            .collect();
        let entries = if general.is_empty() {
            data.entries.iter().collect()
        } else {
            general
        };
        let mut calendar = Self::default();
        let mut exams: HashMap<String, i32> = HashMap::new();
        for raw in entries {
            let Some(day) = epoch_day(&raw.date) else {
                continue;
            };
            let entry = Entry::of(raw, day);
            // Entry::of collapses whitespace in the kind ("Instructional
            //  Day"); keying off the raw text here would classify such a
            // day LabFat/WorkingDay yet never register it as a class day.
            if matches!(
                entry.kind,
                CalendarKind::Instructional
                    | CalendarKind::WorkingDay { .. }
                    | CalendarKind::LabFat
            ) {
                calendar.instructional.insert(day);
                if entry.kind == CalendarKind::LabFat {
                    calendar.lab_fat_days.insert(day);
                }
                // A Lab FAT day can also follow another weekday's
                // timetable ("LAB FAT - Monday Day Order"); its kind
                // is LabFat, so read the order from the note itself.
                if let Some(order) = day_order(&raw.note.to_lowercase())
                    .filter(|&order| order != i32::from(dates::weekday(i64::from(day)).mon0()))
                {
                    calendar.follows.insert(day, order);
                }
            }
            if let CalendarKind::Exam { name } = &entry.kind {
                let start = exams.entry(name.clone()).or_insert(day);
                *start = (*start).min(day);
            }
            if entry.kind == CalendarKind::Holiday
                && dates::weekday(i64::from(day)) != Weekday::Sunday
            {
                calendar.holidays.push(day);
            }
            calendar.entries.entry(day).or_default().push(entry);
        }
        calendar.holidays.sort_unstable();
        calendar.holidays.dedup();
        calendar.exams = exams.into_iter().map(|(name, day)| (day, name)).collect();
        calendar.exams.sort();
        calendar
    }

    pub fn is_empty(&self) -> bool {
        self.instructional.is_empty()
    }

    /// The day's most notable entry (exam over Lab FAT over holiday over
    /// class day). Within one mark a named entry beats a generic one
    /// ("Deepavali" over a duplicate plain "Holiday", whichever order
    /// VTOP listed them in), and any remaining tie keeps VTOP's first
    /// entry: `min_by_key` alone returns the *last* minimum, so the
    /// day's title and named flag flipped with listing order.
    fn entry_on(&self, day: i32) -> Option<&Entry> {
        self.entries
            .get(&day)?
            .iter()
            .enumerate()
            .min_by_key(|(index, entry)| (entry.mark as u8, !entry.named(), *index))
            .map(|(_, entry)| entry)
    }

    /// Whether any entry of `day` calls classes off. Not just the most
    /// notable one: a Lab FAT outranks a holiday for display, but a day
    /// listed as both holds no classes — the holiday wins.
    fn blocked(&self, day: i32) -> bool {
        self.entries.get(&day).is_some_and(|entries| {
            entries.iter().any(|entry| {
                matches!(
                    entry.mark,
                    CalendarMark::Holiday | CalendarMark::NoClasses | CalendarMark::Exam
                )
            })
        })
    }

    /// The day's most notable kind, and whether a day off has its own name
    /// (a festival, not the weekly Sunday).
    pub fn kind_on(&self, day: i32) -> Option<(CalendarKind, bool)> {
        self.entry_on(day)
            .map(|entry| (entry.kind.clone(), entry.day_off() && entry.named()))
    }

    /// Each exam's first and last listed day, by first day.
    pub fn exam_spans(&self) -> Vec<(String, i32, i32)> {
        let mut spans: Vec<(String, i32, i32)> = Vec::new();
        for (&day, entries) in &self.entries {
            for entry in entries {
                let CalendarKind::Exam { name } = &entry.kind else {
                    continue;
                };
                match spans.iter_mut().find(|(seen, _, _)| seen == name) {
                    Some(span) => span.2 = span.2.max(day),
                    None => spans.push((name.clone(), day, day)),
                }
            }
        }
        spans
    }

    /// Whether `day`'s most notable entry has its own name (not generic "Holiday" /
    /// "No instructional day").
    pub fn day_named(&self, day: i32) -> bool {
        self.entry_on(day).is_some_and(Entry::named)
    }

    /// The day's mark and title, for the agenda. The day header beside
    /// "Today" is narrow, so a long title VTOP uses gets a short name there;
    /// the calendar screen keeps VTOP's.
    pub fn mark_on(&self, day: i32) -> Option<(CalendarMark, String)> {
        self.entry_on(day).map(|entry| {
            let title = if collapse_lower(&entry.title) == "first instructional day" {
                "First day".to_string()
            } else {
                entry.title.clone()
            };
            (entry.mark, title)
        })
    }

    /// Whether the calendar decides `day`: every day up to the last listed
    /// one. VTOP lists the semester from its first month, so a day before the
    /// first listed day has no classes. After the last listed day the plain
    /// timetable applies, in case later months are not listed yet.
    pub fn covers(&self, day: i32) -> bool {
        self.entries
            .keys()
            .next_back()
            .is_some_and(|&last| day <= last)
    }

    /// The timetable weekday (0 = Monday) `day` follows: its own, or the
    /// one a working day names.
    pub fn weekday_of(&self, day: i32) -> i32 {
        self.follows
            .get(&day)
            .copied()
            .unwrap_or_else(|| i32::from(dates::weekday(i64::from(day)).mon0()))
    }

    /// Whether classes of this kind are held on `day`: on class days, and
    /// for labs only before the first Lab FAT day that actually holds
    /// the lab exam (a Lab FAT day also listed as a holiday holds no
    /// exam, so regular labs keep meeting until the real one).
    pub fn holds_classes(&self, day: i32, lab: bool) -> bool {
        // VTOP can list a day as both instructional and a holiday or
        // exam; the day-off entry decides (see `blocked`).
        let first_lab_fat = self.lab_fat_days.iter().find(|&&fat| !self.blocked(fat));
        self.instructional.contains(&day)
            && !self.blocked(day)
            && (!lab || first_lab_fat.is_none_or(|&start| day < start))
    }

    /// How a class of this kind goes on `day`. On Lab FAT days a course's
    /// lab is its Lab FAT on the first such day it has a lab
    /// (`lab_weekdays`, 0 = Monday); its other labs those days don't meet.
    pub fn class_day(&self, day: i32, lab: bool, lab_weekdays: &[i32]) -> ClassDay {
        if !self.covers(day) {
            return ClassDay::Held;
        }
        // A Lab FAT day also listed as a holiday/exam is off, not the
        // lab exam: the holiday wins, as in holds_classes.
        if self.blocked(day) {
            return ClassDay::Off;
        }
        if lab && self.lab_fat_days.contains(&day) {
            // A Lab FAT day also listed as a holiday/exam holds no lab
            // exam (above), so it cannot be a course's first one
            // either: the course's exam moves to its next lab day in
            // the run instead of vanishing altogether.
            let first = self
                .lab_fat_days
                .iter()
                .find(|&&fat| lab_weekdays.contains(&self.weekday_of(fat)) && !self.blocked(fat));
            return if first == Some(&day) {
                ClassDay::LabFat
            } else {
                ClassDay::Off
            };
        }
        if self.holds_classes(day, lab) {
            ClassDay::Held
        } else {
            ClassDay::Off
        }
    }

    /// Every class day, in date order. A day also listed as a holiday
    /// or exam holds no classes (see `holds_classes`), so it is not one.
    pub fn class_days(&self) -> Vec<i32> {
        self.instructional
            .iter()
            .copied()
            .filter(|&day| self.holds_classes(day, false))
            .collect()
    }

    /// Weekday holidays (Sundays left out), in date order.
    pub fn holidays(&self) -> &[i32] {
        &self.holidays
    }

    /// The last listed day (after the exams).
    pub fn last_listed_day(&self) -> Option<i32> {
        self.entries.keys().next_back().copied()
    }

    pub fn first_class_day(&self) -> Option<i32> {
        self.instructional
            .iter()
            .copied()
            .find(|&day| self.holds_classes(day, false))
    }

    /// The last day theory classes meet.
    pub fn last_class_day(&self) -> Option<i32> {
        self.instructional
            .iter()
            .rev()
            .copied()
            .find(|&day| self.holds_classes(day, false))
    }

    /// The first exam starting after `day`, whether or not classes come
    /// before it.
    pub fn upcoming_exam(&self, day: i32) -> Option<(i32, String)> {
        self.exams.iter().find(|(start, _)| *start > day).cloned()
    }

    /// The month view as of `today`.
    pub fn view(&self, data: &AcademicCalendarData, today: i32) -> AcademicCalendar {
        let events = self.events();
        let mut months = Vec::new();
        if let (Some(&first), Some(&last)) =
            (self.entries.keys().next(), self.entries.keys().next_back())
        {
            // A semester spans months, not millennia: a corrupt entry
            // dated year 999999 beside a real one must not make the
            // view build every month (and day) in between. Past a
            // generous contiguous span, only months holding entries
            // are built, so work stays proportional to the input.
            let starts: Vec<i32> = if i64::from(last) - i64::from(first) <= 800 {
                let mut starts = Vec::new();
                let mut start = month_start(first);
                while start <= last {
                    starts.push(start);
                    // Saturating: a month starting within 31 days of
                    // i32::MAX has no representable next month, and
                    // `month_start` then returns this same start.
                    let next = month_start(start.saturating_add(31));
                    if next <= start {
                        break;
                    }
                    start = next;
                }
                starts
            } else {
                self.entries
                    .keys()
                    .map(|&day| month_start(day))
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect()
            };
            for start in starts {
                let next = month_start(start.saturating_add(31));
                // The last representable month ends at i32::MAX, not
                // at a next-month start that cannot be represented.
                let end = if next > start {
                    i64::from(next)
                } else {
                    i64::from(i32::MAX) + 1
                };
                months.push(CalendarMonth {
                    month: {
                        let (year, month, _) = dates::civil_date(i64::from(start));
                        format!("{year:04}-{month:02}")
                    },
                    days: (i64::from(start)..end)
                        .map(|day| self.day(day as i32))
                        .collect(),
                    events: events
                        .iter()
                        .filter(|event| event.last >= start && i64::from(event.first) < end)
                        .cloned()
                        .collect(),
                });
            }
        }
        AcademicCalendar {
            semester_id: data.semester_id.clone(),
            // Corrupt stamp past i64::MAX reads as epoch (stale), never
            // the far future: MAX would look freshly fetched forever.
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
            today,
            months,
            days_left: self
                .instructional
                .range(today.saturating_add(1)..)
                .filter(|&&day| self.holds_classes(day, false))
                .count() as i32,
            next_holiday: self
                .holidays
                .iter()
                .find(|&&day| day >= today)
                .map(|&day| self.holiday_day(day)),
        }
    }

    fn day(&self, day: i32) -> CalendarDay {
        let entries = self.entries.get(&day);
        let top = self.entry_on(day);
        CalendarDay {
            day,
            date: dates::iso_date(i64::from(day)),
            kind: top.map(|entry| entry.kind.clone()),
            mark: top.map(|entry| entry.mark),
            title: top.map_or_default(|entry| entry.title.clone()),
            named: top.is_some_and(Entry::named),
            label: entries.map_or_else(String::new, |entries| {
                // A duplicated VTOP entry repeats its label verbatim;
                // say each distinct label once, in VTOP's order.
                let mut labels: Vec<&str> = Vec::new();
                for entry in entries {
                    if !labels.contains(&entry.label.as_str()) {
                        labels.push(&entry.label);
                    }
                }
                labels.join(" · ")
            }),
        }
    }

    /// `day` as the holiday it is listed as. A day also listed as an
    /// exam has the exam as its most notable entry (`day`), but the
    /// next-holiday row must name the holiday, not the exam.
    fn holiday_day(&self, day: i32) -> CalendarDay {
        let mut result = self.day(day);
        if let Some(entry) = self.entries.get(&day).and_then(|entries| {
            entries
                .iter()
                .enumerate()
                .filter(|(_, entry)| entry.kind == CalendarKind::Holiday)
                // Index tiebreak: `min_by_key` alone returns the last
                // minimum, so two named holidays swapped with order.
                .min_by_key(|(index, entry)| (entry.day_off_rank(), *index))
                .map(|(_, entry)| entry)
        }) {
            result.kind = Some(entry.kind.clone());
            result.mark = Some(entry.mark);
            result.title = entry.title.clone();
            result.named = entry.named();
        }
        result
    }

    /// Whether a class day lies strictly between `a` and `b`, so two exam
    /// blocks around a class week stay separate rows.
    fn class_day_between(&self, a: i32, b: i32) -> bool {
        // Walk the listed days in between, not every day number: a
        // corrupt calendar spanning millennia would otherwise make
        // `events` iterate hundreds of millions of empty days.
        let Some(next) = a.checked_add(1).filter(|&next| next < b) else {
            return false;
        };
        // A class-like entry on a day also listed as a holiday/exam
        // holds no classes (`blocked`), so it does not split the row:
        // LabFat outranks Holiday in mark order, and keying off the
        // most notable entry alone counted such a day as a class day.
        self.entries.range(next..b).any(|(&day, entries)| {
            !self.blocked(day)
                && entries.iter().any(|entry| {
                    matches!(
                        entry.mark,
                        CalendarMark::Classes | CalendarMark::Special | CalendarMark::LabFat
                    )
                })
        })
    }

    /// The semester's notable days as rows, in date order: holidays, exams,
    /// no-class days and named events. Plain class days are left out, and
    /// so are runs of plain days off (the weekly Sunday and Monday).
    pub fn events(&self) -> Vec<CalendarEvent> {
        struct Row {
            first: i32,
            last: i32,
            entry: Entry,
            parts: Vec<(i32, i32, Entry)>,
        }
        let mut rows: Vec<Row> = Vec::new();
        for (&day, entries) in &self.entries {
            for entry in entries {
                if entry.mark == CalendarMark::Classes {
                    continue;
                }
                // A Lab FAT / special class day also listed as a
                // holiday or exam holds nothing that day (`blocked`):
                // no row claiming the lab exam or event happens.
                if matches!(entry.mark, CalendarMark::Special | CalendarMark::LabFat)
                    && self.blocked(day)
                {
                    continue;
                }
                if entry.day_off() {
                    // Back-to-back days off are one row, named by its most
                    // telling day.
                    match rows.iter_mut().rev().find(|row| row.entry.day_off()) {
                        // i64: corrupt entries at both i32 extremes
                        // must not overflow (or wrap into adjacency).
                        Some(row) if i64::from(day) - i64::from(row.last) <= 1 => {
                            row.last = day;
                            match row.parts.last_mut() {
                                // Two entries for the same day (a holiday
                                // and a no-class note) are one day, not
                                // a "2 days off" run: keep the more
                                // telling reason for that day.
                                Some(part) if part.1 == day => {
                                    if entry.day_off_rank() < part.2.day_off_rank() {
                                        part.2 = entry.clone();
                                    }
                                }
                                Some(part)
                                    if part.2.title.eq_ignore_ascii_case(&entry.title)
                                        && part.2.mark == entry.mark =>
                                {
                                    part.1 = day;
                                }
                                _ => row.parts.push((day, day, entry.clone())),
                            }
                            if entry.day_off_rank() < row.entry.day_off_rank() {
                                row.entry = entry.clone();
                            }
                        }
                        _ => rows.push(Row {
                            first: day,
                            last: day,
                            entry: entry.clone(),
                            parts: vec![(day, day, entry.clone())],
                        }),
                    }
                    continue;
                }
                // The latest row of the same kind, even with a holiday row after it.
                let previous = rows.iter().rposition(|row| {
                    row.entry.mark == entry.mark
                        && row.entry.title.eq_ignore_ascii_case(&entry.title)
                });
                match previous.and_then(|index| rows.get_mut(index)) {
                    Some(row) if !self.class_day_between(row.last, day) => {
                        row.last = day;
                        if let Some(part) = row.parts.first_mut() {
                            part.1 = day;
                        }
                    }
                    _ => rows.push(Row {
                        first: day,
                        last: day,
                        entry: entry.clone(),
                        parts: vec![(day, day, entry.clone())],
                    }),
                }
            }
        }
        rows.into_iter()
            .filter(|row| !row.entry.day_off() || row.parts.iter().any(|part| part.2.named()))
            .map(|row| {
                let days = i64::from(row.last) - i64::from(row.first) + 1;
                // A run of days off with any holiday in it reads as a holiday.
                let holiday = row.entry.day_off()
                    && row
                        .parts
                        .iter()
                        .any(|part| part.2.mark == CalendarMark::Holiday);
                let (kind, mark) = if holiday {
                    (CalendarKind::Holiday, CalendarMark::Holiday)
                } else {
                    (row.entry.kind.clone(), row.entry.mark)
                };
                let title = if row.parts.len() > 1 && days > 1 {
                    format!("{days} days off")
                } else {
                    row.entry.title.clone()
                };
                CalendarEvent {
                    first: row.first,
                    last: row.last,
                    first_date: dates::iso_date(i64::from(row.first)),
                    last_date: dates::iso_date(i64::from(row.last)),
                    kind,
                    mark,
                    title,
                    parts: row
                        .parts
                        .into_iter()
                        .map(|(first, last, entry)| CalendarEventPart {
                            first,
                            last,
                            mark: entry.mark,
                            title: entry.title,
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

/// The 1st of `day`'s month, clamped to the representable range: the
/// 1st of `i32::MIN`'s month is before `i32::MIN`, and truncating it
/// wrapped to a day near `i32::MAX` (a month millennia away).
fn month_start(day: i32) -> i32 {
    let (year, month, _) = dates::civil_date(i64::from(day));
    i32::try_from(dates::day_number(1, month, year)).unwrap_or(if day < 0 {
        i32::MIN
    } else {
        i32::MAX
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn entry(date: &str, kind: &str, note: &str) -> CalendarEntry {
        CalendarEntry {
            date: date.into(),
            kind: kind.into(),
            group: "General (Semester)".into(),
            note: note.into(),
        }
    }

    fn day(date: &str) -> i32 {
        epoch_day(date).unwrap()
    }

    #[test]
    fn entries_classify_like_the_flutter_app() {
        let of = |date, kind, note| {
            let raw = entry(date, kind, note);
            let entry = Entry::of(&raw, day(date));
            (entry.kind, entry.mark, entry.title)
        };
        // 2026-11-05 is a Thursday.
        assert_eq!(
            of("2026-11-05", "Instructional Day", "WorkingDay"),
            (
                CalendarKind::Instructional,
                CalendarMark::Classes,
                "Instructional Day".into()
            )
        );
        assert_eq!(
            of("2026-11-05", "Instructional Day", "LAB FAT"),
            (CalendarKind::LabFat, CalendarMark::LabFat, "Lab FAT".into())
        );
        assert_eq!(
            of("2026-07-14", "Instructional Day", "First Instructional Day").1,
            CalendarMark::Special
        );
        assert_eq!(
            of("2026-11-07", "Holiday", "Deepavali"),
            (
                CalendarKind::Holiday,
                CalendarMark::Holiday,
                "Deepavali".into()
            )
        );
        assert_eq!(
            of("2026-11-02", "No Instructional Day", "No Instructional Day").2,
            "No instructional day"
        );
        assert_eq!(
            of("2026-09-26", "No Instructional Day", "Convocation Day").2,
            "Convocation Day"
        );
        assert_eq!(
            of("2026-09-28", "CAT - II", "Exam Days").0,
            CalendarKind::Exam {
                name: "CAT-II".into()
            }
        );
        assert_eq!(
            of("2026-11-16", "Final Assessment Test", "Exam Days").2,
            "FAT"
        );
        assert_eq!(of("2026-11-14", "Sports Meet", "").0, CalendarKind::Other);
        // A Saturday on Monday's timetable; a Sunday with classes.
        assert_eq!(
            of("2026-11-14", "Instructional Day", "Monday Day Order").0,
            CalendarKind::WorkingDay { follows: Some(0) }
        );
        assert_eq!(
            of("2026-11-15", "Instructional Day", "WorkingDay"),
            (
                CalendarKind::WorkingDay { follows: None },
                CalendarMark::Special,
                "Working day".into()
            )
        );
        // Naming the day's own weekday changes nothing.
        assert_eq!(
            of("2026-11-05", "Instructional Day", "Thursday"),
            (
                CalendarKind::Instructional,
                CalendarMark::Special,
                "Thursday".into()
            )
        );
    }

    #[test]
    fn exam_names() {
        assert_eq!(exam_name("CAT - I"), "CAT-I");
        assert_eq!(exam_name("CAT2"), "CAT-II");
        assert_eq!(exam_name("cat-iii"), "CAT-III");
        assert_eq!(exam_name("CAT5"), "CAT-V");
        assert_eq!(exam_name("Final Assessment Test"), "FAT");
        assert_eq!(exam_name("Final  Assessment\tTest"), "FAT");
        assert_eq!(exam_name("Mid - Term"), "Mid-Term");
        assert_eq!(day_order("working day - tue timetable"), Some(1));
        assert_eq!(day_order("saturday"), Some(5));
        assert_eq!(day_order("workingday"), None);
    }

    /// A week of the real Fall 2026-27 calendar around the Lab FAT and
    /// Deepavali, then the FAT.
    pub(crate) fn fall_2026() -> AcademicCalendarData {
        let entries = [
            ("2026-10-30", "Instructional Day", "WorkingDay"),
            ("2026-10-31", "Instructional Day", "LAB FAT"),
            ("2026-11-01", "Holiday", "Holiday"),
            ("2026-11-02", "No Instructional Day", "No Instructional Day"),
            ("2026-11-03", "Instructional Day", "LAB FAT"),
            ("2026-11-04", "Instructional Day", "LAB FAT"),
            ("2026-11-05", "Instructional Day", "LAB FAT"),
            ("2026-11-06", "Instructional Day", "LAB FAT"),
            ("2026-11-07", "Holiday", "Deepavali"),
            ("2026-11-08", "Holiday", "Deepavali"),
            ("2026-11-09", "Holiday", "Deepavali"),
            ("2026-11-10", "Holiday", "Deepavali"),
            ("2026-11-11", "Instructional Day", "WorkingDay"),
            ("2026-11-12", "Instructional Day", "WorkingDay"),
            ("2026-11-13", "Instructional Day", "WorkingDay"),
            (
                "2026-11-14",
                "Instructional Day",
                "Engineering Clinics Expo*",
            ),
            ("2026-11-15", "Holiday", "Holiday"),
            ("2026-11-16", "Final Assessment Test", "Exam Days"),
            ("2026-11-17", "Final Assessment Test", "Exam Days"),
            ("2026-11-21", "Final Assessment Test", "Exam Days"),
            ("2026-11-22", "Holiday", "Holiday"),
            ("2026-11-23", "Final Assessment Test", "Exam Days"),
            ("2026-12-01", "Final Assessment Test", "Exam Days"),
        ];
        let mut entries: Vec<CalendarEntry> = entries
            .iter()
            .map(|(date, kind, note)| entry(date, kind, note))
            .collect();
        // Another class group's day is ignored when General ones exist.
        entries.push(CalendarEntry {
            group: "Freshers".into(),
            ..entry("2026-11-12", "Holiday", "Freshers Day")
        });
        AcademicCalendarData {
            entries,
            semester_id: "AP2026272".into(),
            update_time: 9,
        }
    }

    #[test]
    fn no_classes_before_the_first_listed_day() {
        // Classes start Wednesday 2026-12-02; Tuesday 2026-12-01 is not listed.
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-12-02", "Instructional Day", "First Instructional Day"),
                entry("2026-12-03", "Instructional Day", "WorkingDay"),
            ],
            semester_id: "AP2026273".into(),
            update_time: 0,
        };
        let calendar = SemesterCalendar::of(&data);
        let state = |date| calendar.class_day(day(date), false, &[]);
        for (date, want) in [
            ("2026-11-30", ClassDay::Off),
            ("2026-12-01", ClassDay::Off),
            ("2026-12-02", ClassDay::Held),
            ("2026-12-03", ClassDay::Held),
            // After the last listed day, later months may not be listed yet.
            ("2026-12-04", ClassDay::Held),
        ] {
            assert_eq!(state(date), want, "{date}");
        }
        assert_eq!(calendar.first_class_day(), Some(day("2026-12-02")));
        // The agenda's header has room only for a short name.
        assert_eq!(
            calendar.mark_on(day("2026-12-02")),
            Some((CalendarMark::Special, "First day".into()))
        );
    }

    #[test]
    fn months_days_and_events() {
        let data = fall_2026();
        let calendar = SemesterCalendar::of(&data);
        let today = day("2026-11-05");
        let view = calendar.view(&data, today);
        assert_eq!(
            view.months
                .iter()
                .map(|m| m.month.as_str())
                .collect::<Vec<_>>(),
            ["2026-10", "2026-11", "2026-12"]
        );
        let november = &view.months[1];
        assert_eq!(november.days.len(), 30);
        assert_eq!(november.days[0].date, "2026-11-01");
        assert_eq!(november.days[17].day, day("2026-11-18"));
        assert_eq!(november.days[17].kind, None);
        assert_eq!(november.days[11].mark, Some(CalendarMark::Classes));
        assert_eq!(november.days[6].label, "Holiday (Deepavali)");
        // Fri 6 (Lab FAT), Wed 11, Thu 12, Fri 13 and Sat 14.
        assert_eq!(view.days_left, 5);
        assert_eq!(
            view.next_holiday.map(|day| day.title),
            Some("Deepavali".to_string())
        );
        let rows: Vec<(String, String, String)> = november
            .events
            .iter()
            .map(|e| (e.first_date.clone(), e.last_date.clone(), e.title.clone()))
            .collect();
        let row = |a: &str, b: &str, t: &str| (a.to_string(), b.to_string(), t.to_string());
        assert_eq!(
            rows,
            [
                // From October, whole; the weekly Sunday and Monday off are
                // not rows of their own.
                row("2026-10-31", "2026-11-06", "Lab FAT"),
                row("2026-11-07", "2026-11-10", "Deepavali"),
                row("2026-11-14", "2026-11-14", "Engineering Clinics Expo*"),
                // Holidays inside the exam weeks don't split it.
                row("2026-11-16", "2026-12-01", "FAT"),
            ]
        );
        assert_eq!(november.events[1].mark, CalendarMark::Holiday);
        assert_eq!(view.months[2].events.len(), 1);
    }

    #[test]
    fn mixed_days_off_are_one_row_with_parts() {
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-10-17", "Instructional Day", "WorkingDay"),
                entry("2026-10-18", "Holiday", "Holiday"),
                entry("2026-10-19", "No Instructional Day", "No Instructional Day"),
                entry("2026-10-20", "Holiday", "Vijaya Dashami / Dussehra"),
                entry("2026-10-21", "Instructional Day", "WorkingDay"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        let events = calendar.events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "3 days off");
        assert_eq!(events[0].mark, CalendarMark::Holiday);
        assert_eq!(
            events[0]
                .parts
                .iter()
                .map(|p| p.title.as_str())
                .collect::<Vec<_>>(),
            [
                "Holiday",
                "No instructional day",
                "Vijaya Dashami / Dussehra"
            ]
        );
    }

    #[test]
    fn lookalike_words_are_not_exams_or_lab_fats() {
        let of = |kind, note| {
            let raw = entry("2026-11-05", kind, note);
            Entry::of(&raw, day("2026-11-05")).kind
        };
        assert_eq!(of("Catalogue Day", "Example day"), CalendarKind::Other);
        assert_eq!(
            of("Instructional Day", "Lab safety talk"),
            CalendarKind::Instructional
        );
        assert!(matches!(of("CAT1", ""), CalendarKind::Exam { .. }));
        assert_eq!(exam_name("CAT-IIII"), "CAT-IIII");
    }

    #[test]
    fn lab_fat_day_can_follow_another_weekday_and_holiday_wins() {
        // 2026-11-14 is a Saturday following Monday, Lab FAT included;
        // 2026-11-16 is listed as both instructional and a holiday.
        let data = AcademicCalendarData {
            entries: vec![
                entry(
                    "2026-11-14",
                    "Instructional  Day",
                    "LAB FAT - Monday Day Order",
                ),
                entry("2026-11-16", "Instructional Day", "WorkingDay"),
                entry("2026-11-16", "Holiday", "holiday"),
                entry("2026-11-17", "Instructional Day", "WorkingDay"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        assert_eq!(calendar.weekday_of(day("2026-11-14")), 0);
        // The double-space kind still registers as a Lab FAT class day,
        // and the dual-listed holiday is not a class day.
        assert_eq!(
            calendar.class_day(day("2026-11-14"), true, &[0]),
            ClassDay::LabFat
        );
        assert_eq!(
            calendar.class_days(),
            [day("2026-11-14"), day("2026-11-17")]
        );
        assert!(!calendar.holds_classes(day("2026-11-16"), false));
        assert_eq!(calendar.last_class_day(), Some(day("2026-11-17")));
        let view = calendar.view(&data, day("2026-11-15"));
        assert_eq!(view.days_left, 1);
        // A Lab FAT day that is also a holiday holds no lab exam.
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-14", "Instructional Day", "LAB FAT"),
                entry("2026-11-14", "Holiday", "Deepavali"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        assert_eq!(
            calendar.class_day(day("2026-11-14"), true, &[5]),
            ClassDay::Off
        );
        assert!(calendar.class_days().is_empty());
        // The blocked Saturday cannot be a Saturday lab's Lab FAT:
        // its exam is the next Saturday in the run, not nothing.
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-14", "Instructional Day", "LAB FAT"),
                entry("2026-11-14", "Holiday", "Deepavali"),
                entry("2026-11-16", "Instructional Day", "WorkingDay"),
                entry("2026-11-21", "Instructional Day", "LAB FAT"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        assert_eq!(
            calendar.class_day(day("2026-11-21"), true, &[5]),
            ClassDay::LabFat
        );
        // Regular labs keep meeting between the blocked Lab FAT day
        // and the real one; the blocked day gets no Lab FAT row.
        assert!(calendar.holds_classes(day("2026-11-16"), true));
        assert_eq!(
            calendar.class_day(day("2026-11-16"), true, &[0]),
            ClassDay::Held
        );
        assert!(
            calendar
                .events()
                .iter()
                .all(|event| event.first != day("2026-11-14") || event.title != "Lab FAT")
        );
        // A blocked Lab FAT day between FAT days does not split the
        // exam row (no classes are held that day).
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-16", "Final Assessment Test", "Exam Days"),
                entry("2026-11-17", "Instructional Day", "LAB FAT"),
                entry("2026-11-17", "Holiday", "Deepavali"),
                entry("2026-11-18", "Final Assessment Test", "Exam Days"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let events = SemesterCalendar::of(&data).events();
        let fat = events.iter().find(|event| event.title == "FAT").unwrap();
        assert_eq!(
            (fat.first, fat.last),
            (day("2026-11-16"), day("2026-11-18"))
        );
        assert!(events.iter().all(|event| event.title != "Lab FAT"));
    }

    #[test]
    fn two_day_off_entries_on_one_day_are_one_day() {
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-10-20", "No Instructional Day", "No Instructional Day"),
                entry("2026-10-20", "Holiday", "Vijaya Dashami"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let events = SemesterCalendar::of(&data).events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Vijaya Dashami");
        assert_eq!(events[0].parts.len(), 1);
        // Letter-case jitter in a run's reason is one part, named by
        // the festival, not a "2 days off" run of two reasons.
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-10-20", "Holiday", "Deepavali"),
                entry("2026-10-21", "Holiday", "deepavali"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let events = SemesterCalendar::of(&data).events();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Deepavali");
        assert_eq!(events[0].parts.len(), 1);
    }

    #[test]
    fn whitespace_jitter_in_notes_and_groups_still_classifies() {
        // Double-space / tab jitter, as already tolerated in the kind:
        // a "LAB  FAT" note is the lab exam, a "Working  Day" note is
        // plain, and a tabbed general group is still general (so the
        // other group's holiday on the same day stays excluded).
        let of = |kind, note| {
            let raw = entry("2026-11-05", kind, note);
            Entry::of(&raw, day("2026-11-05")).kind
        };
        assert_eq!(of("Instructional Day", "LAB  FAT"), CalendarKind::LabFat);
        assert_eq!(
            of("Instructional Day", "Working\tDay"),
            CalendarKind::Instructional
        );
        let data = AcademicCalendarData {
            entries: vec![
                CalendarEntry {
                    group: "General\t(Semester)".into(),
                    ..entry("2026-11-05", "Instructional Day", "WorkingDay")
                },
                CalendarEntry {
                    group: "Freshers".into(),
                    ..entry("2026-11-05", "Holiday", "Freshers Day")
                },
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        assert_eq!(calendar.class_days(), [day("2026-11-05")]);
        assert!(calendar.events().is_empty());
    }

    #[test]
    fn next_holiday_names_the_holiday_not_a_same_day_exam() {
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-16", "Final Assessment Test", "Exam Days"),
                entry("2026-11-16", "Holiday", "Deepavali"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let view = SemesterCalendar::of(&data).view(&data, day("2026-11-15"));
        let holiday = view.next_holiday.unwrap();
        assert_eq!(holiday.kind, Some(CalendarKind::Holiday));
        assert_eq!(holiday.title, "Deepavali");
    }

    #[test]
    fn entries_at_the_i32_extremes_do_not_overflow_or_loop() {
        // The first and last representable days. Month building and
        // day-off merging must neither overflow nor spin, and the two
        // named holidays millennia apart are two rows, not one run.
        let data = AcademicCalendarData {
            entries: vec![
                entry("-5877641-06-23", "Holiday", "First"),
                entry("5881580-07-11", "Holiday", "Last"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        let events = calendar.events();
        assert_eq!(events.len(), 2);
        let view = calendar.view(&data, day("2026-11-05"));
        assert_eq!(view.months.len(), 2);
        assert_eq!(view.months[0].days.first().unwrap().day, i32::MIN);
        assert_eq!(view.months[1].days.last().unwrap().day, i32::MAX);
        // A lone last-day entry takes the contiguous-month path.
        let data = AcademicCalendarData {
            entries: vec![entry("5881580-07-11", "Holiday", "Last")],
            semester_id: "S".into(),
            update_time: 1,
        };
        let view = SemesterCalendar::of(&data).view(&data, day("2026-11-05"));
        assert_eq!(view.months.len(), 1);
        assert_eq!(view.months[0].days.last().unwrap().day, i32::MAX);
    }

    #[test]
    fn duplicate_entries_keep_the_named_first_title() {
        // A named holiday beside a duplicate plain one, in either
        // listing order, is the day's title and counts as named; the
        // duplicated label is said once. Two named holidays keep
        // VTOP's first, and whitespace jitter does not make a generic
        // title named or hide the first-day short name.
        for entries in [
            vec![
                entry("2026-11-07", "Holiday", "Deepavali"),
                entry("2026-11-07", "Holiday", "Holiday"),
                entry("2026-11-07", "Holiday", "Deepavali"),
            ],
            vec![
                entry("2026-11-07", "Holiday", "Holiday"),
                entry("2026-11-07", "Holiday", "Deepavali"),
            ],
        ] {
            let data = AcademicCalendarData {
                entries,
                semester_id: "S".into(),
                update_time: 1,
            };
            let calendar = SemesterCalendar::of(&data);
            let view = calendar.view(&data, day("2026-11-01"));
            let holiday = view.next_holiday.unwrap();
            assert_eq!(holiday.title, "Deepavali");
            assert!(holiday.named);
            assert_eq!(
                calendar.kind_on(day("2026-11-07")),
                Some((CalendarKind::Holiday, true))
            );
            let november = &view.months[0];
            // Each distinct label once, in VTOP's listing order.
            assert!(matches!(
                november.days[6].label.as_str(),
                "Holiday (Deepavali) · Holiday" | "Holiday · Holiday (Deepavali)"
            ));
        }
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-07", "Holiday", "Deepavali"),
                entry("2026-11-07", "Holiday", "Pongal"),
                entry(
                    "2026-12-02",
                    "Instructional Day",
                    "First  Instructional\tDay",
                ),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let calendar = SemesterCalendar::of(&data);
        assert_eq!(
            calendar
                .view(&data, day("2026-11-01"))
                .next_holiday
                .unwrap()
                .title,
            "Deepavali"
        );
        assert_eq!(
            calendar.mark_on(day("2026-12-02")),
            Some((CalendarMark::Special, "First day".into()))
        );
    }

    #[test]
    fn a_corrupt_far_entry_does_not_build_every_month_between() {
        let data = AcademicCalendarData {
            entries: vec![
                entry("2026-11-05", "Instructional Day", "WorkingDay"),
                entry("999999-01-01", "Holiday", "Far future"),
            ],
            semester_id: "S".into(),
            update_time: 1,
        };
        let view = SemesterCalendar::of(&data).view(&data, day("2026-11-05"));
        assert_eq!(view.months.len(), 2);
        // A corrupt stamp past i64::MAX reads as epoch, not far future.
        let data = AcademicCalendarData {
            update_time: u64::MAX,
            ..data
        };
        assert_eq!(
            SemesterCalendar::of(&data)
                .view(&data, day("2026-11-05"))
                .updated_at,
            0
        );
        assert_eq!(view.months[0].month, "2026-11");
    }
}
