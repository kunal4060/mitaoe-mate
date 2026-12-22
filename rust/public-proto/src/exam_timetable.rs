//! MSE/ESE exam timetable PDF-text parser (PLAN.md P5).
//!
//! **Exam dates are never hard-coded** — not here, not anywhere. The
//! verified conflict behind the rule: the academic calendar said MSE
//! 21–28 Sep, the actual published MSE timetable ran 5–9 Oct. So this
//! parser only ever extracts dates printed in a published timetable,
//! stamps them with source + publication date, and
//! [`apply_supersession`] lets a newer timetable replace the calendar's
//! provisional window.
//!
//! Input is text already extracted from the published PDF/page by the
//! transport (this crate does no I/O and no PDF decoding), normalised to
//! the line format in [`crate::common`]:
//! headers `Source:`, `Published:` (mandatory), `Exam:` (`MSE`/`ESE`),
//! `Academic-Year:`, then rows
//! `date | time-range | course-code | course-name | semester | venue`
//! (`course-name`, `semester`, `venue` optional). Dates and times accept
//! every shape [`crate::common::parse_flexible_date`] /
//! [`crate::common::parse_time_range`] accept, because college PDFs
//! print all of them — plus the shared-meridiem range (`1:00-3:00 PM`,
//! `11:00 AM-1:00`) those PDFs print just as often.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::calendar::{AcademicCalendar, CalendarEventKind};
use crate::common::{
    SourceStamp, academic_year_start, bounded_name, check_row_width, duplicate_key, is_iso_date,
    opt_cell, parse_flexible_date, parse_time_of_day, require_cell, source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "exam-timetable";

/// Which exam a timetable is for, as printed. `Other` keeps an
/// unrecognised label verbatim (unit tests, re-exams, …).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ExamKind {
    Mse,
    Ese,
    Other(String),
}

impl ExamKind {
    pub fn parse(raw: &str) -> Self {
        // Recognised labels match through print-shape noise (case,
        // hyphen vs space, collapsed runs of whitespace from PDF text
        // extraction): `Mid  Semester Examination` is still the MSE.
        // An unrecognised label is kept verbatim.
        match normalised_exam_label(raw).as_str() {
            "MSE"
            | "MID SEMESTER EXAMINATION"
            | "MID SEMESTER EXAM"
            | "MID SEMESTER"
            | "MID SEM"
            | "MIDSEM" => ExamKind::Mse,
            "ESE"
            | "END SEMESTER EXAMINATION"
            | "END SEMESTER EXAM"
            | "END SEMESTER"
            | "END SEM"
            | "ENDSEM" => ExamKind::Ese,
            _ => ExamKind::Other(raw.trim().to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            ExamKind::Mse => "MSE",
            ExamKind::Ese => "ESE",
            ExamKind::Other(label) => label,
        }
    }

    /// True when a calendar exam-window label names this same exam.
    /// Both sides are canonicalised first: the calendar may print the
    /// long form (`exam-window:Mid Semester Examination`) for the
    /// timetable's `MSE` (or the reverse), and a verbatim compare
    /// left that provisional window standing next to its replacement.
    pub fn matches_calendar_exam(&self, calendar_exam: &str) -> bool {
        // An empty label names no exam: `Other("")` (a deserialised
        // or hand-built timetable) must not "match" an equally empty
        // calendar window and supersede it.
        let own = canonical_exam_label(self.label());
        !own.is_empty() && own == canonical_exam_label(calendar_exam)
    }
}

/// Upper-cased label with hyphens read as spaces and whitespace runs
/// collapsed, so print shapes of one label compare equal.
fn normalised_exam_label(raw: &str) -> String {
    raw.replace(['-', '\u{2013}', '\u{2014}'], " ")
        .split_whitespace()
        .map(str::to_ascii_uppercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// The label a supersession match compares: `MSE`/`ESE` for either
/// print shape of those exams, the normalised label otherwise. Going
/// through [`ExamKind::parse`] also canonicalises a manually built or
/// deserialised `Other("MSE")`.
fn canonical_exam_label(raw: &str) -> String {
    match ExamKind::parse(raw) {
        ExamKind::Mse => "MSE".to_string(),
        ExamKind::Ese => "ESE".to_string(),
        ExamKind::Other(label) => normalised_exam_label(&label),
    }
}

/// One paper in a published timetable. `date` is ISO; `time_label` is
/// verbatim as printed, with parsed minutes alongside when readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamSlot {
    pub date: String,
    pub time_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    pub course_name: Option<String>,
    pub semester: Option<String>,
    pub venue: Option<String>,
}

/// A parsed published exam timetable, source- and date-stamped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExamTimetable {
    pub exam: ExamKind,
    pub academic_year: Option<String>,
    pub source: SourceStamp,
    pub slots: Vec<ExamSlot>,
    pub fetched_at_unix: u64,
}

impl ExamTimetable {
    /// `(first, last)` ISO exam dates as printed, `None` when empty
    /// (the parser refuses empty timetables, so this is defensive) or
    /// when any slot date is not a real ISO date — a corrupt cached
    /// timetable must not print a garbage range in its stamp, the
    /// same rule `main_cluster_days` applies to supersession.
    pub fn date_range(&self) -> Option<(&str, &str)> {
        if self.slots.iter().any(|s| !is_iso_date(&s.date)) {
            return None;
        }
        // Trimmed, as the alumni sort already compares: a corrupt
        // padded date (` 2099-10-05`) sorted below every real date
        // and printed its padding into the stamp's range.
        let first = self.slots.iter().map(|s| s.date.trim()).min()?;
        let last = self.slots.iter().map(|s| s.date.trim()).max()?;
        Some((first, last))
    }

    /// Slots for one course code (case-insensitive), date order
    /// (start time breaks same-day ties, so a morning and an
    /// afternoon paper never swap between renders).
    pub fn slots_for_course(&self, course_code: &str) -> Vec<&ExamSlot> {
        let mut slots: Vec<&ExamSlot> = self
            .slots
            .iter()
            .filter(|s| s.course_code.eq_ignore_ascii_case(course_code.trim()))
            .collect();
        slots.sort_by(|a, b| {
            a.date
                .trim()
                .cmp(b.date.trim())
                .then(a.start_min.cmp(&b.start_min))
                .then(a.end_min.cmp(&b.end_min))
        });
        slots
    }

    /// On-screen stamp: exam, printed range, source + publication date.
    /// A timetable is never shown without all three (PLAN.md §3b).
    pub fn display_stamp(&self) -> String {
        let range = match self.date_range() {
            Some((first, last)) if first == last => first.to_string(),
            Some((first, last)) => format!("{first} to {last}"),
            None => "dates as printed".to_string(),
        };
        format!(
            "{} timetable · {range} · {}",
            // A corrupt exam label must not pour newlines/bidi
            // overrides into the on-screen stamp.
            bounded_name(self.exam.label()),
            self.source.display_line()
        )
    }
}

/// Parses published-timetable text. `Source:` and `Published:` headers
/// are mandatory — an undated exam timetable is exactly the stale-data
/// hazard PLAN.md §3b guards against, so it is refused.
pub fn parse_exam_timetable(text: &str, fetched_at_unix: u64) -> PublicResult<ExamTimetable> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, true)?;
    let exam_raw = headers.require(FEED, "exam")?;
    let exam = ExamKind::parse(exam_raw);
    // An academic-year label that carries no start year (`2099-99`,
    // `banana`) can never pass the supersession year guard honestly:
    // it would either never match its calendar or match another
    // feed's identical garbage by exact text. Refuse it here, as the
    // mess parser already does, instead of caching it.
    let academic_year = headers.get("academic-year").map(str::to_string);
    if let Some(year) = &academic_year
        && academic_year_start(year).is_none()
    {
        return Err(PublicError::layout(
            FEED,
            format!(
                "academic year {:?} carries no start year",
                bounded_name(year)
            ),
        ));
    }
    if rows.is_empty() {
        return Err(PublicError::layout(
            FEED,
            "no exam rows found (a timetable with no papers is a layout failure)",
        ));
    }
    let mut slots = Vec::new();
    for row in &rows {
        check_row_width(FEED, row, 6)?;
        let date_raw = require_cell(FEED, row, 0, "date")?;
        let date = parse_flexible_date(date_raw).ok_or_else(|| {
            PublicError::layout(
                FEED,
                format!("date is not a date: {:?}", bounded_name(date_raw)),
            )
        })?;
        let time_label = require_cell(FEED, row, 1, "time")?.to_string();
        let (start_min, end_min) = parse_exam_time_range(&time_label);
        if let (Some(start), Some(end)) = (start_min, end_min)
            && end <= start
        {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "exam on {date} ends at/before it starts ({:?})",
                    bounded_name(&time_label)
                ),
            ));
        }
        slots.push(ExamSlot {
            date,
            time_label,
            start_min,
            end_min,
            course_code: require_cell(FEED, row, 2, "course code")?.to_string(),
            course_name: opt_cell(row, 3),
            semester: opt_cell(row, 4),
            venue: opt_cell(row, 5),
        });
    }
    // Full deterministic order (case-insensitive text keys), so the
    // rendered timetable never depends on extraction order however
    // the PDF capitalised its rows. The verbatim time label is part
    // of the key so unparseable labels (`Slot 1`, `Slot 2`) also
    // order deterministically.
    slots.sort_by_cached_key(|slot| {
        (
            slot.date.clone(),
            slot.start_min,
            slot.end_min,
            slot.time_label.to_ascii_lowercase(),
            slot.course_code.to_ascii_lowercase(),
            slot.semester.as_deref().map(str::to_ascii_lowercase),
            slot.venue.as_deref().map(str::to_ascii_lowercase),
            slot.course_name.as_deref().map(str::to_ascii_lowercase),
        )
    });
    // An exact repeat is extraction drift (a page swept in twice),
    // never two papers: shown twice it double-counts the course,
    // and repeated often enough it would outweigh the real papers
    // in the supersession main cluster. The same course at the same
    // time in a *different* venue/semester is a split batch and
    // stays. A set of canonical slot keys, not an adjacent-pair
    // scan: the sort key carries the verbatim time label (for the
    // unparseable-label case), so a split-batch slot whose label
    // sorts between two print shapes of one paper (`10:00 AM -
    // 12:00 PM`, `10:00-12:00` in another venue, `10:00AM-12:00PM`)
    // kept the exact repeat from ever sitting next to its twin.
    // (date, start, end, verbatim label, course, name, semester, venue).
    type SlotKey = (
        String,
        Option<u16>,
        Option<u16>,
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let mut seen_slots: HashSet<SlotKey> = HashSet::new();
    for slot in &slots {
        // Same paper printed twice: same date, same parsed time
        // (same verbatim label when unparseable), and the same
        // course/semester/venue/name up to case.
        let key = (
            slot.date.clone(),
            slot.start_min,
            slot.end_min,
            // Whitespace-collapsed keys, as the other parsers'
            // duplicate guards use: extraction double-spacing in
            // the name/venue (or an unparseable time label) let the
            // same paper through twice.
            if slot.start_min.is_some() {
                String::new()
            } else {
                duplicate_key(&slot.time_label)
            },
            duplicate_key(&slot.course_code),
            slot.course_name.as_deref().map(duplicate_key),
            slot.semester.as_deref().map(duplicate_key),
            slot.venue.as_deref().map(duplicate_key),
        );
        if !seen_slots.insert(key) {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "duplicate exam slot: {} {} {:?}",
                    slot.date,
                    bounded_name(&slot.course_code),
                    bounded_name(&slot.time_label)
                ),
            ));
        }
    }
    Ok(ExamTimetable {
        exam,
        academic_year,
        source,
        slots,
        fetched_at_unix,
    })
}

/// `(start, end)` minutes for a printed exam time range. Like
/// [`crate::common::parse_time_range`], plus the shared-meridiem
/// shapes college PDFs print: in `1:00-3:00 PM` the unmarked start
/// inherits PM (13:00, not 01:00), and in `11:00 AM-1:00` the
/// unmarked end crosses noon (13:00 — inheriting AM would end the
/// paper before it starts and the parser refused a real timetable).
/// An unmarked end that would sit at/before the marked end flips
/// half a day, which is exactly the noon/midnight crossing those
/// print shapes mean. A 24-hour end (`13:00`) never inherits.
fn parse_exam_time_range(label: &str) -> (Option<u16>, Option<u16>) {
    if label.trim().len() > 64 {
        return (None, None);
    }
    // U+2212 minus and NBSP/tab are PDF-extraction shapes of the
    // hyphen/space separators, as in `parse_time_range`.
    let normalised = label
        .replace(['\u{2013}', '\u{2014}', '\u{2212}'], "-")
        .replace(['\u{a0}', '\t'], " ");
    // `to` separator, any case (`10:00 AM TO 12:00 PM`); the ASCII
    // lower-casing keeps byte offsets aligned with `normalised`.
    let parts: Vec<&str> = match normalised.to_ascii_lowercase().find(" to ") {
        Some(index) => match (
            normalised.get(..index),
            normalised.get(index + " to ".len()..),
        ) {
            (Some(start), Some(end)) => vec![start, end],
            _ => return (None, None),
        },
        None => normalised.splitn(2, '-').collect(),
    };
    let [start_raw, end_raw] = parts.as_slice() else {
        return (None, None);
    };
    let (start, end) = (parse_time_of_day(start_raw), parse_time_of_day(end_raw));
    // Both ends or neither, as `parse_time_range` already guarantees:
    // a half-parsed range (`10:00-banana` → `(Some(600), None)`)
    // reads as a real start time with a merely missing end, and
    // sorts/displays as one.
    let (Some(mut start), Some(mut end)) = (start, end) else {
        return (None, None);
    };
    match (meridiem(start_raw), meridiem(end_raw)) {
        (None, Some(is_pm)) if is_unmarked_12h(start_raw) => {
            start = with_meridiem(start, is_pm);
            if start >= end {
                start = flip_half_day(start);
            }
        }
        (Some(is_pm), None) if is_unmarked_12h(end_raw) => {
            end = with_meridiem(end, is_pm);
            if end <= start {
                end = flip_half_day(end);
            }
        }
        _ => {}
    }
    (Some(start), Some(end))
}

/// `Some(true)` for a PM suffix, `Some(false)` for AM, else `None`.
fn meridiem(raw: &str) -> Option<bool> {
    let text = raw.trim().to_ascii_uppercase();
    if text.ends_with("PM") {
        Some(true)
    } else if text.ends_with("AM") {
        Some(false)
    } else {
        None
    }
}

/// True when the printed hour is 1–12, so a meridiem could apply to
/// it (a `13:00` end is already 24-hour and inherits nothing).
fn is_unmarked_12h(raw: &str) -> bool {
    raw.trim()
        .split(':')
        .next()
        .and_then(|hour| hour.trim().parse::<u16>().ok())
        .is_some_and(|hour| (1..=12).contains(&hour))
}

/// Re-reads a 12-hour-clock minute count under `is_pm`:
/// `1:00` under PM is 780, `12:00` under AM is 0.
fn with_meridiem(minutes: u16, is_pm: bool) -> u16 {
    minutes % 720 + if is_pm { 720 } else { 0 }
}

fn flip_half_day(minutes: u16) -> u16 {
    if minutes >= 720 {
        minutes - 720
    } else {
        minutes + 720
    }
}

/// Marks the calendar exam window for this timetable's exam as
/// superseded and returns 1 if one was replaced, else 0. The
/// timetable's printed dates win over the calendar window on conflict
/// — even when they agree — because only the timetable is
/// authoritative. Non-exam events and other exams' windows are
/// untouched.
///
/// Year guard: a timetable must never supersede another academic year's
/// window that happens to share the `MSE`/`ESE` label. When both feeds
/// print an academic year they must match.
///
/// Semester guard: one academic year holds two semesters, each with its
/// own MSE/ESE window roughly five months apart, so a half-year reach
/// (±183 days) let one semester's timetable supersede the other
/// semester's window too. The timetable must instead sit within
/// [`MAX_SUPERSESSION_GAP_DAYS`] of the window it replaces — the
/// verified conflict moved MSE by two weeks, and a provisional window
/// that moved further than two months is left standing (shown as
/// provisional) rather than silently hidden by the wrong semester.
///
/// Long-span guard: that gap is measured from the timetable's main
/// cluster of slots (see `main_cluster_days`), never from its full
/// min–max [`ExamTimetable::date_range`]. One stray slot in the other
/// semester stretched the range across both windows, making the gap 0
/// to each and hiding both. And at most one window — the nearest to
/// the cluster — is replaced, so even a cluster within reach of both
/// semesters' windows cannot hide both.
pub fn apply_supersession(calendar: &mut AcademicCalendar, timetable: &ExamTimetable) -> usize {
    // A printed academic year with no start year (`banana`,
    // `2099-99`) is refused by both parsers; a corrupt cached copy
    // carrying one must not supersede either. The old exact-text
    // fallback let two copies of the same garbage label match each
    // other and hide a window neither feed could honestly claim.
    for year in [&calendar.academic_year, &timetable.academic_year]
        .into_iter()
        .flatten()
    {
        if academic_year_start(year).is_none() {
            return 0;
        }
    }
    if let (Some(calendar_year), Some(timetable_year)) =
        (&calendar.academic_year, &timetable.academic_year)
    {
        // Compare by start year: `2026-27` and `2026-2027` are the
        // same year in two print shapes, and a shape mismatch must
        // not leave a stale provisional window standing.
        let same_year = match (
            academic_year_start(calendar_year),
            academic_year_start(timetable_year),
        ) {
            (Some(a), Some(b)) => a == b,
            _ => false,
        };
        if !same_year {
            return 0;
        }
    }
    let Some((first_days, last_days)) = main_cluster_days(timetable) else {
        return 0;
    };
    // At most one window: the nearest matching one within reach of
    // the main cluster (earliest in the calendar on a tie).
    let mut nearest: Option<(i64, usize)> = None;
    for (index, event) in calendar.events.iter().enumerate() {
        if event.superseded {
            continue;
        }
        let CalendarEventKind::ExamWindow { exam } = &event.kind else {
            continue;
        };
        if !timetable.exam.matches_calendar_exam(exam) {
            continue;
        }
        let (Some(start), Some(end)) = (iso_days(&event.start), iso_days(event.last_day())) else {
            continue;
        };
        // A corrupt backwards window (`end` before `start`, refused
        // by the calendar parser but possible in a cached copy) has
        // no real range: the gap arithmetic below would still find
        // it "within reach" of a timetable and hide it. `covers` and
        // `upcoming` already exclude such events.
        if end < start {
            continue;
        }
        // Gap between the two ranges: 0 when they overlap.
        let gap = (start - last_days).max(first_days - end).max(0);
        if gap <= MAX_SUPERSESSION_GAP_DAYS && nearest.is_none_or(|(best, _)| gap < best) {
            nearest = Some((gap, index));
        }
    }
    match nearest.and_then(|(_, index)| calendar.events.get_mut(index)) {
        Some(event) => {
            event.superseded = true;
            1
        }
        None => 0,
    }
}

/// `(first, last)` epoch days of the timetable's main cluster: the
/// most slots that fit within [`MAX_CLUSTER_SPAN_DAYS`], earliest such
/// cluster on a tie. A real exam block runs days to weeks, so the bulk
/// of a timetable always clusters; a stray slot a semester away (a
/// misread row, another semester's page swept into the PDF text) falls
/// outside the densest window and cannot stretch the range the
/// supersession gap is measured from. `None` when there are no slots
/// or any slot date is not a real ISO date — a corrupt timetable
/// hides no window.
fn main_cluster_days(timetable: &ExamTimetable) -> Option<(i64, i64)> {
    let mut days: Vec<i64> = timetable
        .slots
        .iter()
        .map(|slot| iso_days(&slot.date))
        .collect::<Option<Vec<_>>>()?;
    days.sort_unstable();
    let mut best: Option<(usize, i64, i64)> = None;
    let mut end = 0;
    for (start_index, &first) in days.iter().enumerate() {
        if end < start_index {
            end = start_index;
        }
        while let Some(&day) = days.get(end + 1) {
            if day - first > MAX_CLUSTER_SPAN_DAYS {
                break;
            }
            end += 1;
        }
        let count = end - start_index + 1;
        let last = *days.get(end)?;
        if best.is_none_or(|(best_count, _, _)| count > best_count) {
            best = Some((count, first, last));
        }
    }
    best.map(|(_, first, last)| (first, last))
}

/// Furthest a published timetable may sit from the calendar window it
/// supersedes, in days. Two months covers a badly moved provisional
/// window; the other semester's same-named window (~150 days away)
/// stays out of reach.
pub const MAX_SUPERSESSION_GAP_DAYS: i64 = 62;

/// Widest span the main slot cluster may cover, in days. Two months is
/// far wider than any real MSE/ESE block, yet far narrower than the
/// ~150 days between semesters, so one semester's papers can never
/// cluster with the other's.
const MAX_CLUSTER_SPAN_DAYS: i64 = 62;

/// Days since the civil epoch for an ISO `YYYY-MM-DD` date (Howard
/// Hinnant's algorithm); `None` for anything else.
fn iso_days(text: &str) -> Option<i64> {
    // Real calendar dates only: `2026-02-31` must not roll into March
    // and supersede a window it does not belong to.
    if !is_iso_date(text) {
        return None;
    }
    // `is_iso_date` tolerates padding; the split must too, or a
    // padded corrupt date failed the year parse and the window it
    // belonged to was never superseded.
    let mut parts = text.trim().split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::parse_calendar;

    const NOW: u64 = 1_767_225_600;

    /// One academic year, both semesters' MSE windows: odd-semester
    /// 21–28 Sep 2099, even-semester 15–22 Feb 2100 (140 days after
    /// the odd window ends).
    fn two_semester_calendar() -> AcademicCalendar {
        parse_calendar(
            "Source: Mock [MOCK]\nPublished: 2099-07-01\nAcademic-Year: 2099-2100\n\
             Odd MSE Window | exam-window:MSE | 2099-09-21 | 2099-09-28\n\
             Even MSE Window | exam-window:MSE | 2100-02-15 | 2100-02-22\n",
            NOW,
        )
        .expect("mock calendar parses")
    }

    fn mse_timetable(date: &str) -> ExamTimetable {
        mse_timetable_dates(&[date])
    }

    fn mse_timetable_dates(dates: &[&str]) -> ExamTimetable {
        let rows: String = dates
            .iter()
            .enumerate()
            .map(|(index, date)| format!("{date} | 10:00-12:00 | MOCK30{index}\n"))
            .collect();
        parse_exam_timetable(
            &format!(
                "Source: Mock [MOCK]\nPublished: 2099-09-01\nExam: MSE\n\
                 Academic-Year: 2099-2100\n{rows}"
            ),
            NOW,
        )
        .expect("mock timetable parses")
    }

    #[test]
    fn supersession_stays_in_its_own_semester() {
        // Odd-semester timetable a week after its window (the verified
        // shape): replaces that window only. At ±183 days it also
        // replaced the even-semester window 133 days later.
        let mut calendar = two_semester_calendar();
        assert_eq!(
            apply_supersession(&mut calendar, &mse_timetable("2099-10-05")),
            1
        );
        assert!(calendar.events[0].superseded);
        assert!(!calendar.events[1].superseded, "even semester stands");

        // Even-semester timetable inside its window: the odd window,
        // already past, is not retro-superseded either.
        let mut calendar = two_semester_calendar();
        assert_eq!(
            apply_supersession(&mut calendar, &mse_timetable("2100-02-17")),
            1
        );
        assert!(!calendar.events[0].superseded, "odd semester stands");
        assert!(calendar.events[1].superseded);

        // A timetable midway between the windows (63+ days from each)
        // belongs to neither: nothing is hidden.
        let mut calendar = two_semester_calendar();
        assert_eq!(
            apply_supersession(&mut calendar, &mse_timetable("2099-12-10")),
            0
        );
        assert!(calendar.events.iter().all(|event| !event.superseded));
    }

    #[test]
    fn double_spaced_repeat_is_the_same_paper() {
        let duplicate = parse_exam_timetable(
            "Source: Mock [MOCK]\nPublished: 2099-09-01\nExam: MSE\n\
             2099-10-05 | Slot  1 | MOCK301 | Mock  Course | 5 | Hall  A\n\
             2099-10-05 | Slot 1 | mock301 | Mock Course | 5 | Hall A\n",
            NOW,
        );
        assert!(duplicate.is_err(), "double-spaced duplicate refused");
    }

    #[test]
    fn padded_corrupt_dates_still_range_and_supersede_by_their_date() {
        // `is_iso_date` tolerates padding, but the range compare
        // and the epoch-day split did not: a padded slot date
        // sorted first whatever its day and hid no window.
        let mut calendar = two_semester_calendar();
        calendar.events[0].start = " 2099-09-21 ".to_string();
        let mut timetable = mse_timetable_dates(&["2099-10-05", "2099-10-06"]);
        timetable.slots[1].date = " 2099-10-06 ".to_string();
        assert_eq!(timetable.date_range(), Some(("2099-10-05", "2099-10-06")));
        assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
        assert!(calendar.events[0].superseded);
        assert!(!calendar.events[1].superseded, "even semester stands");
    }

    #[test]
    fn corrupt_academic_year_garbage_supersedes_nothing() {
        // Both parsers refuse a year label with no start year, but
        // a corrupt cached pair carrying the *same* garbage used to
        // match by exact text and hide the window.
        let mut calendar = two_semester_calendar();
        calendar.academic_year = Some("banana".to_string());
        let mut timetable = mse_timetable("2099-10-05");
        timetable.academic_year = Some("banana".to_string());
        assert_eq!(apply_supersession(&mut calendar, &timetable), 0);
        assert!(!calendar.events[0].superseded);
        // One-sided garbage is refused too, even with no year on
        // the other side to compare against.
        let mut calendar = two_semester_calendar();
        calendar.academic_year = Some("2099-99".to_string());
        let mut timetable = mse_timetable("2099-10-05");
        timetable.academic_year = None;
        assert_eq!(apply_supersession(&mut calendar, &timetable), 0);
        assert!(!calendar.events[0].superseded);
    }

    #[test]
    fn long_span_timetable_supersedes_only_its_main_clusters_window() {
        // Odd-semester papers 5–8 Oct plus one stray slot inside the
        // even-semester window (17 Feb): the full min–max range spans
        // both windows, so a gap check against that range is 0 for
        // both and hid both. Only the main cluster's window may go.
        let mut calendar = two_semester_calendar();
        let timetable = mse_timetable_dates(&[
            "2099-10-05",
            "2099-10-06",
            "2099-10-07",
            "2099-10-08",
            "2100-02-17",
        ]);
        assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
        assert!(calendar.events[0].superseded, "odd semester replaced");
        assert!(!calendar.events[1].superseded, "even semester stands");

        // Mirror image: the denser cluster is the even semester's, so
        // an early stray slot must not claim the odd window instead.
        let mut calendar = two_semester_calendar();
        let timetable =
            mse_timetable_dates(&["2099-10-05", "2100-02-16", "2100-02-17", "2100-02-18"]);
        assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
        assert!(!calendar.events[0].superseded, "odd semester stands");
        assert!(calendar.events[1].superseded, "even semester replaced");

        // Even a compact cluster within reach of both windows (22 days
        // after the odd window, 58 before the even one) replaces at
        // most the nearest: one timetable, one window.
        let mut calendar = two_semester_calendar();
        let timetable = mse_timetable_dates(&["2099-10-20", "2099-11-19", "2099-12-19"]);
        assert_eq!(apply_supersession(&mut calendar, &timetable), 1);
        assert!(calendar.events[0].superseded, "nearest window replaced");
        assert!(!calendar.events[1].superseded, "even semester stands");
    }
}
