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
//! print all of them.

use serde::{Deserialize, Serialize};

use crate::calendar::{AcademicCalendar, CalendarEventKind};
use crate::common::{
    SourceStamp, opt_cell, parse_flexible_date, parse_time_range, require_cell, source_stamp,
    split_feed,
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
        match raw.trim().to_ascii_uppercase().as_str() {
            "MSE" | "MID SEMESTER EXAMINATION" | "MID-SEMESTER EXAMINATION" => ExamKind::Mse,
            "ESE" | "END SEMESTER EXAMINATION" | "END-SEMESTER EXAMINATION" => ExamKind::Ese,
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
    pub fn matches_calendar_exam(&self, calendar_exam: &str) -> bool {
        self.label().eq_ignore_ascii_case(calendar_exam.trim())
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
    /// (the parser refuses empty timetables, so this is defensive).
    pub fn date_range(&self) -> Option<(&str, &str)> {
        let first = self.slots.iter().map(|s| s.date.as_str()).min()?;
        let last = self.slots.iter().map(|s| s.date.as_str()).max()?;
        Some((first, last))
    }

    /// Slots for one course code (case-insensitive), date order.
    pub fn slots_for_course(&self, course_code: &str) -> Vec<&ExamSlot> {
        let mut slots: Vec<&ExamSlot> = self
            .slots
            .iter()
            .filter(|s| s.course_code.eq_ignore_ascii_case(course_code.trim()))
            .collect();
        slots.sort_by(|a, b| a.date.cmp(&b.date));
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
            self.exam.label(),
            self.source.display_line()
        )
    }
}

/// Parses published-timetable text. `Source:` and `Published:` headers
/// are mandatory — an undated exam timetable is exactly the stale-data
/// hazard PLAN.md §3b guards against, so it is refused.
pub fn parse_exam_timetable(text: &str, fetched_at_unix: u64) -> PublicResult<ExamTimetable> {
    let (headers, rows) = split_feed(text);
    let source = source_stamp(FEED, &headers, fetched_at_unix, true)?;
    let exam_raw = headers.require(FEED, "exam")?;
    let exam = ExamKind::parse(exam_raw);
    if rows.is_empty() {
        return Err(PublicError::layout(
            FEED,
            "no exam rows found (a timetable with no papers is a layout failure)",
        ));
    }
    let mut slots = Vec::new();
    for row in &rows {
        let date_raw = require_cell(FEED, row, 0, "date")?;
        let date = parse_flexible_date(date_raw).ok_or_else(|| {
            PublicError::layout(FEED, format!("date is not a date: {date_raw:?}"))
        })?;
        let time_label = require_cell(FEED, row, 1, "time")?.to_string();
        let (start_min, end_min) = parse_time_range(&time_label);
        if let (Some(start), Some(end)) = (start_min, end_min)
            && end <= start
        {
            return Err(PublicError::validation(
                FEED,
                format!("exam on {date} ends at/before it starts ({time_label:?})"),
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
    slots.sort_by(|a, b| {
        a.date
            .cmp(&b.date)
            .then(a.start_min.cmp(&b.start_min))
            .then(a.course_code.cmp(&b.course_code))
    });
    Ok(ExamTimetable {
        exam,
        academic_year: headers.get("academic-year").map(str::to_string),
        source,
        slots,
        fetched_at_unix,
    })
}

/// Marks calendar exam windows for this timetable's exam as superseded
/// and returns how many were replaced. The timetable's printed dates win
/// over the calendar window on conflict — even when they agree — because
/// only the timetable is authoritative. Non-exam events and other exams'
/// windows are untouched.
///
/// Year guard: a timetable must never supersede another academic year's
/// window that happens to share the `MSE`/`ESE` label. When both feeds
/// print an academic year they must match; and the timetable's dates must
/// fall within half a year of the window (the verified conflict moved
/// MSE by two weeks, not by a year).
pub fn apply_supersession(calendar: &mut AcademicCalendar, timetable: &ExamTimetable) -> usize {
    if let (Some(calendar_year), Some(timetable_year)) =
        (&calendar.academic_year, &timetable.academic_year)
        && !calendar_year
            .trim()
            .eq_ignore_ascii_case(timetable_year.trim())
    {
        return 0;
    }
    let Some((first, last)) = timetable.date_range() else {
        return 0;
    };
    let (Some(first_days), Some(last_days)) = (iso_days(first), iso_days(last)) else {
        return 0;
    };
    let mut replaced = 0;
    for event in &mut calendar.events {
        if event.superseded {
            continue;
        }
        if let CalendarEventKind::ExamWindow { exam } = &event.kind
            && timetable.exam.matches_calendar_exam(exam)
            && let (Some(start), Some(end)) = (iso_days(&event.start), iso_days(event.last_day()))
            && first_days <= end + 183
            && last_days >= start - 183
        {
            event.superseded = true;
            replaced += 1;
        }
    }
    replaced
}

/// Days since the civil epoch for an ISO `YYYY-MM-DD` date (Howard
/// Hinnant's algorithm); `None` for anything else.
fn iso_days(text: &str) -> Option<i64> {
    let mut parts = text.split('-');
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
