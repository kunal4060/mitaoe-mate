//! A ERP page on a screen: the cache first, then a fetch when nothing is saved, the page was
//! not fetched yet this process (with Auto Refresh on) or its data is older than `PageMaxAge`,
//! on open or when the app comes back. Fetches run through the queue ([`super::Flight`]), so
//! they outlive the screen: one shown again while its fetch runs or waits joins it. A port of
//! Kotlin's `rememberPage` and `PageHandle`; the screen reads the data itself when `updated_at`
//! changes. Each change is logged as `ui.<id>`, in the same fields as before.

#[cfg(test)]
#[path = "tests/watch.rs"]
mod tests;

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};

use futures::FutureExt;
use futures::channel::oneshot;
use futures::future::{BoxFuture, Shared};
use page_client::spec;
use tracing::warn;

use mmate_domain::policy::page_state::{
    PageActivity, PageContent, PageData, PageEvent, PageId, PageSnapshot, PageStatus, Seen, Wake,
    next, refresh_trigger, waiting_for,
};

use erp_proto::term::TermKey;

use crate::erp_bridge::{
    ErpAttendance, ErpCourseRegistered, ErpExamSchedule, ErpHolidays, ErpInternalMarks,
    ErpPlacements, ErpProfile, ErpResults, ErpTimetable,
};

use super::PageFetcher;
use super::flight::{FlightError, RunOpts, RunResult};
use super::freshness::{flow_id, log};
use crate::Core;
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::problem::Problem;
use mmate_domain::policy::queue::{RunKey, RunSource};
use mmate_domain::policy::settings_rows::TunableKey;

/// One [`PageId`]'s spec and calls ([`row`]); its names are [`PageId::name`] and
/// [`PageId::sync_name`].
pub(crate) struct PageRow {
    /// The spec of a page that is one request with no arguments, with the item it has then.
    spec: Option<(&'static str, &'static str)>,
    /// The saved copy and decoded payload of the page with `item`, read in `flow` in one pass.
    cached: fn(&Core, String, String) -> Option<(PageData, PageContent)>,
    /// The page with `item` fetched (and saved) in `flow`, returning summary and decoded payload.
    fetch: FetchPageWithContent,
}

type FetchedSlot = Arc<Mutex<Option<(PageData, Option<PageContent>)>>>;

type FetchPageWithContent =
    fn(Arc<Core>, String, String) -> BoxFuture<'static, Result<(PageData, PageContent), CoreError>>;

/// A [`PageRow`]: its saved copy, its [`PageContent`] variant and its fetch (over the item `$i`),
/// and the [`PageData`] of what either gives (`$v`).
macro_rules! row {
    ($spec:expr, $variant:ident, |$c:ident, $f:ident, $i:ident|
     $cached:expr, $fetch:expr, |$v:ident| $data:expr) => {
        PageRow {
            spec: $spec,
            cached: |$c, $f, $i| {
                $cached.map(|$v| {
                    let summary = $data;
                    (summary, PageContent::$variant { data: $v })
                })
            },
            fetch: |$c, $f, $i| {
                async move {
                    let $v = $fetch.await?;
                    let summary = $data;
                    Ok((summary, PageContent::$variant { data: $v }))
                }
                .boxed()
            },
        }
    };
}

/// The page watch, sync and sweep read and fetch each page through here.
#[rustfmt::skip]
const ROWS: [PageRow; 16] = [
    row!(Some((spec::ATTENDANCE.name, "")), Attendance, |c, f, _i|
        c.cached_attendance(f), c.fetch_attendance(f), |v| data(v.updated_at, v.courses.len())),
    row!(None, AttendanceDetail, |c, f, i|
        c.cached_attendance_detail(f, i), c.fetch_attendance_detail(f, i),
        |v| data(v.updated_at, v.classes.len())),
    row!(Some((spec::TIMETABLE.name, "")), Timetable, |c, f, _i|
        c.cached_timetable(f), c.fetch_timetable(f), |v| data(v.updated_at, v.slots.len())),
    row!(Some((spec::ACADEMIC_CALENDAR.name, "")), Calendar, |c, f, i|
        c.cached_calendar(f, i), c.fetch_calendar(f, i), |v| data(v.updated_at, v.months.len())),
    row!(Some((spec::MARKS.name, "")), Marks, |c, f, i|
        c.cached_marks(f, i), c.fetch_marks(f, i), |v| data(v.updated_at, v.courses.len())),
    row!(Some((spec::EXAM_SCHEDULE.name, "")), Exams, |c, f, i|
        c.cached_exams(f, i), c.fetch_exams(f, i), |v| data(v.updated_at, exam_rows(&v))),
    row!(None, Grades, |c, f, i|
        c.cached_grades(f, i), c.fetch_grades(f, i), |v| data(v.updated_at, v.courses.len())),
    row!(Some((spec::GRADE_HISTORY.name, "")), GradeHistory, |c, f, _i|
        c.cached_grade_history(f), c.fetch_grade_history(f), |v| PageData {
            updated_at: v.updated_at,
            count: Some(v.course_count),
        }),
    row!(Some((spec::PROFILE.name, "")), Profile, |c, f, _i|
        c.cached_profile(f), c.fetch_profile(f), |v| data(v.updated_at, v.details.len())),
    row!(Some((spec::GENERAL_OUTING.name, "general")), GeneralOuting, |c, f, _i|
        c.cached_general_outing(f), c.fetch_general_outing(f),
        |v| data(v.updated_at, v.requests.len())),
    row!(Some((spec::WEEKEND_OUTING.name, "weekend")), WeekendOuting, |c, f, _i|
        c.cached_weekend_outing(f), c.fetch_weekend_outing(f),
        |v| data(v.updated_at, v.requests.len())),
    row!(None, Biometric, |c, f, i|
        day(&i).ok().and_then(|day| c.cached_biometric(f, day)), c.fetch_biometric(f, day(&i)?),
        |v| data(v.updated_at, v.punches.len())),
    row!(Some((spec::COURSE_PAGE_COURSES.name, "")), CoursePage, |c, f, _i|
        c.cached_course_page(f), c.fetch_course_page(f), |v| data(v.updated_at, v.groups.len())),
    row!(Some((spec::VACATION_OUTING.name, "vacation")), VacationOuting, |c, f, _i|
        c.cached_vacation_outing(f), c.fetch_vacation_outing(f),
        |v| data(v.updated_at, v.requests.len())),
    // MITAOE ERP pages: cached from the bridge cache envelopes
    // (`erp_bridge::cache_io`); no legacy spec name, so `of_spec`
    // never resolves them through the legacy page set. Fetch refuses
    // honestly until the Phase F session transport lands (the demo
    // account answers from its seeded envelope). Fees read-only.
    row!(None, Fees, |c, f, _i|
        c.cached_fees(f), c.fetch_fees(f),
        |v| data(unix_i64(v.fetched_at_unix), v.rows.len())),
    row!(None, Notices, |c, f, _i|
        c.cached_notices(f), c.fetch_notices(f),
        |v| data(unix_i64(v.fetched_at_unix), v.notices.len())),
];

/// Envelope fetch time as the watch's `updated_at`: clamped, never
/// wrapping a corrupt far-future stamp into a negative age.
fn unix_i64(unix: u64) -> i64 {
    i64::try_from(unix).unwrap_or(i64::MAX)
}

// ---------------------------------------------------------------------------
// MITAOE ERP bridge pages beyond fees/notices: the same watch-row
// pattern (bridge-envelope cache read + honest fetch refusal, demo
// answers only from its seeded demo-namespace envelope), dispatched
// by [`ErpBridgePage`] until the FFI increment gives these pages
// `PageId`/`PageContent` variants in `mmate-domain` — attendance /
// timetable / marks / exams / profile ids still carry the legacy
// records there, and results / holidays / placements /
// course-registered have no id yet, so no legacy row above is
// repointed at bridge data it cannot type. When the domain variants
// land, each becomes one `row!` entry delegating here; nothing in
// the cache/fetch behaviour changes. Term-scoped pages take the
// caller's term explicitly (session discovery owns the current
// term; without one they read as absent, never another term's
// envelope). No payment surface exists on any of these pages.
// ---------------------------------------------------------------------------

/// One MITAOE ERP bridge page with a watch row, fees/notices aside
/// (those already ride [`PageId::Fees`]/[`PageId::Notices`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
pub(crate) enum ErpBridgePage {
    Attendance,
    Timetable,
    InternalMarks,
    Results,
    ExamSchedule,
    Holidays,
    Placements,
    CourseRegistered,
    Profile,
}

#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
impl ErpBridgePage {
    /// Every bridge page with a row, in row order.
    pub(crate) const ALL: [Self; 9] = [
        Self::Attendance,
        Self::Timetable,
        Self::InternalMarks,
        Self::Results,
        Self::ExamSchedule,
        Self::Holidays,
        Self::Placements,
        Self::CourseRegistered,
        Self::Profile,
    ];

    /// The page's `erp-proto` spec name (`internal_marks`, …): logs,
    /// flows and the transport-pending refusal all name it this way.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Attendance => "attendance",
            Self::Timetable => "timetable",
            Self::InternalMarks => "internal_marks",
            Self::Results => "results",
            Self::ExamSchedule => "exam_schedule",
            Self::Holidays => "holidays",
            Self::Placements => "placement",
            Self::CourseRegistered => "course_registered",
            Self::Profile => "profile",
        }
    }

    /// Whether the page's envelope is filed under a term (mirrors
    /// the spec's `term_scoped`; pinned against the specs in tests).
    pub(crate) fn term_scoped(self) -> bool {
        match self {
            Self::Attendance
            | Self::Timetable
            | Self::InternalMarks
            | Self::Results
            | Self::ExamSchedule
            | Self::CourseRegistered => true,
            Self::Holidays | Self::Placements | Self::Profile => false,
        }
    }
}

/// Decoded payload of a bridge page, matching [`ErpBridgePage`] —
/// the shape `PageContent` gains per page in the FFI increment.
#[derive(Debug, Clone, PartialEq)]
#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
pub(crate) enum ErpBridgeContent {
    Attendance { data: ErpAttendance },
    Timetable { data: ErpTimetable },
    InternalMarks { data: ErpInternalMarks },
    Results { data: ErpResults },
    ExamSchedule { data: ErpExamSchedule },
    Holidays { data: ErpHolidays },
    Placements { data: ErpPlacements },
    CourseRegistered { data: ErpCourseRegistered },
    Profile { data: ErpProfile },
}

/// One [`ErpBridgePage`]'s saved copy and fetch, as [`PageRow`] but
/// term-aware and bridge-typed.
#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
type ErpBridgeCached = fn(&Core, String, Option<&TermKey>) -> Option<(PageData, ErpBridgeContent)>;
type ErpBridgeFetch = fn(
    Arc<Core>,
    String,
    Option<TermKey>,
) -> BoxFuture<'static, Result<(PageData, ErpBridgeContent), CoreError>>;

struct ErpBridgeRow {
    cached: ErpBridgeCached,
    fetch: ErpBridgeFetch,
}

/// An [`ErpBridgeRow`]: its `Core` cached/fetch pair, its content
/// variant, and the row count of what either gives (`$v`).
macro_rules! erp_row {
    ($variant:ident, $cached:ident, $fetch:ident, |$v:ident| $count:expr) => {
        ErpBridgeRow {
            cached: |c, f, t| {
                c.$cached(f, t).map(|$v| {
                    let summary = data(unix_i64($v.fetched_at_unix), $count);
                    (summary, ErpBridgeContent::$variant { data: $v })
                })
            },
            fetch: |c, f, t| {
                async move {
                    let $v = c.$fetch(f, t.as_ref()).await?;
                    let summary = data(unix_i64($v.fetched_at_unix), $count);
                    Ok((summary, ErpBridgeContent::$variant { data: $v }))
                }
                .boxed()
            },
        }
    };
}

#[rustfmt::skip]
const ERP_ROWS: [ErpBridgeRow; 9] = [
    erp_row!(Attendance, cached_erp_attendance, fetch_erp_attendance, |v| v.courses.len()),
    erp_row!(Timetable, cached_erp_timetable, fetch_erp_timetable, |v| v.slots.len()),
    erp_row!(InternalMarks, cached_erp_internal_marks, fetch_erp_internal_marks, |v| v.courses.len()),
    // Real Result Details rows are the per-semester summaries; the
    // legacy/mock course rows count only when no summary exists.
    erp_row!(Results, cached_erp_results, fetch_erp_results,
        |v| if v.summaries.is_empty() { v.courses.len() } else { v.summaries.len() }),
    erp_row!(ExamSchedule, cached_erp_exam_schedule, fetch_erp_exam_schedule, |v| v.exams.len()),
    erp_row!(Holidays, cached_erp_holidays, fetch_erp_holidays, |v| v.holidays.len()),
    erp_row!(Placements, cached_erp_placements, fetch_erp_placements, |v| v.drives.len()),
    erp_row!(CourseRegistered, cached_erp_course_registered, fetch_erp_course_registered,
        |v| v.courses.len()),
    // One profile record is the page's single row.
    erp_row!(Profile, cached_erp_profile, fetch_erp_profile, |_v| 1),
];

fn erp_row(page: ErpBridgePage) -> &'static ErpBridgeRow {
    let [
        attendance,
        timetable,
        internal_marks,
        results,
        exam_schedule,
        holidays,
        placements,
        course_registered,
        profile,
    ] = &ERP_ROWS;
    match page {
        ErpBridgePage::Attendance => attendance,
        ErpBridgePage::Timetable => timetable,
        ErpBridgePage::InternalMarks => internal_marks,
        ErpBridgePage::Results => results,
        ErpBridgePage::ExamSchedule => exam_schedule,
        ErpBridgePage::Holidays => holidays,
        ErpBridgePage::Placements => placements,
        ErpBridgePage::CourseRegistered => course_registered,
        ErpBridgePage::Profile => profile,
    }
}

/// The saved copy and decoded payload of bridge `page` for `term`
/// (ignored by global pages; a term-scoped page without one reads
/// as absent), identity-gated by the cache layer: a real account
/// never reads the demo mirror, the demo account never the real
/// cache, signed out / demo preview read neither.
#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
pub(crate) fn cached_erp_page(
    page: ErpBridgePage,
    core: &Core,
    flow: &str,
    term: Option<&TermKey>,
) -> Option<(PageData, ErpBridgeContent)> {
    (erp_row(page).cached)(core, flow.to_owned(), term)
}

/// Bridge `page` fetched for `term`: the demo account answers from
/// its seeded demo-namespace envelope (unavailable when unseeded);
/// a real account refuses honestly until the session transport
/// lands — never mock data, never a legacy-shaped stand-in.
#[allow(
    dead_code,
    reason = "domain PageId/PageContent variants land with the FFI increment; dispatch is tested here"
)]
pub(crate) fn fetch_erp_page(
    page: ErpBridgePage,
    core: Arc<Core>,
    flow: String,
    term: Option<TermKey>,
) -> BoxFuture<'static, Result<(PageData, ErpBridgeContent), CoreError>> {
    (erp_row(page).fetch)(core, flow, term)
}

/// Every [`PageId`] without payload fields (for [`of_spec`] lookup).
const STATIC_PAGES: [PageId; 16] = [
    PageId::Attendance,
    PageId::AttendanceDetail,
    PageId::Timetable,
    PageId::Calendar,
    PageId::Marks,
    PageId::Exams,
    PageId::Grades,
    PageId::GradeHistory,
    PageId::Profile,
    PageId::GeneralOuting,
    PageId::WeekendOuting,
    PageId::Biometric,
    PageId::CoursePage,
    PageId::VacationOuting,
    PageId::Fees,
    PageId::Notices,
];

/// A biometric page's item: its day.
fn day(item: &str) -> Result<i32, CoreError> {
    item.parse().map_err(|_| CoreError::Other {
        reason: format!("not a day: {item}"),
    })
}

fn row(page: &PageId) -> Option<&'static PageRow> {
    Some(match page {
        PageId::Attendance => &ROWS[0],
        PageId::AttendanceDetail => &ROWS[1],
        PageId::Timetable => &ROWS[2],
        PageId::Calendar => &ROWS[3],
        PageId::Marks => &ROWS[4],
        PageId::Exams => &ROWS[5],
        PageId::Grades => &ROWS[6],
        PageId::GradeHistory => &ROWS[7],
        PageId::Profile => &ROWS[8],
        PageId::GeneralOuting => &ROWS[9],
        PageId::WeekendOuting => &ROWS[10],
        PageId::Biometric => &ROWS[11],
        PageId::CoursePage => &ROWS[12],
        PageId::VacationOuting => &ROWS[13],
        PageId::CoursePageCourse { .. } => return None,
        // MITAOE ERP pages: bridge-envelope cache rows (see ROWS).
        PageId::Fees => &ROWS[14],
        PageId::Notices => &ROWS[15],
    })
}

/// The page (and its item) that is one request of spec `name` with no arguments.
pub(crate) fn of_spec(name: &str) -> Option<(PageId, &'static str)> {
    STATIC_PAGES.into_iter().find_map(|page| {
        row(&page)?
            .spec
            .filter(|(spec, _)| *spec == name)
            .map(|(_, item)| (page, item))
    })
}

/// The saved copy and decoded payload of `page` with `item` in a single read + analytics pass.
pub(crate) fn cached_with_content(
    page: &PageId,
    core: &Core,
    flow: &str,
    item: &str,
) -> Option<(PageData, PageContent)> {
    if let PageId::CoursePageCourse {
        course_id,
        class_id,
        insights,
    } = page
    {
        return core
            .cached_course_view(
                flow.to_owned(),
                course_id.clone(),
                class_id.clone(),
                *insights,
            )
            .map(|v| {
                let summary = data(v.updated_at, view_rows(&v));
                (summary, PageContent::CourseView { data: v })
            });
    }
    let row = row(page)?;
    (row.cached)(core, flow.to_owned(), item.to_owned())
}

/// The saved copy of `page` with `item`; None when there is none or it doesn't read.
pub(crate) fn cached(page: &PageId, core: &Core, flow: &str, item: &str) -> Option<PageData> {
    cached_with_content(page, core, flow, item).map(|(data, _)| data)
}

/// The decoded saved payload of `page` with `item`; None when there is none or it doesn't read.
pub(crate) fn cached_content(
    page: &PageId,
    core: &Core,
    flow: &str,
    item: &str,
) -> Option<PageContent> {
    cached_with_content(page, core, flow, item).map(|(_, content)| content)
}

/// `page` with `item` fetched and saved in `flow`, returning both summary and decoded payload.
pub(crate) fn fetch_with_content(
    page: PageId,
    core: Arc<Core>,
    flow: String,
    item: String,
) -> BoxFuture<'static, Result<(PageData, PageContent), CoreError>> {
    if let PageId::CoursePageCourse {
        course_id,
        class_id,
        insights,
    } = page
    {
        return async move {
            let v = core
                .fetch_course_view(flow, course_id, class_id, insights)
                .await?;
            let summary = data(v.updated_at, view_rows(&v));
            Ok((summary, PageContent::CourseView { data: v }))
        }
        .boxed();
    }
    let Some(row) = row(&page) else {
        return futures::future::ready(Err(CoreError::Other {
            reason: format!("page not wired yet: {}", page.name()),
        }))
        .boxed();
    };
    (row.fetch)(core, flow, item)
}

/// `page` with `item` fetched and saved in `flow`.
pub(crate) fn fetch(
    page: PageId,
    core: Arc<Core>,
    flow: String,
    item: String,
) -> BoxFuture<'static, Result<PageData, CoreError>> {
    fetch_with_content(page, core, flow, item)
        .map(|res| res.map(|(data, _)| data))
        .boxed()
}

/// Hears a watched page's snapshots; Kotlin implements it. Called on the core's threads, in
/// order, and never after [`PageWatch::stop`].
pub trait PageListener: Send + Sync {
    fn on_snapshot(&self, snapshot: PageSnapshot);
}

fn rows(count: usize) -> Option<i32> {
    i32::try_from(count).ok()
}

fn data(updated_at: i64, count: usize) -> PageData {
    PageData {
        updated_at,
        count: rows(count),
    }
}

fn view_rows(view: &erp_analytics::course_page::CourseView) -> usize {
    view.plan
        .as_ref()
        .map_or(view.sections.len(), |plan| plan.lectures.len())
}

fn exam_rows(exams: &erp_analytics::exams::Exams) -> usize {
    exams.groups.iter().map(|group| group.papers.len()).sum()
}

/// The `ui.<id>` line's fields for `status` after `what`, as Kotlin's `PageHandle.log` wrote
/// them: `state`, `kind`, `ms` since open, `count` and `age_s` when ready, `problem` when one
/// shows, then `extra`.
fn line_fields(
    what: &str,
    status: &PageStatus,
    ms: i64,
    now_s: i64,
    extra: &[(&'static str, String)],
) -> Vec<(&'static str, String)> {
    let mut fields = vec![("state", what.to_owned())];
    let (kind, problem) = match status {
        PageStatus::Loading { .. } => ("Loading", None),
        PageStatus::Ready { activity, .. } => (
            "Ready",
            match activity {
                PageActivity::Stale { problem } => Some(problem),
                _ => None,
            },
        ),
        PageStatus::Failed { problem } => ("Failed", Some(problem)),
    };
    fields.push(("kind", kind.into()));
    fields.push(("ms", ms.to_string()));
    if let PageStatus::Ready {
        updated_at, count, ..
    } = status
    {
        if let Some(count) = count {
            fields.push(("count", count.to_string()));
        }
        fields.push(("age_s", now_s.saturating_sub(*updated_at).to_string()));
    }
    if let Some(problem) = problem {
        fields.push(("problem", format!("{:?}", problem.kind)));
    }
    fields.extend(extra.iter().cloned());
    fields
}

/// The `updated_at` of the copy an event carries, if it carries one.
fn event_updated_at(event: &PageEvent) -> Option<i64> {
    match event {
        PageEvent::CacheLoaded { data, .. }
        | PageEvent::CacheReloaded { data, .. }
        | PageEvent::FetchSucceeded { data, .. } => Some(data.updated_at),
        _ => None,
    }
}

/// Upper bound on queued snapshots per watch so a stalled listener cannot grow memory unboundedly.
const MAX_PENDING_SNAPSHOTS: usize = 64;

struct QueuedSnapshot {
    seq: u64,
    snapshot: PageSnapshot,
}

struct Watching {
    generation: u64,
    ticket_id: u64,
    user: bool,
}

/// Who may apply a run's terminal event: its driver, or the takeover task of
/// a driver dropped before the run ended (`ticket_id` of the orphaned run).
#[derive(Clone, Copy)]
enum Claim {
    Driver(u64),
    Orphan(u64),
}

struct WatchState {
    status: PageStatus,
    /// Last `(semester, updated_at)` whose [`PageContent`] was delivered to the listener.
    delivered: Option<(Option<String>, i64)>,
    /// Monotonic sequence number for snapshots enqueued for ordered delivery.
    seq: u64,
    /// Snapshots waiting for the single delivery task, in strict transition order.
    pending: VecDeque<QueuedSnapshot>,
    /// Monotonic generation stamped on each new driver so a superseded driver cannot clobber a
    /// newer driver's status after returning from an unlocked cache read.
    watching_gen: u64,
    /// While this watch is driving status events for an active [`Flight`] run.
    watching_flow: Option<Watching>,
    /// `(ticket_id, user)` of a driver dropped before its run ended: a takeover
    /// task (spawned by [`WatchingGuard`]) claims it to apply the terminal
    /// event, unless a newer driver supersedes it first.
    orphaned: Option<(u64, bool)>,
    tasks: Vec<async_executor::Task<()>>,
    shown: bool,
    closed: bool,
    /// Thread inside `on_snapshot` now, so `stop` can wait it out (unless it is the
    /// listener itself stopping the watch).
    delivering: Option<std::thread::ThreadId>,
    /// Dropped on [`PageWatch::stop`] to wake any in-flight `fetch_in` / `note_waiting`.
    close_tx: Option<async_channel::Sender<()>>,
}

impl WatchState {
    fn assert_invariants(&self) {
        if self.closed {
            debug_assert!(
                self.pending.is_empty(),
                "closed PageWatch must not retain pending snapshots"
            );
            debug_assert!(
                self.watching_flow.is_none(),
                "closed PageWatch must not watch a flow"
            );
        }
        if matches!(
            self.status,
            PageStatus::Loading { .. } | PageStatus::Failed { .. }
        ) {
            debug_assert!(
                self.delivered.is_none(),
                "non-Ready PageWatch must not retain a delivered content version"
            );
        }
    }
}

/// One screen's page ([`Core::page_watch`]).
pub struct PageWatch {
    fetcher: Arc<dyn PageFetcher>,
    page: PageId,
    item: String,
    /// The page, its item and the semester: fetches with the same key are one.
    key: RunKey,
    listener: Arc<dyn PageListener>,
    opened_ms: i64,
    /// Short-lived state lock; never held across disk I/O, analytics, or JNI callbacks.
    state: Mutex<WatchState>,
    /// Serialises shown transitions with their queue dispatch (and with `stop`'s
    /// un-show), so a show and a hide racing on two threads cannot reach the queue
    /// in the opposite order and leave the page shown for good.
    shown_lock: Mutex<()>,
    /// Signalled when a delivery finishes, for `stop` waiting on it.
    delivered: Condvar,
    /// Coalescing capacity-1 wake channel for the single ordered delivery task.
    deliver_tx: async_channel::Sender<()>,
    /// Closed when [`PageWatch::stop`] drops `close_tx`.
    closed_rx: async_channel::Receiver<()>,
    /// Ends when the open sequence did (the cache, the just-fetched check, the open fetch).
    #[cfg_attr(not(test), expect(dead_code, reason = "tests wait on it"))]
    opened: Shared<BoxFuture<'static, ()>>,
}

impl Core {
    /// Watches `page` (with `item`, see [`PageId`]) for a screen: reads the cache now in
    /// `flow` (`<id>.open`), then fetches as the open rules say and follows the app coming
    /// back. Stop it when the screen goes.
    pub fn page_watch(
        self: Arc<Self>,
        flow: String,
        page: PageId,
        item: String,
        listener: Arc<dyn PageListener>,
    ) -> Arc<PageWatch> {
        let fetcher: Arc<dyn PageFetcher> = self;
        PageWatch::open(fetcher, &flow, page, &item, listener)
    }
}

impl Core {
    /// The typed fetch queue key for `page` (and `item`) under the picked semester.
    pub(crate) fn run_key(&self, page: PageId, item: impl Into<String>) -> RunKey {
        RunKey::Page {
            page,
            item: item.into(),
            semester: self.selected_semester(),
        }
    }
}

impl PageWatch {
    /// Fetches fresh data in `flow` (`<id>.refresh`); `trigger` says why (`pull`, `button`,
    /// `retry`, ...); `user` false for automatic ones (their failure doesn't toast by default).
    /// A refresh while one runs joins it. Err only for a fetch that failed (the status shows
    /// it); a dropped or cancelled one is Ok.
    pub async fn refresh(
        self: Arc<Self>,
        flow: String,
        trigger: String,
        user: bool,
    ) -> Result<(), CoreError> {
        self.fetch_in(&flow, &trigger, user).await
    }

    /// Re-reads the saved copy without fetching (e.g. a background fetch landed newer data).
    pub fn reload_cache(&self, flow: String) {
        if self.lock().closed {
            return;
        }
        let semester = self.fetcher.selected_semester();
        let Some((data, content)) = self
            .fetcher
            .cached_page_with_content(&self.page, &self.item, &flow)
        else {
            return;
        };
        let changed = {
            let mut state = self.lock();
            if state.closed {
                return;
            }
            let data_at = data.updated_at;
            let status = next(
                state.status.clone(),
                PageEvent::CacheReloaded {
                    data,
                    flow: flow.clone(),
                },
            );
            // Same status, but this version's content never reached the listener
            // (a joined fetch whose cache read missed): deliver it now, or the
            // screen stays Ready with nothing to draw until the next version.
            // Only when the reloaded copy is the shown version, though: an
            // older copy (or another semester's, after a switch) must not be
            // attached to the newer status just because the semester tag moved.
            let undelivered = content.is_some()
                && matches!(
                    &status,
                    PageStatus::Ready { updated_at, .. }
                        if *updated_at == data_at
                            && state.delivered.as_ref()
                                != Some(&(semester.clone(), *updated_at))
                );
            if status != state.status || undelivered {
                state.status = status.clone();
                self.enqueue(&mut state, status.clone(), semester, content, Some(data_at));
                Some(status)
            } else {
                None
            }
        };
        if let Some(status) = changed {
            self.write_line("reloaded", &flow, &status, &[]);
        }
    }

    /// The screen shows the page (`on`) or not: its waiting fetch moves up or down.
    pub fn shown(&self, on: bool) {
        let _serial = self
            .shown_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        {
            let mut state = self.lock();
            if state.closed || state.shown == on {
                return;
            }
            state.shown = on;
        }
        self.fetcher.schedule().flight.shown(self.page.name(), on);
    }

    /// The screen went: nothing more is told, and its fetch runs on in the queue alone. (Named
    /// `stop` rather than `close` to avoid clashing with host-language `AutoCloseable.close`.)
    pub fn stop(&self) {
        let (tasks, close_tx) = {
            let mut state = self.lock();
            if state.closed {
                // A second stopper still waits out a delivery in flight: no
                // listener call may outlive any `stop` return (unless it is
                // the listener itself stopping its own watch).
                let me = std::thread::current().id();
                while state.delivering.is_some_and(|thread| thread != me) {
                    state = self
                        .delivered
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                return;
            }
            state.closed = true;
            state.watching_flow = None;
            state.orphaned = None;
            state.pending.clear();
            state.assert_invariants();
            // No listener call after stop returns: wait out one already in flight,
            // unless this is that listener stopping its own watch.
            let me = std::thread::current().id();
            while state.delivering.is_some_and(|thread| thread != me) {
                state = self
                    .delivered
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner);
            }
            (std::mem::take(&mut state.tasks), state.close_tx.take())
        };
        self.deliver_tx.close();
        drop(close_tx);
        // Under `shown_lock`, reading `shown` only once any racing show/hide has
        // dispatched: its queue update must land before this un-show, never after.
        let _serial = self
            .shown_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.lock().shown {
            self.fetcher
                .schedule()
                .flight
                .shown(self.page.name(), false);
        }
        drop(tasks);
    }

    /// The queue key: `<id>/<item>/<semester>`.
    pub fn key(&self) -> String {
        self.key.to_string()
    }

    /// Test-only: current [`PageStatus`] of this watch.
    #[cfg(test)]
    pub(crate) fn status(&self) -> PageStatus {
        self.lock().status.clone()
    }

    /// Test-only: whether a driver still owns the status.
    #[cfg(test)]
    pub(crate) fn watching(&self) -> bool {
        self.lock().watching_flow.is_some()
    }

    /// Test-only: number of snapshots currently queued for delivery.
    #[cfg(test)]
    #[cfg(all(test, feature = "remote-server"))]
    pub(crate) fn pending_len(&self) -> usize {
        self.lock().pending.len()
    }

    /// Test-only: resolves once the watch's initial open sequence completes.
    #[cfg(test)]
    pub(crate) fn wait_opened(&self) -> Shared<BoxFuture<'static, ()>> {
        self.opened.clone()
    }
}

impl PageWatch {
    pub(crate) fn open(
        fetcher: Arc<dyn PageFetcher>,
        flow: &str,
        page: PageId,
        item: &str,
        listener: Arc<dyn PageListener>,
    ) -> Arc<Self> {
        let key = fetcher.run_key(page.clone(), item);
        let (done, opened) = oneshot::channel::<()>();
        let (close_tx, closed_rx) = async_channel::bounded(1);
        let (deliver_tx, deliver_rx) = async_channel::bounded(1);
        let watch = Arc::new(Self {
            opened_ms: fetcher.schedule().runtime.clock().now_ms(),
            fetcher,
            page,
            item: item.to_owned(),
            key,
            listener,
            state: Mutex::new(WatchState {
                status: PageStatus::Loading { waiting: None },
                delivered: None,
                seq: 0,
                pending: VecDeque::new(),
                watching_gen: 0,
                watching_flow: None,
                orphaned: None,
                tasks: Vec::new(),
                shown: false,
                closed: false,
                delivering: None,
                close_tx: Some(close_tx),
            }),
            shown_lock: Mutex::new(()),
            delivered: Condvar::new(),
            deliver_tx,
            closed_rx,
            opened: opened.map(|_| ()).boxed().shared(),
        });
        watch.read_cache(flow);
        let deliver_weak = Arc::downgrade(&watch);
        let deliver_task = watch.fetcher.schedule().runtime.spawn(flow, async move {
            let mut last_seq = 0u64;
            while deliver_rx.recv().await.is_ok() {
                loop {
                    let Some(watch) = deliver_weak.upgrade() else {
                        return;
                    };
                    let next_item = {
                        let mut state = watch.lock();
                        if state.closed {
                            return;
                        }
                        let item = state.pending.pop_front();
                        if item.is_some() {
                            state.delivering = Some(std::thread::current().id());
                        }
                        item
                    };
                    let Some(QueuedSnapshot { seq, snapshot }) = next_item else {
                        break;
                    };
                    debug_assert!(
                        seq > last_seq,
                        "PageWatch delivered snapshot out of order: seq={seq}, last={last_seq}"
                    );
                    last_seq = seq;
                    // `stop` may have landed while this snapshot was being
                    // taken: no delivery starts after it. Clear `delivering`
                    // and wake it first: `stop` waits on that flag, so
                    // returning with it still set would deadlock it forever.
                    let closed = {
                        let mut state = watch.lock();
                        if state.closed {
                            state.delivering = None;
                        }
                        state.closed
                    };
                    if closed {
                        watch.delivered.notify_all();
                        return;
                    }
                    if catch_unwind(AssertUnwindSafe(|| watch.listener.on_snapshot(snapshot)))
                        .is_err()
                    {
                        warn!(page = watch.page.name(), "page listener failed");
                    }
                    {
                        let mut state = watch.lock();
                        state.delivering = None;
                    }
                    watch.delivered.notify_all();
                }
            }
        });
        let weak = Arc::downgrade(&watch);
        let resumed = watch.fetcher.resumed();
        let open_task = watch.fetcher.schedule().runtime.spawn(flow, async move {
            if let Some(watch) = weak.upgrade() {
                watch.on_open().await;
            }
            #[expect(
                clippy::let_underscore_must_use,
                reason = "only tests wait for the open sequence"
            )]
            let _ = done.send(());
            while resumed.recv().await.is_ok() {
                let Some(watch) = weak.upgrade() else { break };
                watch.on_resume().await;
            }
        });
        {
            let mut state = watch.lock();
            if !state.closed {
                state.tasks.push(deliver_task);
                state.tasks.push(open_task);
            }
        }
        watch
    }

    fn lock(&self) -> MutexGuard<'_, WatchState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now_ms(&self) -> i64 {
        self.fetcher.schedule().runtime.clock().now_ms()
    }

    fn is_ready(&self) -> bool {
        matches!(self.lock().status, PageStatus::Ready { .. })
    }

    /// Staleness window in seconds for this watched page: slow-changing pages (timetable,
    /// calendar, grades, grade history, profile, course list) stay fresh for at least
    /// `CalendarMaxAge` (24 h default), while dynamic pages use `PageMaxAge` (6 h default).
    fn max_age_s(&self) -> i64 {
        let settings = self.fetcher.settings();
        let page_s = i64::from(settings.tunable(TunableKey::PageMaxAge)) * 3600;
        let slow = matches!(
            self.page,
            PageId::Timetable
                | PageId::Calendar
                | PageId::Grades
                | PageId::GradeHistory
                | PageId::Profile
                | PageId::CoursePage
        );
        if slow {
            let cal_s = i64::from(settings.tunable(TunableKey::CalendarMaxAge)) * 3600;
            page_s.max(cal_s)
        } else {
            page_s
        }
    }

    /// Ready data older than [`Self::max_age_s`] is fetched again on open and on return.
    fn is_stale(&self) -> bool {
        let max_s = self.max_age_s();
        let now_s = self.now_ms() / 1000;
        // Far-future copies (clock set back) count as stale too, else they never refresh.
        matches!(self.lock().status, PageStatus::Ready { updated_at, .. }
            if now_s.saturating_sub(updated_at) > max_s
                || updated_at.saturating_sub(now_s) > max_s)
    }

    /// Cached `updated_at` (unix seconds) when this watch is Ready.
    fn ready_updated_at(&self) -> Option<i64> {
        match self.lock().status {
            PageStatus::Ready { updated_at, .. } => Some(updated_at),
            _ => None,
        }
    }

    /// Shows the cached copy, before any fetch.
    fn read_cache(&self, flow: &str) {
        let semester = self.fetcher.selected_semester();
        match self
            .fetcher
            .cached_page_with_content(&self.page, &self.item, flow)
        {
            Some((data, content)) => self.on_with_content(
                PageEvent::CacheLoaded {
                    data,
                    flow: flow.into(),
                },
                "cached",
                flow,
                &[],
                semester,
                content,
            ),
            None => self.log("no_cache", flow, &[]),
        }
    }

    /// The open fetch: a fetch that finished while the screen was away—or a fresh on-disk
    /// cached copy still within this page's max age after a cold process restart—counts as
    /// already fetched, avoiding redundant ERP hits on Android process kills.
    async fn on_open(self: &Arc<Self>) {
        let schedule = self.fetcher.schedule();
        let settings = self.fetcher.settings();
        let ready = self.is_ready();
        let just_ms = i64::from(settings.tunable(TunableKey::JustFetched)) * 60_000;
        let fresh_on_disk = self.ready_updated_at().is_some_and(|updated_at| {
            let now_s = self.now_ms() / 1000;
            let age = now_s.saturating_sub(updated_at);
            updated_at > 0 && age >= 0 && age <= self.max_age_s()
        });
        if !schedule.fetched(&self.key)
            && ready
            && (schedule.flight.succeeded_within(&self.key, just_ms) || fresh_on_disk)
        {
            schedule.mark_fetched(&self.key);
        }
        let seen = Seen {
            ready,
            running: ready && schedule.flight.is_running(&self.key),
            auto_refresh: settings.auto_refresh,
            fetched: schedule.fetched(&self.key),
            stale: self.is_stale(),
        };
        if let Some(trigger) = refresh_trigger(Wake::Open, seen) {
            self.refresh_flow(trigger).await;
            let fresh = matches!(
                self.lock().status,
                PageStatus::Ready { ref activity, .. } if !matches!(activity, PageActivity::Stale { .. })
            );
            if fresh {
                schedule.mark_fetched(&self.key);
            }
        }
    }

    /// Back in the app after a while: old data is fetched again.
    async fn on_resume(self: &Arc<Self>) {
        let seen = Seen {
            auto_refresh: self.fetcher.settings().auto_refresh,
            stale: self.is_stale(),
            ..Seen::default()
        };
        if let Some(trigger) = refresh_trigger(Wake::Resume, seen) {
            self.refresh_flow(trigger).await;
        }
    }

    /// An automatic refresh in a new `<id>.refresh` flow, logged as Kotlin's `flow()` does.
    async fn refresh_flow(self: &Arc<Self>, trigger: &str) {
        let name = format!("{}.refresh", self.page.name());
        let flow = flow_id();
        let started = self.now_ms();
        let step = |ev: &str| vec![("step", name.clone()), ("ev", ev.to_owned())];
        log(
            "info",
            "flow",
            &flow,
            &format!("{name} start"),
            step("start"),
        );
        // A watch stopped meanwhile drops this future: say so, as Kotlin's `flow()` does.
        let cancelled = Cancelled {
            watch: self,
            flow: &flow,
            name: &name,
            started,
            armed: true,
        };
        let result = self.fetch_in(&flow, trigger, false).await;
        cancelled.disarm();
        let ms = self.now_ms().saturating_sub(started).max(0).to_string();
        match result {
            Ok(()) => {
                let mut fields = step("done");
                fields.extend([("ms", ms), ("outcome", "ok".into())]);
                log("info", "flow", &flow, &format!("{name} done"), fields);
            }
            Err(error) => {
                let mut fields = step("failed");
                fields.extend([("ms", ms), ("outcome", error.kind().into())]);
                let msg = format!("{name} failed: {}", error.kind());
                log("warn", "flow", &flow, &msg, fields);
            }
        }
    }

    /// One fetch at a time via [`super::Flight`]: joins an active run (started by this
    /// watch, another watch, sweep, or sync), promoting it when `user` is true; its failure, if any.
    async fn fetch_in(
        self: &Arc<Self>,
        flow: &str,
        trigger: &str,
        user: bool,
    ) -> Result<(), CoreError> {
        let got: FetchedSlot = Arc::default();
        let flight = &self.fetcher.schedule().flight;
        // Register with `Flight` and update `watching_flow` in one `WatchState` critical section
        // so a concurrent join cannot race with `finish_driver` (missing `user` promotion or
        // re-driving a completed run), while keeping task wakeup and queue logging outside locks.
        let (run, acts, started_line) = {
            let mut state = self.lock();
            if state.closed {
                return Ok(());
            }
            let has_cache = matches!(state.status, PageStatus::Ready { .. });
            let opts = RunOpts {
                source: RunSource::Screen,
                user,
                has_cache,
                priority: None,
            };
            let (run, acts) = flight.prepare(
                self.key.clone(),
                flow,
                opts,
                self.download(flow.to_owned(), got.clone()),
            );
            // Either this watch is already driving status updates for `run` (a second refresh on
            // the same screen), or this call becomes the driver for `run`.
            let started_line = if let Some(active) = &mut state.watching_flow
                && active.ticket_id == run.ticket_id
            {
                active.user |= user;
                None
            } else {
                state.orphaned = None;
                state.watching_gen = state.watching_gen.saturating_add(1);
                let generation = state.watching_gen;
                state.watching_flow = Some(Watching {
                    generation,
                    ticket_id: run.ticket_id,
                    user,
                });
                let what = if matches!(state.status, PageStatus::Ready { .. }) {
                    "refreshing"
                } else {
                    "fetching"
                };
                state.status = next(state.status.clone(), PageEvent::FetchStarted);
                let status = state.status.clone();
                self.enqueue(&mut state, status.clone(), None, None, None);
                Some((generation, what, status))
            };
            (run, acts, started_line)
        };
        acts.perform();
        let Some((watching_gen, what, status)) = started_line else {
            self.log(
                "join",
                flow,
                &[
                    ("trigger", trigger.to_owned()),
                    ("running", run.flow.clone()),
                ],
            );
            let outcome = futures_lite::future::or(async { Some(run.result.await) }, async {
                self.closed_rx.recv().await.ok();
                None
            })
            .await;
            return match outcome {
                Some(Err(FlightError::Failed(error))) => Err(error),
                _ => Ok(()),
            };
        };
        self.write_line(what, flow, &status, &[("trigger", trigger.to_owned())]);
        let _guard = WatchingGuard {
            watch: Arc::downgrade(self),
            generation: watching_gen,
            ticket_id: run.ticket_id,
            flow: flow.to_owned(),
            run_flow: run.flow.clone(),
            result: run.result.clone(),
            got: got.clone(),
        };
        if run.joined {
            let extra = [
                ("trigger", trigger.to_owned()),
                ("running", run.flow.clone()),
            ];
            self.log("join", flow, &extra);
        }
        let outcome = futures_lite::future::or(
            async {
                let (_, outcome) = futures::join!(
                    self.note_waiting(watching_gen, run.started.clone()),
                    run.result.clone()
                );
                Some(outcome)
            },
            async {
                self.closed_rx.recv().await.ok();
                None
            },
        )
        .await;
        let Some(outcome) = outcome else {
            return Ok(());
        };
        self.finish_run(Claim::Driver(watching_gen), flow, run.flow, got, outcome)
            .await
    }

    /// Applies a finished run's terminal event under `claim` (the driver, or
    /// the takeover of a dropped driver): fresh data, a settled spinner, or
    /// the failure; the fetch's own error, if any.
    async fn finish_run(
        self: &Arc<Self>,
        claim: Claim,
        flow: &str,
        run_flow: String,
        got: FetchedSlot,
        outcome: Result<(), FlightError>,
    ) -> Result<(), CoreError> {
        match outcome {
            Ok(()) => {
                // Keep `watching_flow` stamped across the unlocked disk read so we can atomically
                // verify ownership and apply the terminal event inside one critical section.
                let semester = self.fetcher.selected_semester();
                let fetched = got
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .take()
                    .or_else(|| {
                        self.fetcher
                            .cached_page_with_content(&self.page, &self.item, &run_flow)
                    });
                let fetched = fetched.map(|(data, content)| {
                    let content = content.or_else(|| {
                        self.fetcher
                            .cached_content(&self.page, &self.item, &run_flow)
                    });
                    (data, content)
                });
                self.finish_terminal(claim, flow, move |_state, _asked| match fetched {
                    Some((data, content)) => (
                        PageEvent::FetchSucceeded {
                            data,
                            flow: run_flow,
                        },
                        "fresh",
                        Vec::new(),
                        semester,
                        content,
                    ),
                    None => (
                        PageEvent::FetchDropped { flow: run_flow },
                        "dropped",
                        Vec::new(),
                        None,
                        None,
                    ),
                });
                Ok(())
            }
            Err(FlightError::Cancelled) => {
                self.finish_terminal(claim, flow, move |_state, _asked| {
                    (
                        PageEvent::FetchCancelled { flow: run_flow },
                        "cancelled",
                        Vec::new(),
                        None,
                        None,
                    )
                });
                Ok(())
            }
            // Waited off screen past QueueDrop: the cached copy stays, no problem.
            Err(FlightError::Dropped) => {
                self.finish_terminal(claim, flow, move |_state, _asked| {
                    (
                        PageEvent::FetchDropped { flow: run_flow },
                        "dropped",
                        Vec::new(),
                        None,
                        None,
                    )
                });
                Ok(())
            }
            Err(FlightError::Failed(error)) => {
                let problem_base = Problem::of(&error, &run_flow, false);
                let error_kind = error.kind().to_owned();
                self.finish_terminal(claim, flow, move |state, asked| {
                    let problem = Problem {
                        user_initiated: asked,
                        ..problem_base
                    };
                    let what = if matches!(state.status, PageStatus::Ready { .. }) {
                        "stale_kept"
                    } else {
                        "failed"
                    };
                    let extra = vec![("error", error_kind), ("user", asked.to_string())];
                    (PageEvent::FetchFailed(problem), what, extra, None, None)
                });
                Err(error)
            }
        }
    }

    /// One fetch of the page, with what follows from it once (however many watches wait for
    /// it). A re-login that wants the OTP waits for it in Rust (the prompt opens), then goes on.
    fn download(
        &self,
        flow: String,
        got: FetchedSlot,
    ) -> impl Future<Output = Result<(), CoreError>> + Send + 'static {
        let fetcher = self.fetcher.clone();
        let page = self.page.clone();
        let item = self.item.clone();
        let label = format!("Refreshing {}", super::page_label(&self.page));
        async move {
            let clock = fetcher.schedule().runtime.clock().clone();
            let start = clock.now_ms();
            let prompts = fetcher.otp_mark();
            let fetched = fetcher
                .schedule()
                .activity
                .track(
                    &label,
                    &flow,
                    fetcher
                        .clone()
                        .fetch_page_with_content(page.clone(), &item, flow.clone()),
                )
                .await?;
            let ms = clock.now_ms().saturating_sub(start);
            // A fetch that waited for the student's code says nothing about the link. (The
            // queue's lanes hear of each request itself, in `Core::page`.)
            if !fetcher.otp_opened_since(prompts) {
                fetcher.schedule().sweep.after_fetch(&fetcher, ms);
            }
            if page == PageId::Attendance
                && let Some(semester) = fetcher.selected_semester()
            {
                let fetcher_cal = fetcher.clone();
                fetcher
                    .schedule()
                    .runtime
                    .spawn("attendance.calendar", async move {
                        fetcher_cal
                            .schedule()
                            .freshness
                            .calendar_if_old(&fetcher_cal, &semester, "attendance", true)
                            .await;
                    })
                    .detach();
            }
            *got.lock().unwrap_or_else(PoisonError::into_inner) = Some(fetched);
            Ok(())
        }
    }

    /// Still waiting for a lane after a moment: says which pages hold them until `started`.
    /// Stamped with the driver's `generation`, like `finish_driver`: a
    /// superseded driver's late note (or its clearing `None`) must not
    /// overwrite the newer driver's waiting text.
    async fn note_waiting(&self, generation: u64, started: Shared<BoxFuture<'static, bool>>) {
        let noted = AtomicBool::new(false);
        let flight = &self.fetcher.schedule().flight;
        let note = async {
            self.fetcher.schedule().runtime.clock().sleep(300).await;
            noted.store(true, Ordering::SeqCst);
            let changes = flight.watch_running();
            loop {
                self.waiting(generation, waiting_for(&flight.running_pages()));
                if changes.recv().await.is_err() {
                    futures::future::pending::<()>().await;
                }
            }
        };
        futures_lite::future::or(
            async {
                started.await;
            },
            note,
        )
        .await;
        if noted.load(Ordering::SeqCst) {
            self.waiting(generation, None);
        }
    }

    fn waiting(&self, generation: u64, text: Option<String>) {
        let mut state = self.lock();
        if state.closed
            || state
                .watching_flow
                .as_ref()
                .is_none_or(|active| active.generation != generation)
        {
            return;
        }
        let status = next(state.status.clone(), PageEvent::WaitingChanged(text));
        if status != state.status {
            state.status = status.clone();
            self.enqueue(&mut state, status, None, None, None);
        }
    }

    /// Atomically clears the claim and applies the terminal event iff `claim`
    /// still owns the status, preventing a superseded driver (or a takeover a
    /// newer driver superseded) from overwriting a newer driver's status
    /// after returning from an unlocked cache read.
    fn finish_terminal(
        &self,
        claim: Claim,
        flow: &str,
        build: impl FnOnce(
            &WatchState,
            bool,
        ) -> (
            PageEvent,
            &'static str,
            Vec<(&'static str, String)>,
            Option<String>,
            Option<PageContent>,
        ),
    ) {
        let logged = {
            let mut state = self.lock();
            if state.closed {
                return;
            }
            let asked = match claim {
                Claim::Driver(generation) => {
                    let Some(active) = state
                        .watching_flow
                        .take_if(|active| active.generation == generation)
                    else {
                        return;
                    };
                    active.user
                }
                Claim::Orphan(ticket_id) => {
                    if state.watching_flow.is_some() {
                        return;
                    }
                    let Some((orphan_ticket, user)) = state.orphaned.take() else {
                        return;
                    };
                    if orphan_ticket != ticket_id {
                        state.orphaned = Some((orphan_ticket, user));
                        return;
                    }
                    user
                }
            };
            let (event, what, extra, semester, content) = build(&state, asked);
            let content_at = event_updated_at(&event);
            state.status = next(state.status.clone(), event);
            let status = state.status.clone();
            self.enqueue(&mut state, status.clone(), semester, content, content_at);
            Some((what, status, extra))
        };
        if let Some((what, status, extra)) = logged {
            self.write_line(what, flow, &status, &extra);
        }
    }

    /// `event` applied with pre-decoded `content` (read outside the lock), logged and queued.
    fn on_with_content(
        &self,
        event: PageEvent,
        what: &str,
        flow: &str,
        extra: &[(&'static str, String)],
        semester: Option<String>,
        content: Option<PageContent>,
    ) {
        let content_at = event_updated_at(&event);
        let status = {
            let mut state = self.lock();
            if state.closed {
                return;
            }
            state.status = next(state.status.clone(), event);
            let status = state.status.clone();
            self.enqueue(&mut state, status.clone(), semester, content, content_at);
            status
        };
        self.write_line(what, flow, &status, extra);
    }

    fn log(&self, what: &str, flow: &str, extra: &[(&'static str, String)]) {
        let status = self.lock().status.clone();
        self.write_line(what, flow, &status, extra);
    }

    fn write_line(
        &self,
        what: &str,
        flow: &str,
        status: &PageStatus,
        extra: &[(&'static str, String)],
    ) {
        let now = self.now_ms();
        let fields = line_fields(
            what,
            status,
            now.saturating_sub(self.opened_ms).max(0),
            now / 1000,
            extra,
        );
        log(
            "info",
            &format!("ui.{}", self.page.name()),
            flow,
            what,
            fields,
        );
    }

    /// Queues a snapshot for the single ordered delivery task, attaching decoded content only on
    /// initial cached delivery or when `(semester, updated_at)` changed. `content_at` is the
    /// `updated_at` the content itself belongs to: content from an older copy (a stale fetch
    /// finishing after a newer one landed, a cache reload behind the shown version) must not
    /// ride a newer status — the screen would draw the old data under the new version, and
    /// marking that version delivered would suppress the right content for good. Runs purely
    /// in memory under `state` so no disk I/O, analytics, or JNI callback ever executes
    /// while locked.
    fn enqueue(
        &self,
        state: &mut WatchState,
        status: PageStatus,
        semester: Option<String>,
        content: Option<PageContent>,
        content_at: Option<i64>,
    ) {
        // Evict before attaching/marking: clearing `delivered` for an evicted
        // content snapshot after marking this snapshot's version delivered
        // erased the new mark too, so the same content was sent again.
        if state.pending.len() >= MAX_PENDING_SNAPSHOTS {
            if let Some(pos) = state
                .pending
                .iter()
                .position(|q| q.snapshot.content.is_none())
            {
                state.pending.remove(pos);
            } else if state
                .pending
                .pop_front()
                .is_some_and(|gone| gone.snapshot.content.is_some())
            {
                // Evicting a content snapshot: its version was marked
                // delivered at enqueue, so forget that mark or no later
                // snapshot/reload of the same version would ever attach
                // the content again and the screen stays Ready with
                // nothing to draw.
                state.delivered = None;
            }
        }
        let attached = match &status {
            PageStatus::Ready { updated_at, .. } => {
                let version = (semester, *updated_at);
                if state.delivered.as_ref() == Some(&version) || content_at != Some(*updated_at) {
                    None
                } else {
                    if content.is_some() {
                        state.delivered = Some(version);
                    }
                    content
                }
            }
            PageStatus::Loading { .. } | PageStatus::Failed { .. } => {
                state.delivered = None;
                None
            }
        };
        state.seq = state.seq.saturating_add(1);
        let seq = state.seq;
        state.pending.push_back(QueuedSnapshot {
            seq,
            snapshot: PageSnapshot {
                status,
                content: attached,
            },
        });
        state.assert_invariants();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "capacity-1 wake channel: Full means delivery is already scheduled"
        )]
        let _ = self.deliver_tx.try_send(());
    }
}

/// If the driver future is dropped before its run ends (its caller cancelled
/// it), the run still finishes in the queue: hand its terminal event to a
/// takeover task, or the status would spin (Loading/Refreshing) forever with
/// nobody left to settle it — a joiner on the same watch only returns the
/// outcome, it does not drive the status.
struct WatchingGuard {
    watch: Weak<PageWatch>,
    generation: u64,
    ticket_id: u64,
    flow: String,
    run_flow: String,
    result: RunResult<()>,
    got: FetchedSlot,
}

impl Drop for WatchingGuard {
    fn drop(&mut self) {
        let Some(watch) = self.watch.upgrade() else {
            return;
        };
        {
            let mut state = watch.lock();
            if state.closed
                || state
                    .watching_flow
                    .as_ref()
                    .is_none_or(|active| active.generation != self.generation)
            {
                return;
            }
            if let Some(active) = state.watching_flow.take() {
                state.orphaned = Some((self.ticket_id, active.user));
            }
        }
        let flow = self.flow.clone();
        let run_flow = std::mem::take(&mut self.run_flow);
        let result = self.result.clone();
        let got = self.got.clone();
        let ticket_id = self.ticket_id;
        // The spawn name borrows while the task moves `flow` in for
        // `finish_run`: hand the spawn its own copy (E0505 otherwise).
        let spawn_flow = flow.clone();
        let task_watch = watch.clone();
        watch
            .fetcher
            .schedule()
            .runtime
            .spawn(&spawn_flow, async move {
                let outcome = futures_lite::future::or(async { Some(result.await) }, async {
                    task_watch.closed_rx.recv().await.ok();
                    None
                })
                .await;
                if let Some(outcome) = outcome {
                    drop(
                        task_watch
                            .finish_run(Claim::Orphan(ticket_id), &flow, run_flow, got, outcome)
                            .await,
                    );
                }
            })
            .detach();
    }
}

/// Logs `<name> cancelled` for an automatic refresh flow dropped before it ended.
struct Cancelled<'a> {
    watch: &'a PageWatch,
    flow: &'a str,
    name: &'a str,
    started: i64,
    armed: bool,
}

impl Cancelled<'_> {
    fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for Cancelled<'_> {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let fields = vec![
            ("step", self.name.to_owned()),
            ("ev", "cancelled".to_owned()),
            (
                "ms",
                self.watch
                    .now_ms()
                    .saturating_sub(self.started)
                    .max(0)
                    .to_string(),
            ),
            ("outcome", "cancelled".to_owned()),
        ];
        let msg = format!("{} cancelled", self.name);
        log("info", "flow", self.flow, &msg, fields);
    }
}

#[cfg(test)]
mod erp_bridge_tests {
    use futures_lite::future::block_on;

    use super::{ErpBridgeContent, ErpBridgePage, cached_erp_page, fetch_erp_page};
    use crate::erp_bridge::cache_io::CacheNamespace;
    use crate::runtime::ManualClock;
    use erp_proto::pagespec::{
        ATTENDANCE, COURSE_REGISTERED, EXAM_SCHEDULE, HOLIDAYS, INTERNAL_MARKS, PLACEMENT, PROFILE,
        Query, RESULTS, TIMETABLE,
    };
    use erp_proto::term::TermKey;
    use mmate_domain::policy::problem::CoreError;

    #[test]
    fn erp_bridge_rows_cover_the_nine_pages_and_match_their_specs() {
        // Names and term-scoping are pinned against the erp-proto
        // specs themselves, so a spec rename/rescope cannot drift
        // the watch table silently.
        let specs = [
            (
                ErpBridgePage::Attendance,
                ATTENDANCE.name,
                ATTENDANCE.term_scoped,
            ),
            (
                ErpBridgePage::Timetable,
                TIMETABLE.name,
                TIMETABLE.term_scoped,
            ),
            (
                ErpBridgePage::InternalMarks,
                INTERNAL_MARKS.name,
                INTERNAL_MARKS.term_scoped,
            ),
            (ErpBridgePage::Results, RESULTS.name, RESULTS.term_scoped),
            (
                ErpBridgePage::ExamSchedule,
                EXAM_SCHEDULE.name,
                EXAM_SCHEDULE.term_scoped,
            ),
            (ErpBridgePage::Holidays, HOLIDAYS.name, HOLIDAYS.term_scoped),
            (
                ErpBridgePage::Placements,
                PLACEMENT.name,
                PLACEMENT.term_scoped,
            ),
            (
                ErpBridgePage::CourseRegistered,
                COURSE_REGISTERED.name,
                COURSE_REGISTERED.term_scoped,
            ),
            (ErpBridgePage::Profile, PROFILE.name, PROFILE.term_scoped),
        ];
        assert_eq!(ErpBridgePage::ALL.len(), specs.len());
        for (page, name, term_scoped) in specs {
            assert!(ErpBridgePage::ALL.contains(&page), "{page:?}");
            assert_eq!(page.name(), name);
            assert_eq!(page.term_scoped(), term_scoped, "{page:?}");
        }
    }

    #[test]
    fn erp_bridge_pages_read_envelopes_and_refuse_fetch_for_a_real_account() {
        // The fees/notices watch behaviour for the other 9 bridge
        // pages: nothing stored reads as nothing, a real account's
        // fetch refuses by spec name (never mock/legacy data), and
        // a stored envelope is served with its stamp as updated_at.
        let clock = ManualClock::default();
        let (core, _erp) = crate::test_erp::signed_in("erp-bridge-watch", &clock);
        let term = TermKey::new("2026-27", "Sem 5").unwrap();
        for page in ErpBridgePage::ALL {
            assert!(
                cached_erp_page(page, &core, "f", Some(&term)).is_none(),
                "{page:?}"
            );
            let err = block_on(fetch_erp_page(
                page,
                core.clone(),
                "f".into(),
                Some(term.clone()),
            ))
            .unwrap_err();
            assert_eq!(
                err,
                CoreError::Other {
                    reason: format!("erp transport not wired yet: {}", page.name()),
                },
                "{page:?}"
            );
        }
        // A term-scoped page without a term reads absent too.
        assert!(cached_erp_page(ErpBridgePage::Attendance, &core, "f", None).is_none());

        // Seed one term-scoped and one global envelope, as the
        // sweep (or demo seeding, in the demo mirror) writes them.
        let generation = core
            .erp_cache_reserve_generation(CacheNamespace::Real)
            .unwrap();
        let attendance = (ATTENDANCE.parse)(
            include_str!("../../../erp-proto/fixtures/attendance.html"),
            1_700_000_000,
        )
        .unwrap();
        core.erp_cache_store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &Query::for_term(&term),
            generation,
            1_700_000_060,
            &attendance,
        )
        .unwrap();
        let holidays = (HOLIDAYS.parse)(
            include_str!("../../../erp-proto/fixtures/holidays.html"),
            1_700_000_000,
        )
        .unwrap();
        core.erp_cache_store(
            CacheNamespace::Real,
            &HOLIDAYS,
            &Query::NONE,
            generation,
            1_700_000_060,
            &holidays,
        )
        .unwrap();

        let (data, content) = cached_erp_page(ErpBridgePage::Attendance, &core, "f", Some(&term))
            .expect("seeded attendance envelope");
        assert_eq!(data.updated_at, 1_700_000_060);
        assert_eq!(data.count, Some(3));
        assert!(matches!(content, ErpBridgeContent::Attendance { .. }));
        // Wrong term: the envelope is not served under another term.
        let other = TermKey::new("2026-27", "Sem 6").unwrap();
        assert!(cached_erp_page(ErpBridgePage::Attendance, &core, "f", Some(&other)).is_none());

        let (data, content) = cached_erp_page(ErpBridgePage::Holidays, &core, "f", None)
            .expect("seeded holidays envelope");
        assert_eq!(data.updated_at, 1_700_000_060);
        assert!(data.count.is_some_and(|count| count > 0));
        assert!(matches!(content, ErpBridgeContent::Holidays { .. }));
    }
}
