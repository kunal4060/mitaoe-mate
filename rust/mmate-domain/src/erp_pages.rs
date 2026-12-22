//! Screen-ready MITAOE ERP page records handed to Kotlin over BoltFFI
//! (docs/DATA-LAYER-BRIDGE.md, FFI increment). These live in
//! `mmate-domain` — below `mmate-core`, like the legacy `erp-analytics`
//! records — because [`crate::policy::page_state::PageContent`] holds
//! them and the dependency runs core → domain, never back. The
//! conversion from parsed `erp-proto` payloads stays in
//! `mmate_core::erp_bridge` (which re-exports these types, so bridge
//! callers keep one path); derived display values are resolved there at
//! read time, never cached, and an absent optional stays `None`.
//!
//! Fees are read-only display, permanently: no pay action, gateway or
//! hand-off field exists in these records, and the ERP payment pages are
//! never navigated. A notice's `attachment_url` is always `None` —
//! attachment URLs are never stored; only the label survives and the
//! host re-discovers the target through the live session.

use std::fmt;

use serde::{Deserialize, Serialize};

/// One course's attendance line, ready to render.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpAttendanceCourse {
    pub course_code: String,
    pub course_name: String,
    /// `Theory` / `Lab` / the ERP's verbatim label.
    pub course_type: String,
    /// Shape A's `Component` column verbatim; `None` in Shape B.
    #[serde(default)]
    pub component: Option<String>,
    /// Shape A's `Faculty Name` column verbatim; `None` in Shape B.
    #[serde(default)]
    pub faculty_name: Option<String>,
    pub classes_total: u32,
    pub classes_present: u32,
    pub classes_absent: u32,
    /// Shape B's per-subject `Total OD`; `None` in Shape A, whose
    /// table prints no per-subject OD (never distributed from the
    /// summary, never 0-invented).
    #[serde(default)]
    pub classes_od: Option<u32>,
    /// The percent exactly as the ERP printed it (Kunal, 22 Dec 2026:
    /// the ERP's numbers are the truth) — the primary figure a screen
    /// shows, at the ERP's own precision. `None` when the ERP printed
    /// none (or a corrupt cache value outside 0..=100): the screen
    /// shows no figure there, never a recomputed one in its place.
    pub erp_percent: Option<f32>,
    /// App-derived present-only percent, for clearly-labelled extras
    /// only. It can disagree with [`Self::erp_percent`] (rounding,
    /// the unmeasured OD rule), so it must never occupy the ERP
    /// figure's place.
    pub computed_percent: Option<f32>,
    /// Present + absent (+ OD where printed) equals total; `false`
    /// is a consistency warning for the screen, never a reason to
    /// blank it.
    pub counts_add_up: bool,
    /// Planner verdicts, withheld (`None`) while MITAOE's threshold
    /// and OD-counting rule are unmeasured
    /// ([`crate::attendance_planner::AttendanceRule::UNKNOWN`]): an
    /// unknown rule means no verdict, and no threshold is hard-coded
    /// anywhere on this path.
    pub skippable: Option<u32>,
    pub classes_needed: Option<u32>,
}

/// The attendance page, ready to render. The `summary_*` fields are
/// the ERP's own summary boxes verbatim — never the sum of the
/// course rows, which can legitimately differ (partial table,
/// double-counted OD); `summary_matches_courses` only flags that
/// difference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpAttendance {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub summary_total: u32,
    pub summary_present: u32,
    pub summary_absent: u32,
    pub summary_od: u32,
    /// Overall percent exactly as the ERP's summary box printed it;
    /// `None` when unprinted or corrupt, with no computed fallback.
    pub summary_percent: Option<f32>,
    /// Summary boxes equal the sum of the course rows (warning if not).
    pub summary_matches_courses: bool,
    pub courses: Vec<ErpAttendanceCourse>,
    pub fetched_at_unix: u64,
}

/// One Fees Details row, amounts integer paise, read-only display.
/// Amount columns as the real ERP prints them (22 Dec 2026): Applied,
/// Paid, Excess, Outstanding Amount — no Total/Balance summary. The
/// receipt columns ride along verbatim (shape A only; `None` on
/// shape B / blank): receipt number is link *text*, its session href
/// is never stored, and a cancelled row is void — totals exclude it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFeeRow {
    pub year: String,
    pub semester: Option<String>,
    pub category: String,
    pub applied_paise: i64,
    pub paid_paise: i64,
    pub excess_paise: i64,
    pub outstanding_paise: i64,
    /// Receipt Date as printed, ISO `YYYY-MM-DD` when parseable.
    #[serde(default)]
    pub receipt_date: Option<String>,
    /// Receipt No link text as printed; never the href.
    #[serde(default)]
    pub receipt_no: Option<String>,
    /// Cancelled flag verbatim as printed (e.g. `NO`).
    #[serde(default)]
    pub cancelled: Option<String>,
}

impl ErpFeeRow {
    /// True only for an exact `YES` Cancelled flag (case-insensitive),
    /// mirroring `erp-proto`'s `FeeRow::is_cancelled`: a cancelled
    /// receipt is void and must not count in any total.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled
            .as_deref()
            .is_some_and(|flag| flag.trim().eq_ignore_ascii_case("yes"))
    }
}

/// One instalment's read-only schedule info. There is deliberately no
/// pay action, gateway or hand-off anywhere in these records: payment
/// is permanently out of the app (Kunal's decision); the ERP payment
/// pages are never navigated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFeeInstallment {
    pub label: Option<String>,
    pub due_date: Option<String>,
    pub fine_paise: Option<i64>,
    pub payable_paise: Option<i64>,
}

/// A fee ledger (academic or hostel), ready to render, read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpFees {
    /// `Academic` or `Hostel`.
    pub kind: String,
    pub rows: Vec<ErpFeeRow>,
    pub installments: Vec<ErpFeeInstallment>,
    /// Derived sum of the ERP-printed Outstanding Amount column
    /// (paise); the ERP itself prints no summary total.
    pub outstanding_paise: i64,
    /// Every row and instalment settled (per-row, never netted).
    pub is_cleared: bool,
    /// Earliest due date with an amount still due, when one is printed.
    pub next_due_date: Option<String>,
    pub fetched_at_unix: u64,
}

/// One notice, ready to render. `attachment_url` is always `None`:
/// attachment URLs are never stored (session hrefs are re-discovered
/// live), only the label survives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpNotice {
    pub id: Option<String>,
    pub title: String,
    pub date: Option<String>,
    pub category: Option<String>,
    pub body: Option<String>,
    pub source: Option<String>,
    pub expires_on: Option<String>,
    pub has_attachment: bool,
    pub attachment_label: Option<String>,
    /// Always `None`, enforced on write and read alike: serialising
    /// never stores one (even if a caller built the record with `Some`),
    /// and a stored/tampered cache carrying a (session or payment)
    /// attachment URL must not revive it through deserialisation.
    #[serde(default, skip_serializing, skip_deserializing)]
    pub attachment_url: Option<String>,
}

/// The notices page, ready to render, ERP order kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpNotices {
    pub notices: Vec<ErpNotice>,
    pub fetched_at_unix: u64,
}

/// One exam sitting, ready to render. No venue/seat fields exist here:
/// seat numbers live on the Admit Card page, never invented.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpExam {
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    pub slot_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    pub course_name: Option<String>,
    pub semester: Option<String>,
    /// `Regular` / `Backlog` / the ERP's verbatim label.
    pub registration_kind: String,
    /// Derived at read from the registration kind.
    pub is_backlog: bool,
}

/// The Exam Time Table, sittings ordered by date then start time
/// (stable: equal keys keep ERP order; unparseable slot labels last
/// within their day).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpExamSchedule {
    pub semester: Option<String>,
    pub exams: Vec<ErpExam>,
    /// Derived at read.
    pub regular_count: u32,
    pub backlog_count: u32,
    pub fetched_at_unix: u64,
}

/// One holiday, ready to render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpHoliday {
    pub title: String,
    /// ISO date `YYYY-MM-DD` when parseable, else raw ERP text.
    pub date: String,
    /// Weekday label as printed, when present — never recomputed from
    /// the date, so a raw-text date cannot gain an invented weekday.
    pub day: Option<String>,
}

/// The Holiday List, ordered by date (stable for equal dates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpHolidays {
    pub holidays: Vec<ErpHoliday>,
    pub fetched_at_unix: u64,
}

/// What one academic-calendar event is. Only the two kinds a clean
/// source actually prints exist: a holiday from the Holiday List, a
/// sitting from the Exam Time Table. There is deliberately no
/// instructional-day / no-classes / semester-start-or-end kind —
/// MITAOE's ERP prints no academic-calendar page to take them from,
/// and deriving them would invent semester dates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ErpCalendarEventKind {
    Holiday,
    Exam,
}

/// One dated calendar event, ready to render: a holiday or an exam
/// sitting, nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpCalendarEvent {
    /// ISO date `YYYY-MM-DD` when the source printed a parseable
    /// one, else the source's raw text (kept verbatim, sorted after
    /// every real date — it has no honest place among them).
    pub date: String,
    pub kind: ErpCalendarEventKind,
    /// Holiday title, or the exam's course name (its code when the
    /// ERP printed no name).
    pub title: String,
    /// Display line under the title, resolved at read: a holiday's
    /// printed weekday label; an exam's course code, printed slot
    /// label and non-regular registration kind, joined. `None` when
    /// the source printed nothing to put there.
    pub subtitle: Option<String>,
    /// Exam sitting minutes from midnight; always `None` for a
    /// holiday (a holiday has no sitting to time).
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
}

/// The academic calendar, light: the Holiday List and the Exam Time
/// Table merged into one date-ordered event list. No months grid,
/// no working-day count, no days-left, no semester start/end — the
/// clean sources print none of those, so this record carries none
/// of them rather than inventing a semester around the events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpAcademicCalendar {
    /// Holidays and exam sittings together, real ISO dates first in
    /// date order (a holiday before a sitting on the same day, then
    /// sittings by start; equal keys keep source order), raw-text
    /// dates last in source order.
    pub events: Vec<ErpCalendarEvent>,
    pub holiday_count: u32,
    pub exam_count: u32,
    /// The newer of the two sources' fetch stamps.
    pub fetched_at_unix: u64,
}

impl ErpAcademicCalendar {
    /// The calendar from whichever clean sources are saved. `None`
    /// only when neither is: one saved source alone is a real (if
    /// partial) calendar, and an empty saved list is a published
    /// empty calendar, not absence.
    pub fn from_sources(
        holidays: Option<&ErpHolidays>,
        exams: Option<&ErpExamSchedule>,
    ) -> Option<Self> {
        if holidays.is_none() && exams.is_none() {
            return None;
        }
        let mut events: Vec<ErpCalendarEvent> = Vec::new();
        if let Some(holidays) = holidays {
            events.extend(holidays.holidays.iter().map(|holiday| {
                ErpCalendarEvent {
                    date: holiday.date.clone(),
                    kind: ErpCalendarEventKind::Holiday,
                    title: holiday.title.clone(),
                    subtitle: holiday
                        .day
                        .as_deref()
                        .map(str::trim)
                        .filter(|day| !day.is_empty())
                        .map(str::to_string),
                    start_min: None,
                    end_min: None,
                }
            }));
        }
        if let Some(exams) = exams {
            events.extend(exams.exams.iter().map(|exam| {
                let mut parts: Vec<&str> = Vec::new();
                if exam.course_name.is_some() && !exam.course_code.trim().is_empty() {
                    parts.push(exam.course_code.trim());
                }
                if !exam.slot_label.trim().is_empty() {
                    parts.push(exam.slot_label.trim());
                }
                // Regular is the unmarked case; anything else the ERP
                // printed (Backlog, Improvement, …) stays visible.
                if !exam.registration_kind.trim().is_empty()
                    && !exam
                        .registration_kind
                        .trim()
                        .eq_ignore_ascii_case("regular")
                {
                    parts.push(exam.registration_kind.trim());
                }
                ErpCalendarEvent {
                    date: exam.date.clone(),
                    kind: ErpCalendarEventKind::Exam,
                    title: exam
                        .course_name
                        .clone()
                        .unwrap_or_else(|| exam.course_code.clone()),
                    subtitle: (!parts.is_empty()).then(|| parts.join(" · ")),
                    start_min: exam.start_min,
                    end_min: exam.end_min,
                }
            }));
        }
        // Stable: equal keys keep source order (holidays were pushed
        // first, so a same-day holiday precedes its sittings).
        events.sort_by(|a, b| {
            let key = |event: &ErpCalendarEvent| {
                (
                    crate::foundations::dates::iso_day_number(&event.date)
                        .map_or((1, 0), |day| (0, day)),
                    // A holiday heads its day; sittings follow by start.
                    match event.kind {
                        ErpCalendarEventKind::Holiday => 0,
                        ErpCalendarEventKind::Exam => 1,
                    },
                    event.start_min.unwrap_or(u16::MAX),
                )
            };
            key(a).cmp(&key(b))
        });
        let count = |kind: ErpCalendarEventKind| {
            u32::try_from(events.iter().filter(|event| event.kind == kind).count())
                .unwrap_or(u32::MAX)
        };
        Some(Self {
            holiday_count: count(ErpCalendarEventKind::Holiday),
            exam_count: count(ErpCalendarEventKind::Exam),
            events,
            fetched_at_unix: holidays
                .map_or(0, |holidays| holidays.fetched_at_unix)
                .max(exams.map_or(0, |exams| exams.fetched_at_unix)),
        })
    }
}

/// One weekly timetable slot, ready to render. The ERP supplies slot +
/// course code only: no faculty/room fields exist here to invent, and
/// `course_name` stays `None` until a Course Registered join fills it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpTimetableSlot {
    /// `Mon` … `Sun`.
    pub weekday: String,
    pub slot_label: String,
    pub start_min: Option<u16>,
    pub end_min: Option<u16>,
    pub course_code: String,
    pub course_name: Option<String>,
}

/// The timetable page, slots ordered Mon→Sun then by start time
/// (unparseable slot labels last within their day, label order kept).
/// Empty `slots` is legitimate (real check 22 Dec 2026: dashboard
/// widgets showed headers only; no separate Time Table menu exists).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpTimetable {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub slots: Vec<ErpTimetableSlot>,
    pub fetched_at_unix: u64,
}

/// One Internal Marks component, ready to render. `obtained: None`
/// is "not yet declared", never 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpInternalMarkComponent {
    /// Assessment Type verbatim as the ERP labels it.
    pub assessment_type: String,
    pub obtained: Option<f32>,
    /// Max as printed in the popup; `None` only if the ERP omits it.
    pub max: Option<f32>,
    /// Derived: the ERP has posted a mark for this component.
    pub is_declared: bool,
}

/// One course line of Internal Marks, ready to render. `obtained`
/// is the tab's own printed figure (real check 22 Dec 2026:
/// obtained only, no maximum printed — `percent_of_declared_max`
/// therefore stays `None` until a popup prints maxima). Components
/// are present only once the detail popup has been fetched and
/// joined.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpInternalMarksCourse {
    /// Full code incl. `T`/`L` type suffix; joins key on this verbatim.
    pub course_code: String,
    pub course_name: Option<String>,
    /// Obtained as printed on the tab; `None` = not posted, never 0.
    pub obtained: Option<f32>,
    pub components: Vec<ErpInternalMarkComponent>,
    /// Derived at read: sum of declared components, or the tab's own
    /// printed figure when no component is declared (the two are the
    /// same marks, never added); `None` when neither is posted.
    pub obtained_total: Option<f32>,
    pub declared_count: u32,
    pub component_count: u32,
    /// Derived at read: obtained over the declared components'
    /// printed maxima; `None` while any declared maximum is
    /// unprinted.
    pub percent_of_declared_max: Option<f32>,
}

/// The Internal Marks page, ERP course order kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpInternalMarks {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<ErpInternalMarksCourse>,
    pub fetched_at_unix: u64,
}

/// One course line on a semester result (legacy/mock shape: the real
/// Result Details tab prints per-semester summaries, no per-course
/// rows). Every figure is `Option`: an absent grade/credit/point
/// stays absent, never 0.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpResultCourse {
    pub course_code: String,
    pub course_name: Option<String>,
    pub credits: Option<f32>,
    pub grade: Option<String>,
    pub grade_points: Option<f32>,
    pub total_marks: Option<f32>,
}

/// One semester summary row from Result Details, exactly as printed
/// (real shape verified 22 Dec 2026). SGPA/CGPA are the ERP's printed
/// figures, never recomputed; registered and earned credits stay
/// separate. `Option` is "not printed", never zero. No GPA planner
/// derives from these rows: MITAOE's grade-point scale and CGPA
/// rules are unverified, so results are display-only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpResultSummary {
    pub session: Option<String>,
    pub section: Option<String>,
    pub registered_courses: Option<u32>,
    pub failed_courses: Option<u32>,
    pub registered_credits: Option<f32>,
    pub earned_credits: Option<f32>,
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    pub result_date: Option<String>,
}

/// The Result Details page, ready to render. Empty (nothing published)
/// is a legitimate state: `is_published` false, totals `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpResults {
    pub semester: Option<String>,
    pub session: Option<String>,
    pub courses: Vec<ErpResultCourse>,
    /// Real Result Details rows, one per semester, in printed order.
    #[serde(default)]
    pub summaries: Vec<ErpResultSummary>,
    /// Printed SGPA/CGPA of the (last) summary row, mirrored from the
    /// payload; per-semester figures live in `summaries`.
    pub sgpa: Option<f32>,
    pub cgpa: Option<f32>,
    /// Derived at read: any summary row (the real shape), legacy
    /// course row, or printed SGPA/CGPA exists.
    pub is_published: bool,
    /// Derived at read: sum of the summaries' earned credits when
    /// every summary printed one; with no summaries (legacy/mock
    /// shape) the sum of course credits when every course printed
    /// one. A partial sum is never presented as a total.
    pub total_credits: Option<f32>,
    /// The Result Details schema is verified against the real tab
    /// (22 Dec 2026): summary rows under the exact printed headers.
    pub schema_verified: bool,
    pub fetched_at_unix: u64,
}

/// Shape class of a profile-photo `<img src>`, never the src itself
/// (mirrors `erp_proto::types::PhotoSrcShape`; the conversion lives
/// in `mmate_core::erp_bridge`). A src may be session-shaped, so the
/// raw value is never cached, logged or handed to a screen, and no
/// URL is ever constructed from a guessed pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ErpPhotoSrcShape {
    /// No `src` attribute, or a blank one.
    Missing,
    /// `data:` URI (bytes inline in the page; handling unconfirmed).
    DataUri,
    /// Relative or root-relative path: resolvable against the page
    /// URL under the origin pin.
    SameOriginPath,
    /// Absolute `http(s)://…` URL (host may or may not be the ERP's;
    /// the origin pin decides at fetch time, never here).
    AbsoluteUrl,
    /// `//host/…` protocol-relative URL.
    ProtocolRelative,
    /// Anything else (`javascript:`, `blob:`, …): never fetched.
    Other,
}

/// Pattern metadata for the one unambiguous profile-photo candidate
/// on a recognised profile page. Metadata only — no src, no
/// alt/title text (either could carry the student's name), no
/// id/class values.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpPhotoPattern {
    pub src_shape: ErpPhotoSrcShape,
    /// The src carries a `?…` query (a session-token signal). The
    /// query itself is never stored.
    pub src_has_query: bool,
    pub alt_present: bool,
    pub title_present: bool,
    /// Printed `width`/`height` attributes when they parse as plain
    /// pixel counts; `None` when absent or CSS-shaped.
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// The student's profile, redacted subset ready to render: identity
/// and enrolment fields only. Email, phone and the payload's
/// generic `extra` fields are dropped in the bridge conversion, and
/// no credential, password or session field exists in this record.
/// Manual `Debug` (presence only), mirroring `erp-proto`'s
/// `StudentProfile`, so formatting one can never leak name/PRN into
/// a log.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpProfile {
    pub name: String,
    /// PRN / enrolment number as printed.
    pub prn: Option<String>,
    pub programme: Option<String>,
    pub branch: Option<String>,
    pub semester: Option<String>,
    pub division: Option<String>,
    pub batch: Option<String>,
    /// Derived at read: `programme · branch` with whichever parts
    /// the ERP printed; `None` when it printed neither.
    pub display_subtitle: Option<String>,
    /// Photo pattern metadata (never a URL): `Some` only when the
    /// profile page carried one unambiguous photo candidate. The
    /// bytes are fetched live through the origin-pinned session and
    /// cached app-private as the avatar file; absent/ambiguous
    /// means the initials placeholder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_pattern: Option<ErpPhotoPattern>,
    pub fetched_at_unix: u64,
}

impl fmt::Debug for ErpProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErpProfile")
            .field("name", &"<redacted>")
            .field("prn", &self.prn.is_some())
            .field("programme", &self.programme.is_some())
            .field("branch", &self.branch.is_some())
            .field("semester", &self.semester.is_some())
            .field("fetched_at_unix", &self.fetched_at_unix)
            .finish()
    }
}

/// Which clean page a change-inbox entry belongs to, for the inbox
/// filters, the per-kind notification switches and mark-page-seen.
/// Only the pages the sync sweep actually diffs exist: attendance
/// percent moves and new notices. There is deliberately no marks /
/// timetable / exams / grades / calendar kind — the sweep produces
/// no such change today, and a kind with no producer would be a
/// switch that mutes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ErpInboxKind {
    Attendance,
    Notices,
}

/// What one change-inbox entry says, structured — the sweep's
/// `InboxChange`, carried to Kotlin as-is. No title/body copy is
/// baked in here: the screen renders the words from these fields,
/// so a wording fix never needs a stored-data migration. Percent
/// figures are the ERP-printed ones, never recomputed; `None`
/// means the ERP printed none on that side. There is no urgency
/// flag: MITAOE's attendance threshold is unmeasured, so no percent
/// move is labelled bad news by an invented rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ErpInboxChangeDetail {
    AttendancePercentChanged {
        course_code: String,
        course_name: Option<String>,
        old_percent: Option<f32>,
        new_percent: Option<f32>,
    },
    AttendanceSummaryPercentChanged {
        old_percent: Option<f32>,
        new_percent: Option<f32>,
    },
    NewNotice {
        notice_id: Option<String>,
        title: String,
        date: Option<String>,
    },
}

impl ErpInboxChangeDetail {
    /// The page this change belongs to.
    pub fn kind(&self) -> ErpInboxKind {
        match self {
            Self::AttendancePercentChanged { .. }
            | Self::AttendanceSummaryPercentChanged { .. } => ErpInboxKind::Attendance,
            Self::NewNotice { .. } => ErpInboxKind::Notices,
        }
    }
}

/// One change-inbox entry, ready to render: when the sweep found
/// it, plus the structured change itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpInboxChange {
    pub id: String,
    /// When it was found (ms since 1970).
    pub at_ms: i64,
    pub detail: ErpInboxChangeDetail,
}

impl ErpInboxChange {
    /// The page this change belongs to.
    pub fn kind(&self) -> ErpInboxKind {
        self.detail.kind()
    }
}

/// Changes selected for background notification and the watermark
/// to persist once Kotlin has posted them.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpInboxNotificationBatch {
    pub changes: Vec<ErpInboxChange>,
    pub watermark_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attendance_record_serialises_round_trip() {
        // Same pinned-shape rule as the other records; planner
        // verdicts stay null while the rule is unmeasured.
        let attendance = ErpAttendance {
            semester: Some("Semester 3".into()),
            session: Some("2026-27".into()),
            summary_total: 40,
            summary_present: 34,
            summary_absent: 6,
            summary_od: 0,
            summary_percent: Some(85.0),
            summary_matches_courses: true,
            courses: vec![ErpAttendanceCourse {
                course_code: "23CS301".into(),
                course_name: "Data Structures".into(),
                course_type: "Theory".into(),
                component: None,
                faculty_name: None,
                classes_total: 40,
                classes_present: 34,
                classes_absent: 6,
                classes_od: None,
                erp_percent: Some(85.0),
                computed_percent: Some(85.0),
                counts_add_up: true,
                skippable: None,
                classes_needed: None,
            }],
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&attendance).unwrap();
        assert!(json.contains("\"skippable\":null"), "{json}");
        assert_eq!(
            serde_json::from_str::<ErpAttendance>(&json).unwrap(),
            attendance
        );
    }

    #[test]
    fn fees_and_notices_records_serialise_round_trip() {
        // The serde shape is the bridge's pinned contract; moving the
        // records here for FFI must not change a single field name.
        let fees = ErpFees {
            kind: "Academic".into(),
            rows: vec![ErpFeeRow {
                year: "2026-27".into(),
                semester: Some("Sem 4".into()),
                category: "Tuition".into(),
                applied_paise: 10_000,
                paid_paise: 4_000,
                excess_paise: 0,
                outstanding_paise: 6_000,
                receipt_date: Some("2026-07-15".into()),
                receipt_no: Some("MOCK-RCPT-1".into()),
                cancelled: Some("NO".into()),
            }],
            installments: vec![ErpFeeInstallment {
                label: None,
                due_date: Some("2027-01-15".into()),
                fine_paise: None,
                payable_paise: Some(6_000),
            }],
            outstanding_paise: 6_000,
            is_cleared: false,
            next_due_date: Some("2027-01-15".into()),
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&fees).unwrap();
        // Payment stays out of the record shape itself, not just the UI.
        for banned in ["pay_url", "gateway", "checkout", "hand_off", "handoff"] {
            assert!(!json.contains(banned), "fees record carries {banned}");
        }
        assert_eq!(serde_json::from_str::<ErpFees>(&json).unwrap(), fees);

        let notices = ErpNotices {
            notices: vec![ErpNotice {
                id: None,
                title: "Library hours".into(),
                date: None,
                category: None,
                body: None,
                source: None,
                expires_on: None,
                has_attachment: false,
                attachment_label: None,
                attachment_url: None,
            }],
            fetched_at_unix: 1_767_225_600,
        };
        assert_eq!(
            serde_json::from_str::<ErpNotices>(&serde_json::to_string(&notices).unwrap()).unwrap(),
            notices
        );

        // A cache file carrying an attachment URL does not revive it.
        let tampered = r#"{"notices":[{"id":null,"title":"T","date":null,"category":null,"body":null,"source":null,"expires_on":null,"has_attachment":true,"attachment_label":"Receipt","attachment_url":"https://erp.example/pay"}],"fetched_at_unix":1}"#;
        let read: ErpNotices = serde_json::from_str(tampered).unwrap();
        assert_eq!(read.notices[0].attachment_url, None);

        // Nor does writing one store it: a record built with `Some`
        // serialises without the URL at all.
        let mut built = notices;
        built.notices[0].attachment_url = Some("https://erp.example/pay".into());
        let written = serde_json::to_string(&built).unwrap();
        assert!(!written.contains("attachment_url"), "{written}");
        assert!(!written.contains("erp.example"), "{written}");
    }

    #[test]
    fn timetable_record_serialises_round_trip() {
        // Same pinned-shape rule as fees/notices: moving the record
        // here for FFI must not change a single field name, and no
        // faculty/room field may appear — the ERP prints neither.
        let timetable = ErpTimetable {
            semester: Some("Semester 3".into()),
            session: Some("2026-27".into()),
            slots: vec![ErpTimetableSlot {
                weekday: "Mon".into(),
                slot_label: "09:00-10:00".into(),
                start_min: Some(540),
                end_min: Some(600),
                course_code: "23CS301".into(),
                course_name: None,
            }],
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&timetable).unwrap();
        for banned in ["faculty", "room", "block"] {
            assert!(!json.contains(banned), "timetable record carries {banned}");
        }
        assert_eq!(
            serde_json::from_str::<ErpTimetable>(&json).unwrap(),
            timetable
        );
    }

    #[test]
    fn exam_schedule_record_serialises_round_trip() {
        // Serde shape pinned as the bridge contract; no venue/seat
        // field may appear (seats live on the Admit Card page).
        let schedule = ErpExamSchedule {
            semester: Some("Semester 3".into()),
            exams: vec![ErpExam {
                date: "2027-01-05".into(),
                slot_label: "10:00 AM - 01:00 PM".into(),
                start_min: Some(600),
                end_min: Some(780),
                course_code: "23CS301".into(),
                course_name: Some("Data Structures".into()),
                semester: Some("Semester 3".into()),
                registration_kind: "Regular".into(),
                is_backlog: false,
            }],
            regular_count: 1,
            backlog_count: 0,
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&schedule).unwrap();
        for banned in ["venue", "seat"] {
            assert!(!json.contains(banned), "exam record carries {banned}");
        }
        assert_eq!(
            serde_json::from_str::<ErpExamSchedule>(&json).unwrap(),
            schedule
        );
    }

    #[test]
    fn academic_calendar_merges_holidays_and_exams_without_inventing_a_semester() {
        let holidays = ErpHolidays {
            holidays: vec![
                ErpHoliday {
                    title: "Christmas".into(),
                    date: "2026-12-25".into(),
                    day: Some("Friday".into()),
                },
                ErpHoliday {
                    title: "Founders Day".into(),
                    date: "to be announced".into(),
                    day: None,
                },
            ],
            fetched_at_unix: 100,
        };
        let exams = ErpExamSchedule {
            semester: Some("Semester 3".into()),
            exams: vec![
                ErpExam {
                    date: "2026-12-25".into(),
                    slot_label: "10:00 AM - 01:00 PM".into(),
                    start_min: Some(600),
                    end_min: Some(780),
                    course_code: "23CS301".into(),
                    course_name: Some("Data Structures".into()),
                    semester: Some("Semester 3".into()),
                    registration_kind: "Regular".into(),
                    is_backlog: false,
                },
                ErpExam {
                    date: "2026-12-24".into(),
                    slot_label: String::new(),
                    start_min: None,
                    end_min: None,
                    course_code: "23MA301".into(),
                    course_name: None,
                    semester: None,
                    registration_kind: "Backlog".into(),
                    is_backlog: true,
                },
            ],
            regular_count: 1,
            backlog_count: 1,
            fetched_at_unix: 200,
        };

        // Neither source saved is absence; one alone (even empty) is
        // a real calendar.
        assert_eq!(ErpAcademicCalendar::from_sources(None, None), None);
        let empty = ErpAcademicCalendar::from_sources(
            Some(&ErpHolidays {
                holidays: Vec::new(),
                fetched_at_unix: 7,
            }),
            None,
        )
        .unwrap();
        assert!(empty.events.is_empty());
        assert_eq!(empty.fetched_at_unix, 7);

        let calendar = ErpAcademicCalendar::from_sources(Some(&holidays), Some(&exams)).unwrap();
        assert_eq!((calendar.holiday_count, calendar.exam_count), (2, 2));
        assert_eq!(calendar.fetched_at_unix, 200);
        let order: Vec<(&str, ErpCalendarEventKind, &str)> = calendar
            .events
            .iter()
            .map(|event| (event.date.as_str(), event.kind, event.title.as_str()))
            .collect();
        assert_eq!(
            order,
            [
                ("2026-12-24", ErpCalendarEventKind::Exam, "23MA301"),
                ("2026-12-25", ErpCalendarEventKind::Holiday, "Christmas"),
                ("2026-12-25", ErpCalendarEventKind::Exam, "Data Structures"),
                // Raw text has no honest place among real dates: last.
                (
                    "to be announced",
                    ErpCalendarEventKind::Holiday,
                    "Founders Day"
                ),
            ]
        );
        assert_eq!(calendar.events[0].subtitle.as_deref(), Some("Backlog"));
        assert_eq!(calendar.events[1].subtitle.as_deref(), Some("Friday"));
        assert_eq!(calendar.events[1].start_min, None);
        assert_eq!(
            calendar.events[2].subtitle.as_deref(),
            Some("23CS301 · 10:00 AM - 01:00 PM")
        );
        assert_eq!(calendar.events[3].subtitle, None);

        // The serde shape is the bridge contract, and no semester
        // scaffolding may appear in it: no start/end, no days-left,
        // no months or working days the sources never printed.
        let json = serde_json::to_string(&calendar).unwrap();
        for banned in [
            "semester",
            "days_left",
            "months",
            "working",
            "instructional",
            "start_date",
            "end_date",
        ] {
            assert!(!json.contains(banned), "calendar record carries {banned}");
        }
        assert_eq!(
            serde_json::from_str::<ErpAcademicCalendar>(&json).unwrap(),
            calendar
        );
        assert_eq!(
            serde_json::from_str::<ErpHolidays>(&serde_json::to_string(&holidays).unwrap())
                .unwrap(),
            holidays
        );
    }

    #[test]
    fn internal_marks_record_serialises_round_trip() {
        // Serde shape pinned as the bridge contract; an absent
        // optional stays absent (the tab prints obtained only, so
        // no maximum or percent may be invented).
        let marks = ErpInternalMarks {
            semester: Some("Semester 3".into()),
            session: Some("2026-27".into()),
            courses: vec![ErpInternalMarksCourse {
                course_code: "23CS301T".into(),
                course_name: Some("Data Structures".into()),
                obtained: Some(24.0),
                components: vec![ErpInternalMarkComponent {
                    assessment_type: "Internal Assessment 1".into(),
                    obtained: None,
                    max: None,
                    is_declared: false,
                }],
                obtained_total: Some(24.0),
                declared_count: 0,
                component_count: 1,
                percent_of_declared_max: None,
            }],
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&marks).unwrap();
        assert!(json.contains("\"percent_of_declared_max\":null"));
        assert_eq!(
            serde_json::from_str::<ErpInternalMarks>(&json).unwrap(),
            marks
        );
    }
    #[test]
    fn results_record_serialises_round_trip() {
        // Serde shape pinned as the bridge contract; absent figures
        // stay null (unpublished is not zero SGPA), and no planner
        // field may appear — MITAOE's GPA rules are unverified, so
        // the record is display-only printed figures.
        let results = ErpResults {
            semester: Some("Semester 3".into()),
            session: Some("2026-27".into()),
            courses: vec![],
            summaries: vec![ErpResultSummary {
                session: Some("2025-26".into()),
                section: None,
                registered_courses: Some(6),
                failed_courses: Some(0),
                registered_credits: Some(22.0),
                earned_credits: Some(22.0),
                sgpa: Some(8.5),
                cgpa: Some(8.5),
                result_date: None,
            }],
            sgpa: Some(8.5),
            cgpa: Some(8.5),
            is_published: true,
            total_credits: Some(22.0),
            schema_verified: true,
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&results).unwrap();
        for banned in ["planner", "needed", "target_cgpa", "grade_points_scale"] {
            assert!(!json.contains(banned), "results record carries {banned}");
        }
        assert_eq!(serde_json::from_str::<ErpResults>(&json).unwrap(), results);
        let unpublished = ErpResults {
            semester: None,
            session: None,
            courses: vec![],
            summaries: vec![],
            sgpa: None,
            cgpa: None,
            is_published: false,
            total_credits: None,
            schema_verified: true,
            fetched_at_unix: 0,
        };
        let json = serde_json::to_string(&unpublished).unwrap();
        assert!(json.contains("\"sgpa\":null"), "{json}");
    }

    #[test]
    fn inbox_change_record_serialises_round_trip() {
        // Structured detail only: no baked title/body, no urgency
        // flag, percent figures exactly as printed.
        let change = ErpInboxChange {
            id: "1733200000000-0".into(),
            at_ms: 1_733_200_000_000,
            detail: ErpInboxChangeDetail::AttendancePercentChanged {
                course_code: "23CS301".into(),
                course_name: Some("Data Structures".into()),
                old_percent: Some(85.0),
                new_percent: Some(82.5),
            },
        };
        assert_eq!(change.kind(), ErpInboxKind::Attendance);
        let json = serde_json::to_string(&change).unwrap();
        for banned in ["urgent", "title", "body", "delta", "semester"] {
            assert!(
                !json.contains(banned),
                "inbox record carries {banned}: {json}"
            );
        }
        assert_eq!(
            serde_json::from_str::<ErpInboxChange>(&json).unwrap(),
            change
        );
        let notice = ErpInboxChangeDetail::NewNotice {
            notice_id: None,
            title: "Exam timetable".into(),
            date: None,
        };
        assert_eq!(notice.kind(), ErpInboxKind::Notices);
    }

    #[test]
    fn profile_record_serialises_round_trip_and_stays_redacted() {
        // Serde shape pinned as the bridge contract, photo pattern
        // included; no contact/credential key may appear, and Debug
        // is presence-only so a log line never carries name/PRN.
        let profile = ErpProfile {
            name: "Mock Student".into(),
            prn: Some("MOCK0000001".into()),
            programme: Some("B.Tech".into()),
            branch: Some("Computer Engineering".into()),
            semester: Some("Semester 3".into()),
            division: None,
            batch: None,
            display_subtitle: Some("B.Tech \u{b7} Computer Engineering".into()),
            photo_pattern: Some(ErpPhotoPattern {
                src_shape: ErpPhotoSrcShape::SameOriginPath,
                src_has_query: false,
                alt_present: true,
                title_present: false,
                width: Some(120),
                height: None,
            }),
            fetched_at_unix: 1_767_225_600,
        };
        let json = serde_json::to_string(&profile).unwrap();
        for banned in ["email", "phone", "extra", "password", "token", "cookie"] {
            assert!(!json.contains(banned), "profile record carries {banned}");
        }
        assert!(
            json.contains("\"src_shape\":\"same_origin_path\""),
            "{json}"
        );
        assert_eq!(serde_json::from_str::<ErpProfile>(&json).unwrap(), profile);
        let debug = format!("{profile:?}");
        assert!(!debug.contains("Mock Student"), "{debug}");
        assert!(!debug.contains("MOCK0000001"), "{debug}");
    }
}
