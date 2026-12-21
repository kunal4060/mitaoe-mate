//! Academic calendar events (PLAN.md P4).
//!
//! The public academic calendar publishes events and **windows** — an
//! exam window on the calendar is provisional, not a timetable. The
//! verified conflict (calendar said MSE 21–28 Sep, the actual MSE
//! timetable ran 5–9 Oct) is why [`CalendarEvent::provisional`] exists
//! and why [`crate::exam_timetable::apply_supersession`] can mark a
//! window superseded by a published timetable. Calendar dates are
//! parsed from the source, never hard-coded here.
//!
//! Line format (see [`crate::common`]):
//! headers `Source:`, `Published:`, `Academic-Year:`, then rows
//! `title | kind | start | end | provisional | note`
//! (`end`, `provisional`, `note` optional; dates in any shape
//! [`crate::common::parse_flexible_date`] accepts).

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, bool_cell, opt_cell, parse_flexible_date, require_cell, source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "calendar";

/// What kind of calendar entry this is. Exam windows carry the exam name
/// as printed (`MSE`, `ESE`, …) so a timetable can supersede exactly the
/// window it replaces.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CalendarEventKind {
    SemesterStart,
    SemesterEnd,
    Holiday,
    ExamWindow { exam: String },
    Registration,
    Fest,
    Other(String),
}

impl CalendarEventKind {
    pub fn parse(raw: &str) -> Self {
        let text = raw.trim();
        let lower = text.to_ascii_lowercase();
        if let Some(exam) = lower.strip_prefix("exam-window:") {
            return CalendarEventKind::ExamWindow {
                exam: exam.trim().to_ascii_uppercase(),
            };
        }
        match lower.as_str() {
            "semester-start" | "semester start" => CalendarEventKind::SemesterStart,
            "semester-end" | "semester end" => CalendarEventKind::SemesterEnd,
            "holiday" => CalendarEventKind::Holiday,
            "registration" => CalendarEventKind::Registration,
            "fest" | "festival" => CalendarEventKind::Fest,
            "mse" | "ese" => CalendarEventKind::ExamWindow {
                exam: text.to_ascii_uppercase(),
            },
            _ => CalendarEventKind::Other(text.to_string()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            CalendarEventKind::SemesterStart => "Semester start".to_string(),
            CalendarEventKind::SemesterEnd => "Semester end".to_string(),
            CalendarEventKind::Holiday => "Holiday".to_string(),
            CalendarEventKind::ExamWindow { exam } => format!("{exam} window"),
            CalendarEventKind::Registration => "Registration".to_string(),
            CalendarEventKind::Fest => "Fest".to_string(),
            CalendarEventKind::Other(label) => label.clone(),
        }
    }
}

/// One calendar entry. `start`/`end` are ISO dates; a single-day event
/// has `end == None` (same day), never a guessed range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub title: String,
    pub kind: CalendarEventKind,
    pub start: String,
    pub end: Option<String>,
    /// True for windows the calendar itself may move (exam windows above
    /// all). Provisional events are labelled as such on screen and are
    /// superseded by a published timetable on conflict.
    pub provisional: bool,
    /// True once a published exam timetable has replaced this window
    /// (set by [`crate::exam_timetable::apply_supersession`], never by
    /// the calendar parser).
    pub superseded: bool,
    pub note: Option<String>,
}

impl CalendarEvent {
    /// Inclusive last day (the start day for single-day events).
    pub fn last_day(&self) -> &str {
        self.end.as_deref().unwrap_or(&self.start)
    }

    /// True when ISO `date` falls inside this event.
    pub fn covers(&self, date: &str) -> bool {
        self.start.as_str() <= date && date <= self.last_day()
    }
}

/// A parsed academic calendar feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcademicCalendar {
    pub academic_year: Option<String>,
    pub source: SourceStamp,
    pub events: Vec<CalendarEvent>,
    pub fetched_at_unix: u64,
}

impl AcademicCalendar {
    /// Events covering ISO `date`, superseded windows excluded.
    pub fn events_on(&self, date: &str) -> Vec<&CalendarEvent> {
        self.events
            .iter()
            .filter(|e| !e.superseded && e.covers(date))
            .collect()
    }

    /// Events starting on/after ISO `from`, soonest first,
    /// superseded windows excluded.
    pub fn upcoming(&self, from: &str) -> Vec<&CalendarEvent> {
        let mut events: Vec<&CalendarEvent> = self
            .events
            .iter()
            .filter(|e| !e.superseded && e.last_day() >= from)
            .collect();
        events.sort_by(|a, b| a.start.cmp(&b.start).then(a.title.cmp(&b.title)));
        events
    }

    /// Provisional exam windows still awaiting a published timetable.
    pub fn pending_exam_windows(&self) -> Vec<&CalendarEvent> {
        self.events
            .iter()
            .filter(|e| {
                !e.superseded
                    && e.provisional
                    && matches!(e.kind, CalendarEventKind::ExamWindow { .. })
            })
            .collect()
    }
}

/// Parses an academic calendar feed. Refuses a body with no source stamp
/// or no recognisable rows — an empty calendar is a layout failure, not
/// a quiet semester.
pub fn parse_calendar(text: &str, fetched_at_unix: u64) -> PublicResult<AcademicCalendar> {
    let (headers, rows) = split_feed(text);
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no event rows found"));
    }
    let mut events = Vec::new();
    for row in &rows {
        let title = require_cell(FEED, row, 0, "title")?.to_string();
        let kind = CalendarEventKind::parse(require_cell(FEED, row, 1, "kind")?);
        let start_raw = require_cell(FEED, row, 2, "start date")?;
        let start = parse_flexible_date(start_raw).ok_or_else(|| {
            PublicError::layout(FEED, format!("start is not a date: {start_raw:?}"))
        })?;
        let end =
            match opt_cell(row, 3) {
                Some(raw) => Some(parse_flexible_date(&raw).ok_or_else(|| {
                    PublicError::layout(FEED, format!("end is not a date: {raw:?}"))
                })?),
                None => None,
            };
        if let Some(end_date) = &end
            && end_date < &start
        {
            return Err(PublicError::validation(
                FEED,
                format!("event {title:?} ends ({end_date}) before it starts ({start})"),
            ));
        }
        // Exam windows are provisional by nature unless the calendar
        // explicitly says otherwise (PLAN.md §3b MSE conflict).
        let provisional = if opt_cell(row, 4).is_some() {
            bool_cell(FEED, row, 4, "provisional")?
        } else {
            matches!(kind, CalendarEventKind::ExamWindow { .. })
        };
        events.push(CalendarEvent {
            title,
            kind,
            start,
            end,
            provisional,
            superseded: false,
            note: opt_cell(row, 5),
        });
    }
    Ok(AcademicCalendar {
        academic_year: headers.get("academic-year").map(str::to_string),
        source,
        events,
        fetched_at_unix,
    })
}
