//! Every signed-in read page, once: its name and arguments (as the app
//! sends them to the fetch engine), the app's cache file, how fresh the
//! cache may be, how to build its request, how to parse the response, and
//! how to tell an empty result. Same registry contract as
//! `vtop-proto::spec`: a new read page is one [`PageSpec`] here, listed in
//! [`each`], plus its parser. Names and cache files are stable once shipped
//! (old caches and the change inbox key off them); never rename one.
//!
//! **Request builders are recon stubs.** Each validates its arguments, then
//! returns [`ErpError::ReconPending`] — no ERP path has been verified yet,
//! and a guessed URL must never be sent. After recon, a builder returns the
//! real [`Request`] for the authenticated session to carry; the signature
//! does not change.

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::error::{ErpError, ErpResult};
use crate::http::Request;
use crate::parsers::{
    academic_calendar, admit_card, attendance, exam_schedule, fees, marks, notices, profile,
    results, timetable,
};
use crate::types::{
    AcademicCalendarData, AdmitCardData, AttendanceData, ExamScheduleData, FeeStatus, MarksData,
    NoticesData, ResultData, StudentProfile, TimetableData,
};

/// A page's arguments as they travel: the semester (None for a page not
/// kept per semester) and [`PageSpec::args`] by name.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<'a> {
    pub semester: Option<&'a str>,
    pub args: &'a [(&'a str, &'a str)],
}

impl Query<'static> {
    pub const NONE: Self = Query {
        semester: None,
        args: &[],
    };
}

impl<'a> Query<'a> {
    pub fn for_semester(semester: &'a str) -> Self {
        Self {
            semester: Some(semester),
            args: &[],
        }
    }

    /// Argument value by name, `""` when absent (builders validate).
    pub fn arg(&self, name: &str) -> &'a str {
        self.args
            .iter()
            .find(|(key, _)| *key == name)
            .map_or("", |(_, value)| *value)
    }

    /// Argument value, or a typed error before any sign-in/network use.
    pub fn require_arg(&self, name: &str) -> ErpResult<&'a str> {
        let value = self.arg(name);
        if value.trim().is_empty() {
            Err(ErpError::InvalidArgument(format!(
                "missing required argument: {name}"
            )))
        } else {
            Ok(value)
        }
    }
}

/// One read page of the ERP.
pub struct PageSpec<T> {
    /// Stable page name (`attendance`, `exam_schedule`, …).
    pub name: &'static str,
    /// Argument names the page takes, beyond the semester.
    pub args: &'static [&'static str],
    /// The app's cache copy, under `pages/` (`pages/<semester>/` for a
    /// semester's page). Parsed JSON, rendered cache-first offline.
    pub cache_file: &'static str,
    /// How old the cache may be before background sync refetches it.
    /// A hint for the sync scheduler, not a correctness bound: the UI
    /// always renders cache first regardless of age.
    pub freshness_ttl_secs: u64,
    /// Validates arguments, then builds the request for the authenticated
    /// session. Stub until recon: returns [`ErpError::ReconPending`].
    pub build_request: fn(&Query) -> ErpResult<Request>,
    /// Parses a response body into typed data, stamped `fetched_at_unix`.
    pub parse: fn(&str, u64) -> ErpResult<T>,
    /// True when the parsed result holds no meaningful data. Used to warn
    /// when a large 200 OK body parses empty after an ERP layout change,
    /// and to keep an empty parse from overwriting a good cache.
    pub is_empty: fn(&T) -> bool,
}

/// Each [`PageSpec`] in turn, for a list of every page (sync scheduler,
/// cache warmer, diagnostics). Pages are read back too (the phone's cache,
/// older apps), hence `DeserializeOwned`.
pub trait Visit {
    fn page<T: Serialize + DeserializeOwned + Send + 'static>(
        &mut self,
        spec: &'static PageSpec<T>,
    );
}

pub fn each(visit: &mut impl Visit) {
    visit.page(&ATTENDANCE);
    visit.page(&TIMETABLE);
    visit.page(&MARKS);
    visit.page(&RESULTS);
    visit.page(&FEES);
    visit.page(&NOTICES);
    visit.page(&EXAM_SCHEDULE);
    visit.page(&ADMIT_CARD);
    visit.page(&PROFILE);
    visit.page(&ACADEMIC_CALENDAR);
}

/// Each spec's name, in [`each`]'s order.
pub fn names() -> Vec<&'static str> {
    struct Names(Vec<&'static str>);

    impl Visit for Names {
        fn page<T: Serialize + Send + 'static>(&mut self, spec: &'static PageSpec<T>) {
            self.0.push(spec.name);
        }
    }

    let mut names = Names(Vec::new());
    each(&mut names);
    names.0
}

/// The recon stub every builder shares until its real path is verified.
/// Argument validation still runs first in each builder, so callers get
/// `InvalidArgument` for a malformed query even before recon lands.
fn recon_pending(page: &str) -> ErpResult<Request> {
    Err(ErpError::ReconPending(page.to_string()))
}

const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

pub const ATTENDANCE: PageSpec<AttendanceData> = PageSpec {
    name: attendance::PAGE,
    args: &[],
    cache_file: "attendance.json",
    freshness_ttl_secs: 6 * HOUR,
    build_request: |_| recon_pending(attendance::PAGE),
    parse: attendance::parse_attendance,
    is_empty: |d| d.courses.is_empty(),
};

pub const TIMETABLE: PageSpec<TimetableData> = PageSpec {
    name: timetable::PAGE,
    args: &[],
    cache_file: "timetable.json",
    freshness_ttl_secs: DAY,
    build_request: |_| recon_pending(timetable::PAGE),
    parse: timetable::parse_timetable,
    is_empty: |d| d.slots.is_empty(),
};

pub const MARKS: PageSpec<MarksData> = PageSpec {
    name: marks::PAGE,
    args: &[],
    cache_file: "marks.json",
    freshness_ttl_secs: 6 * HOUR,
    build_request: |_| recon_pending(marks::PAGE),
    parse: marks::parse_marks,
    is_empty: |d| d.assessments.is_empty(),
};

pub const RESULTS: PageSpec<ResultData> = PageSpec {
    name: results::PAGE,
    args: &[],
    cache_file: "results.json",
    freshness_ttl_secs: DAY,
    build_request: |_| recon_pending(results::PAGE),
    parse: results::parse_results,
    is_empty: |d| d.courses.is_empty() && d.sgpa.is_none(),
};

pub const FEES: PageSpec<FeeStatus> = PageSpec {
    name: fees::PAGE,
    args: &["academic_year"],
    cache_file: "fees.json",
    freshness_ttl_secs: DAY,
    build_request: |q| {
        q.require_arg("academic_year")?;
        recon_pending(fees::PAGE)
    },
    parse: fees::parse_fees,
    is_empty: |d| d.components.is_empty() && d.total_due_paise == 0,
};

pub const NOTICES: PageSpec<NoticesData> = PageSpec {
    name: notices::PAGE,
    args: &[],
    cache_file: "notices.json",
    freshness_ttl_secs: 6 * HOUR,
    build_request: |_| recon_pending(notices::PAGE),
    parse: notices::parse_notices,
    is_empty: |d| d.notices.is_empty(),
};

pub const EXAM_SCHEDULE: PageSpec<ExamScheduleData> = PageSpec {
    name: exam_schedule::PAGE,
    args: &[],
    cache_file: "exam_schedule.json",
    freshness_ttl_secs: DAY,
    build_request: |_| recon_pending(exam_schedule::PAGE),
    parse: exam_schedule::parse_exam_schedule,
    is_empty: |d| d.exams.is_empty(),
};

pub const ADMIT_CARD: PageSpec<AdmitCardData> = PageSpec {
    name: admit_card::PAGE,
    args: &["exam"],
    cache_file: "admit_card.json",
    freshness_ttl_secs: DAY,
    build_request: |q| {
        q.require_arg("exam")?;
        recon_pending(admit_card::PAGE)
    },
    parse: admit_card::parse_admit_card,
    is_empty: |d| !d.download_available && d.seat_no.is_none(),
};

pub const PROFILE: PageSpec<StudentProfile> = PageSpec {
    name: profile::PAGE,
    args: &[],
    cache_file: "profile.json",
    freshness_ttl_secs: 7 * DAY,
    build_request: |_| recon_pending(profile::PAGE),
    parse: profile::parse_profile,
    is_empty: |d| d.name.trim().is_empty(),
};

pub const ACADEMIC_CALENDAR: PageSpec<AcademicCalendarData> = PageSpec {
    name: academic_calendar::PAGE,
    args: &["academic_year"],
    cache_file: "academic_calendar.json",
    freshness_ttl_secs: 7 * DAY,
    build_request: |q| {
        q.require_arg("academic_year")?;
        recon_pending(academic_calendar::PAGE)
    },
    parse: academic_calendar::parse_academic_calendar,
    is_empty: |d| d.entries.is_empty(),
};
