//! A watched page's identity and status, with no I/O: ports of Kotlin's `PageEvent.next`,
//! `PageActivity` and `refreshTrigger`.

#![allow(
    clippy::large_enum_variant,
    reason = "PageContent is an FFI data enum; variant shapes are the generated Kotlin API"
)]

use super::problem::Problem;
use crate::erp_pages::{
    ErpAcademicCalendar, ErpAdmitCard, ErpAssignments, ErpAttendance, ErpAttendanceDetail,
    ErpCourseRegistered, ErpDashboard, ErpExamRegistration, ErpExamSchedule, ErpFeedback, ErpFees,
    ErpGrievanceHistory, ErpInternalMarks, ErpMentor, ErpNotices, ErpOdRecords, ErpPlacements,
    ErpProfile, ErpResults, ErpStudentDetail, ErpTimetable,
};

/// Every page a screen watches. [`PageId::name`] gives its id in logs, flows and queue keys.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PageId {
    Attendance,
    /// `item`: the course code (the popup's identity; a legacy
    /// `<code>.theory`/`.lab` key is normalised to the code by the
    /// bridge accessor). The popup postback is unverified, so the
    /// watch reads the bridge cache envelope and the fetch refuses
    /// honestly until that mechanics capture lands.
    AttendanceDetail,
    Timetable,
    /// The light academic calendar (holidays + exam sittings); no item.
    Calendar,
    Marks,
    Exams,
    /// MITAOE ERP Result Details (`ErpResults`): per-semester
    /// summary rows as printed, display-only — no GPA planner
    /// derives from it while MITAOE's grade-point/CGPA rules are
    /// unverified. The summaries are the history; there is no
    /// separate grade-history page.
    Grades,
    Profile,
    /// MITAOE ERP fees, read-only display (payment is permanently out).
    /// No cache/fetch row yet: the watch reads nothing and refuses the
    /// fetch until the ERP cache-I/O + transport increments land
    /// (docs/DATA-LAYER-BRIDGE.md gap list).
    Fees,
    /// MITAOE ERP notices. Same not-yet-wired state as [`PageId::Fees`].
    Notices,
    /// MITAOE ERP dashboard widgets in one record (`ErpDashboard`):
    /// the home screen's one-fetch summary; the dedicated pages
    /// carry the deeper grain.
    Dashboard,
    /// MITAOE ERP Exam Registration grid (`ErpExamRegistration`):
    /// registered papers/status as printed, read-only.
    ExamRegistration,
    /// MITAOE ERP Admit Card table (`ErpAdmitCard`): seat numbers
    /// as printed; the card document stays a host download through
    /// the session, never a stored URL.
    AdmitCard,
    /// MITAOE ERP Student Complete Detail identity tabs
    /// (`ErpStudentDetail`): generic sections, privacy-sensitive,
    /// cache stays on-device.
    StudentDetail,
    /// MITAOE ERP Course Registered tab (`ErpCourseRegistered`):
    /// also the join source for timetable course names.
    CourseRegistered,
    /// MITAOE ERP OD records (`ErpOdRecords`): the read side only;
    /// applying is a write action, not a page watch.
    OdRecords,
    /// MITAOE ERP Placement Scheduled drives (`ErpPlacements`);
    /// salary stays verbatim text.
    Placement,
    /// MITAOE ERP assignments count (`ErpAssignments`): a count
    /// only — the detail behind it is unverified.
    Assignments,
    /// MITAOE ERP Mentor-Mentee tab (`ErpMentor`): generic
    /// sections, mentor name lifted only when plainly labelled.
    Mentor,
    /// MITAOE ERP Student Feedback table, read side
    /// (`ErpFeedback`); submitting is a write action.
    Feedback,
    /// MITAOE ERP Grievance Redressal history
    /// (`ErpGrievanceHistory`); filing is a write action.
    GrievanceHistory,
}

impl PageId {
    /// Name used in logs, flows and queue keys (`attendance_detail`).
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Attendance => "attendance",
            Self::AttendanceDetail => "attendance_detail",
            Self::Timetable => "timetable",
            Self::Calendar => "calendar",
            Self::Marks => "marks",
            Self::Exams => "exams",
            Self::Grades => "grades",
            Self::Profile => "profile",
            Self::Fees => "fees",
            Self::Notices => "notices",
            Self::Dashboard => "dashboard",
            Self::ExamRegistration => "exam_registration",
            Self::AdmitCard => "admit_card",
            Self::StudentDetail => "student_detail",
            Self::CourseRegistered => "course_registered",
            Self::OdRecords => "od_records",
            Self::Placement => "placement",
            Self::Assignments => "assignments",
            Self::Mentor => "mentor",
            Self::Feedback => "feedback",
            Self::GrievanceHistory => "grievance_history",
        }
    }

    /// Name used in sync labels and `page` log fields (`history`).
    pub const fn sync_name(&self) -> &'static str {
        match self {
            Self::Attendance => "attendance",
            Self::AttendanceDetail => "history",
            Self::Timetable => "timetable",
            Self::Calendar => "calendar",
            Self::Marks => "marks",
            Self::Exams => "exams",
            Self::Grades => "grades",
            Self::Profile => "profile",
            Self::Fees => "fees",
            Self::Notices => "notices",
            Self::Dashboard => "dashboard",
            Self::ExamRegistration => "exam_registration",
            Self::AdmitCard => "admit_card",
            Self::StudentDetail => "student_detail",
            Self::CourseRegistered => "course_registered",
            Self::OdRecords => "od_records",
            Self::Placement => "placement",
            Self::Assignments => "assignments",
            Self::Mentor => "mentor",
            Self::Feedback => "feedback",
            Self::GrievanceHistory => "grievance_history",
        }
    }

    /// Clean student-facing label for this page.
    pub const fn display_name(&self) -> &'static str {
        match self {
            Self::Attendance => "Attendance",
            Self::AttendanceDetail => "Class history",
            Self::Timetable => "Timetable",
            Self::Calendar => "Calendar",
            Self::Marks => "Marks",
            Self::Exams => "Exams",
            Self::Grades => "Grades",
            Self::Profile => "Profile",
            Self::Fees => "Fees",
            Self::Notices => "Notices",
            Self::Dashboard => "Dashboard",
            Self::ExamRegistration => "Exam registration",
            Self::AdmitCard => "Admit card",
            Self::StudentDetail => "Student detail",
            Self::CourseRegistered => "Registered courses",
            Self::OdRecords => "OD records",
            Self::Placement => "Placement",
            Self::Assignments => "Assignments",
            Self::Mentor => "Mentor",
            Self::Feedback => "Feedback",
            Self::GrievanceHistory => "Grievance history",
        }
    }
}

/// `page`'s id: `attendance`, `attendance_detail`, ...
#[cfg_attr(feature = "ffi", boltffi::export)]
pub fn page_id_name(page: PageId) -> String {
    page.name().into()
}

/// What a screen shows of a page (the data itself is read by the screen when `updated_at`
/// changes). `count` and `flow` are for logs and the state dump: how many rows, and the flow
/// the data came in.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PageStatus {
    /// Nothing to show yet (no cache; the first fetch runs). `waiting`: the fetch is queued
    /// behind other pages ("Waiting for Attendance to finish"), set after a moment.
    Loading { waiting: Option<String> },
    /// Cached or fresh data from `updated_at` (unix seconds), and what its refresh is doing.
    Ready {
        updated_at: i64,
        count: Option<i32>,
        flow: String,
        activity: PageActivity,
    },
    /// Nothing cached and the fetch failed.
    Failed { problem: Problem },
}

/// Decoded payload of a watched page, matching every variant of [`PageId`]
/// (the MITAOE ERP bridge records: attendance and its class-history
/// detail, timetable, calendar, marks, exams, grades, profile, fees,
/// notices, dashboard, exam registration, admit card, student
/// detail, registered courses, OD records, placement, assignments,
/// mentor, feedback and grievance history).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PageContent {
    Attendance { data: ErpAttendance },
    AttendanceDetail { data: ErpAttendanceDetail },
    Timetable { data: ErpTimetable },
    Calendar { data: ErpAcademicCalendar },
    Marks { data: ErpInternalMarks },
    Exams { data: ErpExamSchedule },
    Grades { data: ErpResults },
    Profile { data: ErpProfile },
    Fees { data: ErpFees },
    Notices { data: ErpNotices },
    Dashboard { data: ErpDashboard },
    ExamRegistration { data: ErpExamRegistration },
    AdmitCard { data: ErpAdmitCard },
    StudentDetail { data: ErpStudentDetail },
    CourseRegistered { data: ErpCourseRegistered },
    OdRecords { data: ErpOdRecords },
    Placement { data: ErpPlacements },
    Assignments { data: ErpAssignments },
    Mentor { data: ErpMentor },
    Feedback { data: ErpFeedback },
    GrievanceHistory { data: ErpGrievanceHistory },
}

/// One update pushed by a page watch: always the latest [`PageStatus`], with [`PageContent`] only
/// on the initial cached push or when the cached `(semester, updated_at)` changed.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PageSnapshot {
    pub status: PageStatus,
    pub content: Option<PageContent>,
}

/// What a ready page's refresh is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum PageActivity {
    Idle,
    /// A fetch runs; `waiting` as in [`PageStatus::Loading`] while it is queued.
    Refreshing {
        waiting: Option<String>,
    },
    /// The last refresh failed with `problem`; the data was kept.
    Stale {
        problem: Problem,
    },
}

impl PageActivity {
    /// After a fetch that ended without an answer (cancelled, or dropped from the queue).
    pub fn settled(self) -> Self {
        match self {
            Self::Refreshing { .. } => Self::Idle,
            other => other,
        }
    }

    /// `text` as the refresh's `waiting`; only a running fetch waits.
    pub fn waiting(self, text: Option<String>) -> Self {
        match self {
            Self::Refreshing { .. } => Self::Refreshing { waiting: text },
            other => other,
        }
    }
}

/// A page read or fetched: when, and how many rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageData {
    pub updated_at: i64,
    pub count: Option<i32>,
}

/// What happens to a watched page; [`next`] is the status after each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageEvent {
    /// The saved copy, read before any fetch of the watch starts, in `flow`.
    CacheLoaded {
        data: PageData,
        flow: String,
    },
    /// A re-read of the saved copy (e.g. a background fetch landed newer data), in `flow`.
    CacheReloaded {
        data: PageData,
        flow: String,
    },
    FetchStarted,
    /// The fetch waits for a lane behind `text`, or no longer (None).
    WaitingChanged(Option<String>),
    FetchSucceeded {
        data: PageData,
        flow: String,
    },
    FetchFailed(Problem),
    /// Waited off screen too long and never ran, in `flow`.
    FetchDropped {
        flow: String,
    },
    /// Cancelled before it answered (sign-out, an account switch), in `flow`.
    FetchCancelled {
        flow: String,
    },
}

fn ready(data: PageData, flow: String, activity: PageActivity) -> PageStatus {
    PageStatus::Ready {
        updated_at: data.updated_at,
        count: data.count,
        flow,
        activity,
    }
}

/// The status after `event`. A loading page always has its cache read or a fetch going, so a
/// fetch that ends without an answer and nothing to show fails rather than spinning on. Fresh
/// data always wins; the cache only fills a page that has none.
pub fn next(status: PageStatus, event: PageEvent) -> PageStatus {
    use PageStatus as S;
    match (status, event) {
        (S::Loading { .. }, PageEvent::CacheLoaded { data, flow }) => {
            ready(data, flow, PageActivity::Idle)
        }
        (S::Failed { problem }, PageEvent::CacheLoaded { data, flow }) => {
            ready(data, flow, PageActivity::Stale { problem })
        }
        (ready @ S::Ready { .. }, PageEvent::CacheLoaded { .. }) => ready,
        (S::Loading { .. } | S::Failed { .. }, PageEvent::CacheReloaded { data, flow }) => {
            ready(data, flow, PageActivity::Idle)
        }
        (
            S::Ready {
                updated_at,
                count,
                flow: current_flow,
                activity,
            },
            PageEvent::CacheReloaded { data, flow },
        ) => {
            if data.updated_at > updated_at {
                let activity = match activity {
                    PageActivity::Refreshing { waiting } => PageActivity::Refreshing { waiting },
                    PageActivity::Idle | PageActivity::Stale { .. } => PageActivity::Idle,
                };
                ready(data, flow, activity)
            } else {
                S::Ready {
                    updated_at,
                    count,
                    flow: current_flow,
                    activity,
                }
            }
        }
        (
            S::Ready {
                updated_at,
                count,
                flow,
                ..
            },
            PageEvent::FetchStarted,
        ) => S::Ready {
            updated_at,
            count,
            flow,
            activity: PageActivity::Refreshing { waiting: None },
        },
        (_, PageEvent::FetchStarted) => S::Loading { waiting: None },
        (S::Loading { .. }, PageEvent::WaitingChanged(waiting)) => S::Loading { waiting },
        (
            S::Ready {
                updated_at,
                count,
                flow,
                activity,
            },
            PageEvent::WaitingChanged(text),
        ) => S::Ready {
            updated_at,
            count,
            flow,
            activity: activity.waiting(text),
        },
        (failed @ S::Failed { .. }, PageEvent::WaitingChanged(_)) => failed,
        // A stale fetch finishing after a newer one must not regress the
        // page to its older data (concurrent fetches complete out of order):
        // keep the newer copy, only the refresh activity settles.
        (
            S::Ready {
                updated_at,
                count,
                flow,
                ..
            },
            PageEvent::FetchSucceeded { data, .. },
        ) if data.updated_at < updated_at => S::Ready {
            updated_at,
            count,
            flow,
            activity: PageActivity::Idle,
        },
        (_, PageEvent::FetchSucceeded { data, flow }) => ready(data, flow, PageActivity::Idle),
        (
            S::Ready {
                updated_at,
                count,
                flow,
                ..
            },
            PageEvent::FetchFailed(problem),
        ) => S::Ready {
            updated_at,
            count,
            flow,
            activity: PageActivity::Stale { problem },
        },
        (_, PageEvent::FetchFailed(problem)) => S::Failed { problem },
        (status, PageEvent::FetchDropped { flow } | PageEvent::FetchCancelled { flow }) => {
            settled(status, &flow)
        }
    }
}

/// A fetch ended without an answer: a ready page keeps its data, one with nothing shows "Not
/// Loaded" (not the student's doing, so no toast by default).
fn settled(status: PageStatus, flow: &str) -> PageStatus {
    match status {
        PageStatus::Ready {
            updated_at,
            count,
            flow,
            activity,
        } => PageStatus::Ready {
            updated_at,
            count,
            flow,
            activity: activity.settled(),
        },
        PageStatus::Loading { .. } => PageStatus::Failed {
            problem: Problem::not_loaded(flow),
        },
        failed @ PageStatus::Failed { .. } => failed,
    }
}

/// What wakes a watch's refresh: the screen opened, or the app came back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    Open,
    Resume,
}

/// What a wake decides from. `ready`: something is shown; `running`: its fetch still runs (the
/// screen left mid-fetch); `fetched`: a watch fetched the selected semester already; `stale`:
/// older than `PageMaxAge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seen {
    pub ready: bool,
    pub running: bool,
    pub auto_refresh: bool,
    pub fetched: bool,
    pub stale: bool,
}

impl Default for Seen {
    fn default() -> Self {
        Self {
            ready: true,
            running: false,
            auto_refresh: true,
            fetched: true,
            stale: false,
        }
    }
}

/// Why a watch fetches on `wake`, or None for no fetch.
pub fn refresh_trigger(wake: Wake, seen: Seen) -> Option<&'static str> {
    match wake {
        Wake::Resume => (seen.auto_refresh && seen.stale).then_some("resume"),
        // Nothing to show: always fetch.
        Wake::Open if !seen.ready => Some("open"),
        // Join it (no request) to show its result.
        Wake::Open if seen.running => Some("rejoin"),
        Wake::Open if !seen.auto_refresh => None,
        Wake::Open if !seen.fetched => Some("open"),
        Wake::Open if seen.stale => Some("stale"),
        Wake::Open => None,
    }
}

fn page_display_name(id: &str) -> String {
    let known = match id {
        "attendance" => PageId::Attendance.display_name(),
        "attendance_detail" | "history" => PageId::AttendanceDetail.display_name(),
        "timetable" => PageId::Timetable.display_name(),
        "calendar" => PageId::Calendar.display_name(),
        "marks" => PageId::Marks.display_name(),
        "exams" => PageId::Exams.display_name(),
        "grades" => PageId::Grades.display_name(),
        // Historical log ids: the legacy grade-history/details
        // pages are gone (results summaries are the history).
        "grade_history" => "Grade history",
        "grade_details" => "Grade details",
        "profile" => PageId::Profile.display_name(),
        "fees" => PageId::Fees.display_name(),
        "notices" => PageId::Notices.display_name(),
        "dashboard" => PageId::Dashboard.display_name(),
        "exam_registration" => PageId::ExamRegistration.display_name(),
        "admit_card" => PageId::AdmitCard.display_name(),
        "student_detail" => PageId::StudentDetail.display_name(),
        "course_registered" => PageId::CourseRegistered.display_name(),
        "od_records" => PageId::OdRecords.display_name(),
        "placement" => PageId::Placement.display_name(),
        "assignments" => PageId::Assignments.display_name(),
        "mentor" => PageId::Mentor.display_name(),
        "feedback" => PageId::Feedback.display_name(),
        "grievance_history" => PageId::GrievanceHistory.display_name(),
        "semesters" => "Semesters",
        _ => {
            // An unknown id is shown to the student: control and
            // bidi-override characters in it must not break or spoof
            // the "Waiting for …" line.
            let name: String = id
                .replace('_', " ")
                .chars()
                .filter(|c| {
                    !c.is_control()
                        && !matches!(*c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
                })
                .collect();
            let name = name.trim();
            let mut chars = name.chars();
            return chars
                .next()
                .map_or_default(|first| first.to_uppercase().chain(chars).collect());
        }
    };
    known.into()
}

/// "Waiting for Attendance to finish" behind the page ids holding the lanes; None with none.
pub fn waiting_for(pages: &[String]) -> Option<String> {
    // Blank ids name nothing and a page holding two lanes is still one page.
    let mut distinct: Vec<&str> = Vec::new();
    for page in pages {
        let page = page.trim();
        if !page.is_empty() && !distinct.iter().any(|seen| seen.eq_ignore_ascii_case(page)) {
            distinct.push(page);
        }
    }
    match distinct.as_slice() {
        [] => None,
        [page] => {
            let name = page_display_name(page);
            if name.is_empty() {
                Some("Waiting for other pages to finish".into())
            } else {
                Some(format!("Waiting for {name} to finish"))
            }
        }
        _ => Some("Waiting for other pages to finish".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::problem::ProblemKind;

    fn offline() -> Problem {
        Problem {
            kind: ProblemKind::Offline,
            title: "Offline".into(),
            message: "Connect and try again.".into(),
            flow: "f1".into(),
            retryable: true,
            user_initiated: true,
            scope: None,
        }
    }

    fn at(updated_at: i64) -> PageData {
        PageData {
            updated_at,
            count: None,
        }
    }

    fn ready(updated_at: i64, activity: PageActivity) -> PageStatus {
        PageStatus::Ready {
            updated_at,
            count: None,
            flow: "f".into(),
            activity,
        }
    }

    fn loading() -> PageStatus {
        PageStatus::Loading { waiting: None }
    }

    fn cache(updated_at: i64) -> PageEvent {
        PageEvent::CacheLoaded {
            data: at(updated_at),
            flow: "f".into(),
        }
    }

    fn reloaded(updated_at: i64) -> PageEvent {
        PageEvent::CacheReloaded {
            data: at(updated_at),
            flow: "f".into(),
        }
    }

    fn fresh(updated_at: i64) -> PageEvent {
        PageEvent::FetchSucceeded {
            data: at(updated_at),
            flow: "f".into(),
        }
    }

    fn after(status: PageStatus, events: impl IntoIterator<Item = PageEvent>) -> PageStatus {
        events.into_iter().fold(status, next)
    }

    fn refreshing(waiting: Option<&str>) -> PageActivity {
        PageActivity::Refreshing {
            waiting: waiting.map(str::to_owned),
        }
    }

    fn stale() -> PageActivity {
        PageActivity::Stale { problem: offline() }
    }

    fn waiting(text: Option<&str>) -> PageEvent {
        PageEvent::WaitingChanged(text.map(str::to_owned))
    }

    #[test]
    fn the_cache_shows_first_then_the_fetch_refreshes_it() {
        let cached = after(loading(), [cache(10)]);
        assert_eq!(cached, ready(10, PageActivity::Idle));
        let busy = after(
            cached,
            [
                PageEvent::FetchStarted,
                waiting(Some("Waiting for Marks to finish")),
            ],
        );
        assert_eq!(
            busy,
            ready(10, refreshing(Some("Waiting for Marks to finish")))
        );
        assert_eq!(
            after(busy, [waiting(None), fresh(20)]),
            ready(20, PageActivity::Idle)
        );
    }

    #[test]
    fn a_failure_keeps_the_cache_or_fails_with_none() {
        let failed = PageEvent::FetchFailed(offline());
        assert_eq!(
            after(
                loading(),
                [cache(10), PageEvent::FetchStarted, failed.clone()]
            ),
            ready(10, stale())
        );
        assert_eq!(
            after(loading(), [PageEvent::FetchStarted, failed]),
            PageStatus::Failed { problem: offline() }
        );
        assert_eq!(
            next(
                PageStatus::Failed { problem: offline() },
                PageEvent::FetchStarted
            ),
            loading()
        );
    }

    #[test]
    fn fresh_data_is_never_overwritten_by_the_cache() {
        let got = after(loading(), [PageEvent::FetchStarted, fresh(20)]);
        assert_eq!(next(got.clone(), cache(10)), got);
        assert_eq!(
            next(PageStatus::Failed { problem: offline() }, cache(10)),
            ready(10, stale())
        );
    }

    #[test]
    fn a_stale_fetch_finishing_late_does_not_regress_newer_data() {
        let current = ready(20, refreshing(None));
        assert_eq!(next(current, fresh(10)), ready(20, PageActivity::Idle));
        // Same-age or newer data still lands.
        assert_eq!(
            next(ready(20, refreshing(None)), fresh(20)),
            ready(20, PageActivity::Idle)
        );
        assert_eq!(
            next(ready(20, refreshing(None)), fresh(30)),
            ready(30, PageActivity::Idle)
        );
    }

    #[test]
    fn cache_reloaded_updates_when_newer_and_ignores_older_or_same() {
        assert_eq!(next(loading(), reloaded(10)), ready(10, PageActivity::Idle));
        assert_eq!(
            next(PageStatus::Failed { problem: offline() }, reloaded(10)),
            ready(10, PageActivity::Idle)
        );
        assert_eq!(
            next(ready(10, PageActivity::Idle), reloaded(20)),
            ready(20, PageActivity::Idle)
        );
        assert_eq!(
            next(ready(10, stale()), reloaded(20)),
            ready(20, PageActivity::Idle)
        );
        assert_eq!(
            next(ready(10, refreshing(Some("Waiting"))), reloaded(20)),
            ready(20, refreshing(Some("Waiting")))
        );
        let current = ready(20, PageActivity::Idle);
        assert_eq!(next(current.clone(), reloaded(10)), current);
        assert_eq!(next(current.clone(), reloaded(20)), current);
    }

    #[test]
    fn a_fetch_ending_without_an_answer_never_leaves_the_spinner() {
        let cancelled = PageEvent::FetchCancelled { flow: "f2".into() };
        let dropped = PageEvent::FetchDropped { flow: "f3".into() };
        let PageStatus::Failed { problem } =
            after(loading(), [PageEvent::FetchStarted, cancelled.clone()])
        else {
            panic!("not failed");
        };
        assert_eq!(problem.flow, "f2");
        assert!(problem.retryable && !problem.user_initiated);
        assert!(matches!(
            after(loading(), [PageEvent::FetchStarted, dropped.clone()]),
            PageStatus::Failed { .. }
        ));
        let busy = ready(10, refreshing(Some("Waiting")));
        assert_eq!(
            next(busy.clone(), cancelled.clone()),
            ready(10, PageActivity::Idle)
        );
        assert_eq!(next(busy, dropped), ready(10, PageActivity::Idle));
        assert_eq!(next(ready(10, stale()), cancelled), ready(10, stale()));
    }

    #[test]
    fn only_a_fetch_waits_for_a_lane() {
        assert_eq!(
            next(loading(), waiting(Some("Waiting"))),
            PageStatus::Loading {
                waiting: Some("Waiting".into())
            }
        );
        let failed = PageStatus::Failed { problem: offline() };
        assert_eq!(next(failed.clone(), waiting(Some("Waiting"))), failed);
        let idle = ready(10, PageActivity::Idle);
        assert_eq!(next(idle.clone(), waiting(Some("Waiting"))), idle);
    }

    #[test]
    fn only_a_running_fetch_waits_and_settles_without_an_answer() {
        assert_eq!(
            refreshing(None).waiting(Some("Waiting".into())),
            refreshing(Some("Waiting"))
        );
        assert_eq!(refreshing(Some("Waiting")).waiting(None), refreshing(None));
        assert_eq!(
            PageActivity::Idle.waiting(Some("Waiting".into())),
            PageActivity::Idle
        );
        assert_eq!(stale().waiting(Some("Waiting".into())), stale());
        assert_eq!(refreshing(Some("Waiting")).settled(), PageActivity::Idle);
        assert_eq!(stale().settled(), stale());
        assert_eq!(PageActivity::Idle.settled(), PageActivity::Idle);
    }

    #[test]
    fn waiting_names_one_page_or_others() {
        assert_eq!(waiting_for(&[]), None);
        assert_eq!(
            waiting_for(&["grade_history".into()]).as_deref(),
            Some("Waiting for Grade history to finish")
        );
        assert_eq!(
            waiting_for(&["attendance_detail".into()]).as_deref(),
            Some("Waiting for Class history to finish")
        );
        assert_eq!(
            waiting_for(&["marks".into()]).as_deref(),
            Some("Waiting for Marks to finish")
        );
        assert_eq!(
            waiting_for(&["marks".into(), "exams".into()]).as_deref(),
            Some("Waiting for other pages to finish")
        );
    }

    #[test]
    fn refresh_trigger_rules() {
        assert_eq!(
            refresh_trigger(
                Wake::Open,
                Seen {
                    ready: false,
                    running: true,
                    auto_refresh: false,
                    ..Seen::default()
                }
            ),
            Some("open")
        );
        assert_eq!(
            refresh_trigger(
                Wake::Open,
                Seen {
                    running: true,
                    auto_refresh: false,
                    stale: true,
                    ..Seen::default()
                }
            ),
            Some("rejoin")
        );
        assert_eq!(
            refresh_trigger(
                Wake::Open,
                Seen {
                    auto_refresh: false,
                    fetched: false,
                    stale: true,
                    ..Seen::default()
                }
            ),
            None
        );
        assert_eq!(
            refresh_trigger(
                Wake::Open,
                Seen {
                    fetched: false,
                    stale: true,
                    ..Seen::default()
                }
            ),
            Some("open")
        );
        let old = Seen {
            stale: true,
            ..Seen::default()
        };
        assert_eq!(refresh_trigger(Wake::Open, old), Some("stale"));
        assert_eq!(refresh_trigger(Wake::Open, Seen::default()), None);
        assert_eq!(refresh_trigger(Wake::Resume, old), Some("resume"));
        assert_eq!(refresh_trigger(Wake::Resume, Seen::default()), None);
        assert_eq!(
            refresh_trigger(
                Wake::Resume,
                Seen {
                    auto_refresh: false,
                    ..old
                }
            ),
            None
        );
    }

    #[test]
    fn waiting_ignores_blank_and_duplicate_pages() {
        assert_eq!(waiting_for(&["".into(), "  ".into()]), None);
        assert_eq!(
            waiting_for(&["marks".into(), "marks".into()]).as_deref(),
            Some("Waiting for Marks to finish")
        );
        // The same page under a different case is still one page.
        assert_eq!(
            waiting_for(&["marks".into(), " Marks ".into()]).as_deref(),
            Some("Waiting for Marks to finish")
        );
        // Control/bidi characters in an unknown id never reach the line.
        assert_eq!(
            waiting_for(&["evil\u{202e}\npage".into()]).as_deref(),
            Some("Waiting for Evilpage to finish")
        );
        assert_eq!(
            waiting_for(&["\u{202e}".into()]).as_deref(),
            Some("Waiting for other pages to finish")
        );
    }

    #[test]
    fn erp_bridge_pages_have_names_and_content() {
        // The eleven bridge pages that had parser payloads but no
        // domain record: each PageId name is its `erp-proto` spec
        // name (logs, flows and queue keys), the sync label matches
        // it, and PageContent carries the domain record unchanged.
        for (page, name, display) in [
            (PageId::Dashboard, "dashboard", "Dashboard"),
            (
                PageId::ExamRegistration,
                "exam_registration",
                "Exam registration",
            ),
            (PageId::AdmitCard, "admit_card", "Admit card"),
            (PageId::StudentDetail, "student_detail", "Student detail"),
            (
                PageId::CourseRegistered,
                "course_registered",
                "Registered courses",
            ),
            (PageId::OdRecords, "od_records", "OD records"),
            (PageId::Placement, "placement", "Placement"),
            (PageId::Assignments, "assignments", "Assignments"),
            (PageId::Mentor, "mentor", "Mentor"),
            (PageId::Feedback, "feedback", "Feedback"),
            (
                PageId::GrievanceHistory,
                "grievance_history",
                "Grievance history",
            ),
        ] {
            assert_eq!(page.name(), name);
            assert_eq!(page.sync_name(), name);
            assert_eq!(page.display_name(), display);
            assert_eq!(page_display_name(name), display);
            assert_eq!(page_id_name(page), name);
        }
        assert_eq!(
            waiting_for(&["admit_card".into()]).as_deref(),
            Some("Waiting for Admit card to finish")
        );

        let dashboard = ErpDashboard {
            institute: Vec::new(),
            attendance_overall_percent: None,
            assignments_count: None,
            announcements: Vec::new(),
            notifications: Vec::new(),
            today_timetable: Vec::new(),
            class_timetable: Vec::new(),
            attendance_by_subject: Vec::new(),
            exam_timetable: Vec::new(),
            placement: Vec::new(),
            holidays: Vec::new(),
            notices: Vec::new(),
            is_empty: true,
            fetched_at_unix: 0,
        };
        assert!(matches!(
            PageContent::Dashboard { data: dashboard },
            PageContent::Dashboard { .. }
        ));
        assert!(matches!(
            PageContent::ExamRegistration {
                data: ErpExamRegistration {
                    semester: None,
                    session: None,
                    rows: Vec::new(),
                    registered_count: 0,
                    fetched_at_unix: 0,
                }
            },
            PageContent::ExamRegistration { .. }
        ));
        assert!(matches!(
            PageContent::AdmitCard {
                data: ErpAdmitCard {
                    rows: Vec::new(),
                    download_available: false,
                    fetched_at_unix: 0,
                }
            },
            PageContent::AdmitCard { .. }
        ));
        assert!(matches!(
            PageContent::StudentDetail {
                data: ErpStudentDetail {
                    sections: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::StudentDetail { .. }
        ));
        assert!(matches!(
            PageContent::CourseRegistered {
                data: ErpCourseRegistered {
                    session: None,
                    semester: None,
                    courses: Vec::new(),
                    registration_slip_available: false,
                    total_credits: None,
                    audit_count: 0,
                    honor_count: 0,
                    backlog_count: 0,
                    fetched_at_unix: 0,
                }
            },
            PageContent::CourseRegistered { .. }
        ));
        assert!(matches!(
            PageContent::OdRecords {
                data: ErpOdRecords {
                    records: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::OdRecords { .. }
        ));
        assert!(matches!(
            PageContent::Placement {
                data: ErpPlacements {
                    drives: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::Placement { .. }
        ));
        assert!(matches!(
            PageContent::Assignments {
                data: ErpAssignments {
                    count: None,
                    fetched_at_unix: 0,
                }
            },
            PageContent::Assignments { .. }
        ));
        assert!(matches!(
            PageContent::Mentor {
                data: ErpMentor {
                    mentor_name: None,
                    sections: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::Mentor { .. }
        ));
        assert!(matches!(
            PageContent::Feedback {
                data: ErpFeedback {
                    rows: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::Feedback { .. }
        ));
        assert!(matches!(
            PageContent::GrievanceHistory {
                data: ErpGrievanceHistory {
                    history: Vec::new(),
                    fetched_at_unix: 0,
                }
            },
            PageContent::GrievanceHistory { .. }
        ));
    }

    #[test]
    fn erp_fees_and_notices_pages_have_names_and_content() {
        for (page, name, display) in [
            (PageId::Fees, "fees", "Fees"),
            (PageId::Notices, "notices", "Notices"),
        ] {
            assert_eq!(page.name(), name);
            assert_eq!(page.sync_name(), name);
            assert_eq!(page.display_name(), display);
            assert_eq!(page_display_name(name), display);
            assert_eq!(page_id_name(page), name);
        }
        assert_eq!(
            waiting_for(&["fees".into()]).as_deref(),
            Some("Waiting for Fees to finish")
        );
        // The content variants carry the domain records unchanged.
        let fees = ErpFees {
            kind: "Academic".into(),
            rows: Vec::new(),
            installments: Vec::new(),
            outstanding_paise: 0,
            is_cleared: true,
            next_due_date: None,
            fetched_at_unix: 0,
        };
        assert_eq!(
            PageContent::Fees { data: fees.clone() },
            PageContent::Fees { data: fees }
        );
        let notices = ErpNotices {
            notices: Vec::new(),
            fetched_at_unix: 0,
        };
        assert!(matches!(
            PageContent::Notices { data: notices },
            PageContent::Notices { .. }
        ));
        // Attendance rides the clean bridge record, not the legacy one.
        let attendance = ErpAttendance {
            semester: None,
            session: None,
            summary_total: 0,
            summary_present: 0,
            summary_absent: 0,
            summary_od: 0,
            summary_percent: None,
            summary_matches_courses: true,
            courses: Vec::new(),
            fetched_at_unix: 0,
        };
        assert_eq!(
            PageContent::Attendance {
                data: attendance.clone()
            },
            PageContent::Attendance { data: attendance }
        );
        // Class history rides the clean bridge record, not the
        // legacy analytics one; its PageId names are the queue/log
        // id, the sync label and the student-facing label.
        assert_eq!(PageId::AttendanceDetail.name(), "attendance_detail");
        assert_eq!(PageId::AttendanceDetail.sync_name(), "history");
        assert_eq!(PageId::AttendanceDetail.display_name(), "Class history");
        let detail = ErpAttendanceDetail {
            course_code: "23CS301".into(),
            course_name: None,
            entries: Vec::new(),
            present_count: 0,
            absent_count: 0,
            od_count: 0,
            other_count: 0,
            fetched_at_unix: 0,
        };
        assert_eq!(
            PageContent::AttendanceDetail {
                data: detail.clone()
            },
            PageContent::AttendanceDetail { data: detail }
        );
        // Timetable rides the clean bridge record, not the legacy one.
        let timetable = ErpTimetable {
            semester: None,
            session: None,
            slots: Vec::new(),
            fetched_at_unix: 0,
        };
        assert_eq!(
            PageContent::Timetable {
                data: timetable.clone()
            },
            PageContent::Timetable { data: timetable }
        );
        // Profile rides the clean bridge record, not the legacy one:
        // redacted subset only, no contact field exists to carry.
        let profile = ErpProfile {
            name: "Mock Student".into(),
            prn: None,
            programme: None,
            branch: None,
            semester: None,
            division: None,
            batch: None,
            display_subtitle: None,
            photo_pattern: None,
            fetched_at_unix: 0,
        };
        assert_eq!(
            PageContent::Profile {
                data: profile.clone()
            },
            PageContent::Profile { data: profile }
        );
    }
}
