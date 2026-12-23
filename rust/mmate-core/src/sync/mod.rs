//! Synchronization, scheduling, page watches, freshness refreshes, open-app sweep and sync
//! health.
//!
//! Fetches ERP's pages for background sync and More → Fetch all ([`Core::sync`]), and class
//! histories in the background ([`Core::histories_refresh`]). Log src `sync`.
//!
//! Semesters go first, then the rest through the fetch queue's lanes (several at
//! once on a fast link; Fetch all as the student's, background sync at the lowest priority). A
//! page that fails is logged and skipped; the others still run. When ERP asks for an OTP, the
//! run stops: MasterSoft sign-in is manual-captcha, so there is no emailed code to accept.

pub(crate) mod activity;
pub(crate) mod flight;
pub(crate) mod freshness;
pub(crate) mod health;
pub(crate) mod sweep;
pub(crate) mod tries;
pub(crate) mod watch;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use futures::FutureExt;
use futures::future::BoxFuture;

pub(crate) use activity::{Activity, ActivityPush};
#[cfg(test)]
pub(crate) use flight::asking;
pub(crate) use flight::{Flight, FlightError, QueueLog, RunOpts};
pub(crate) use freshness::Freshness;
pub(crate) use sweep::Sweep;
pub(crate) use tries::Tries;
pub use watch::{PageListener, PageWatch};

use crate::Core;
use crate::runtime::{Runtime, TimedOut};
use crate::settings::SettingsStore;
use mmate_domain::activity::{SyncKind, SyncOutcome, SyncResult};
use mmate_domain::policy::page_state::{PageContent, PageData, PageId};
use mmate_domain::policy::problem::{CoreError, Problem};
use mmate_domain::policy::queue::{QueueConfig, RunKey, RunSource};
use mmate_domain::policy::settings_rows::{Settings, TunableKey};
use mmate_domain::policy::sync_health::{PauseReason, SyncHealth};

/// The queue's limits and priority weights, read from their tunables at each event
/// (Settings → Developer).
fn queue_config(now: &Settings) -> QueueConfig {
    QueueConfig {
        fetch_lanes: now.tunable(TunableKey::FetchLanes),
        lanes_min: now.tunable(TunableKey::FetchLanesMin),
        lanes_max: now.tunable(TunableKey::FetchLanesMax),
        queue_drop_ms: i64::from(now.tunable(TunableKey::QueueDrop)) * 1000,
        slow_fetch_ms: i64::from(now.tunable(TunableKey::SlowFetch)) * 1000,
        user_weight: i64::from(now.tunable(TunableKey::QueueUserWeight)),
        shown_weight: i64::from(now.tunable(TunableKey::QueueShownWeight)),
        screen_weight: i64::from(now.tunable(TunableKey::QueueScreenWeight)),
        sync_weight: i64::from(now.tunable(TunableKey::QueueSyncWeight)),
        sweep_weight: i64::from(now.tunable(TunableKey::QueueSweepWeight)),
        history_weight: i64::from(now.tunable(TunableKey::QueueHistoryWeight)),
        waiter_weight: i64::from(now.tunable(TunableKey::QueueWaiterWeight)),
        age_weight: i64::from(now.tunable(TunableKey::QueueAgeWeight)),
    }
}

/// `fetch.queue` lines through the app's log, as Kotlin's `SingleFlight` wrote them.
fn queue_log() -> QueueLog {
    Arc::new(|msg, flow, fields| {
        let fields: HashMap<String, String> = fields
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect();
        crate::obs::log_event(
            "info".into(),
            "fetch.queue".into(),
            Some(flow.into()),
            msg.into(),
            fields,
        );
    })
}

/// The core's executor, fetch queue, retry cooldowns, activity tracker, freshness refreshes and
/// open-app sweep.
pub(crate) struct Schedule {
    pub(crate) runtime: Arc<Runtime>,
    pub(crate) flight: Flight,
    pub(crate) tries: Tries,
    pub(crate) activity: Activity,
    pub(crate) freshness: Freshness,
    pub(crate) sweep: Sweep,
    /// Page keys a watch fetched in this process ("this screen fetched this semester"), so
    /// opening the page again doesn't fetch again with Auto Refresh on.
    fetched: Mutex<HashSet<RunKey>>,
}

impl Schedule {
    /// On `runtime`; the tracker pushes to `push`.
    pub(crate) fn on(
        runtime: Arc<Runtime>,
        push: ActivityPush,
        settings: Arc<SettingsStore>,
    ) -> Self {
        Self::with_settings(runtime, push, Arc::new(move || settings.get()))
    }

    /// On `runtime` with a dynamic settings reader (used by [`Schedule::on`] and unit tests).
    pub(crate) fn with_settings(
        runtime: Arc<Runtime>,
        push: ActivityPush,
        settings: Arc<dyn Fn() -> Settings + Send + Sync>,
    ) -> Self {
        let config = Arc::new(move || queue_config(&settings()));
        Self {
            flight: Flight::new(runtime.clone(), config, queue_log()),
            tries: Tries::new(runtime.clock().clone()),
            activity: Activity::new(runtime.clock().clone(), push),
            freshness: Freshness,
            sweep: Sweep::default(),
            runtime,
            fetched: Mutex::default(),
        }
    }

    pub(crate) fn fetched(&self, key: &RunKey) -> bool {
        self.lock_fetched().contains(key)
    }

    pub(crate) fn mark_fetched(&self, key: &RunKey) {
        self.lock_fetched().insert(key.clone());
    }

    /// Sign-out or another account: every run goes, and what was fetched or tried is forgotten.
    pub(crate) fn cancel_all(&self) {
        self.sweep.cancel();
        self.tries.forget_all();
        self.flight.cancel_all();
        self.lock_fetched().clear();
    }

    fn lock_fetched(&self) -> std::sync::MutexGuard<'_, HashSet<RunKey>> {
        self.fetched.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Core {
    /// Cancels every queued and running fetch (Developer, the account teardown).
    pub fn cancel_fetches(&self, flow: String) {
        crate::span("cancel_fetches", &flow).in_scope(|| self.schedule.cancel_all());
    }
}

/// Narrow page cache, fetch and scheduling port for [`watch`], [`sweep`] and [`freshness`].
/// Implemented by [`Core`] in production and lightweight fakes in unit tests without needing
/// `Core`, `Store`, or `Edge`.
pub(crate) trait PageFetcher: Send + Sync {
    fn schedule(&self) -> &Schedule;
    fn settings(&self) -> Settings;
    fn selected_semester(&self) -> Option<String>;
    fn on_screen(&self) -> bool;
    fn resumed(&self) -> async_channel::Receiver<()>;
    fn mark_unattended(&self, flow: &str, on: bool);
    fn report_background_problem(&self, problem: Problem);

    /// A remote kill-switch pauses automatic background fetching.
    fn background_sync_paused(&self) -> bool {
        false
    }

    /// Cached summary (`updated_at` and item count) of `page` with `item`.
    fn cached_page(&self, page: &PageId, item: &str, flow: &str) -> Option<PageData>;

    /// Decoded cached payload of `page` with `item` for delta [`watch`] snapshots.
    fn cached_content(&self, _page: &PageId, _item: &str, _flow: &str) -> Option<PageContent> {
        None
    }

    /// Reads both the cached summary and decoded payload in a single pass.
    fn cached_page_with_content(
        &self,
        page: &PageId,
        item: &str,
        flow: &str,
    ) -> Option<(PageData, Option<PageContent>)> {
        let data = self.cached_page(page, item, flow)?;
        let content = self.cached_content(page, item, flow);
        Some((data, content))
    }

    /// Fetches and saves `page` with `item` in `flow`.
    fn fetch_page(
        self: Arc<Self>,
        page: PageId,
        item: &str,
        flow: String,
    ) -> BoxFuture<'static, Result<PageData, CoreError>>;

    /// Fetches and saves `page` with `item` in `flow`, returning both summary and decoded payload
    /// in a single pass when available.
    fn fetch_page_with_content(
        self: Arc<Self>,
        page: PageId,
        item: &str,
        flow: String,
    ) -> BoxFuture<'static, Result<(PageData, Option<PageContent>), CoreError>> {
        self.fetch_page(page, item, flow)
            .map(|res| res.map(|data| (data, None)))
            .boxed()
    }

    /// Cached `updated_at` (unix seconds) of the semester list.
    fn cached_semesters_at(&self, _flow: &str) -> Option<i64> {
        None
    }

    /// One stale-only sweep of every due ERP bridge page through
    /// the signed-in session (`Core::erp_refresh_all`): the
    /// scheduler's production caller for the ERP sweep. Default
    /// no-op for test fetchers; demo/signed-out cores answer
    /// `Ok` having swept nothing.
    fn erp_sweep_background(
        self: Arc<Self>,
        _flow: String,
    ) -> BoxFuture<'static, Result<(), CoreError>> {
        futures::future::ready(Ok(())).boxed()
    }

    /// Fetches and saves the semester list in `flow`.
    fn fetch_semesters(
        self: Arc<Self>,
        _flow: String,
    ) -> BoxFuture<'static, Result<(), CoreError>> {
        futures::future::ready(Ok(())).boxed()
    }

    /// Whether `semester`'s cached exam schedule has any paper on `day` (IST epoch day).
    fn has_exam_on(&self, _flow: &str, _semester: &str, _day: i32) -> bool {
        false
    }

    /// Cached `updated_at` (unix seconds) of `page` with `item`.
    fn cached_at(&self, page: &PageId, item: &str, flow: &str) -> Option<i64> {
        self.cached_page(page, item, flow)
            .map(|data| data.updated_at)
    }

    /// Typed fetch queue key for `page` and `item` under [`Self::selected_semester`].
    fn run_key(&self, page: PageId, item: &str) -> RunKey {
        RunKey::Page {
            page,
            item: item.to_owned(),
            semester: self.selected_semester(),
        }
    }
}

impl PageFetcher for Core {
    fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    fn settings(&self) -> Settings {
        Core::settings(self)
    }

    fn selected_semester(&self) -> Option<String> {
        Core::selected_semester(self)
    }

    fn on_screen(&self) -> bool {
        self.events.on_screen()
    }

    fn resumed(&self) -> async_channel::Receiver<()> {
        self.events.resumed()
    }

    fn mark_unattended(&self, flow: &str, on: bool) {
        let mut consent = self.shared.consent();
        if on {
            consent.machine.mark_unattended(flow.to_owned());
        } else {
            consent.machine.unmark_unattended(flow);
        }
    }

    fn report_background_problem(&self, problem: Problem) {
        self.events.tell("background_problem", |listener| {
            listener.on_background_problem(problem);
        });
    }

    fn background_sync_paused(&self) -> bool {
        self.paused_for(mmate_domain::client_config::SCOPE_BACKGROUND_SYNC)
            .is_some()
    }

    fn cached_page(&self, page: &PageId, item: &str, flow: &str) -> Option<PageData> {
        watch::cached(page, self, flow, item)
    }

    fn cached_content(&self, page: &PageId, item: &str, flow: &str) -> Option<PageContent> {
        watch::cached_content(page, self, flow, item)
    }

    fn cached_page_with_content(
        &self,
        page: &PageId,
        item: &str,
        flow: &str,
    ) -> Option<(PageData, Option<PageContent>)> {
        watch::cached_with_content(page, self, flow, item)
            .map(|(data, content)| (data, Some(content)))
    }

    fn fetch_page(
        self: Arc<Self>,
        page: PageId,
        item: &str,
        flow: String,
    ) -> BoxFuture<'static, Result<PageData, CoreError>> {
        watch::fetch(page, self, flow, item.to_owned())
    }

    fn fetch_page_with_content(
        self: Arc<Self>,
        page: PageId,
        item: &str,
        flow: String,
    ) -> BoxFuture<'static, Result<(PageData, Option<PageContent>), CoreError>> {
        watch::fetch_with_content(page, self, flow, item.to_owned())
            .map(|res| res.map(|(data, content)| (data, Some(content))))
            .boxed()
    }

    fn cached_semesters_at(&self, flow: &str) -> Option<i64> {
        self.cached_semesters(flow.into())
            .map(|semesters| semesters.updated_at)
    }

    fn fetch_semesters(self: Arc<Self>, flow: String) -> BoxFuture<'static, Result<(), CoreError>> {
        async move { Core::fetch_semesters(&self, flow).await.map(drop) }.boxed()
    }

    fn erp_sweep_background(
        self: Arc<Self>,
        flow: String,
    ) -> BoxFuture<'static, Result<(), CoreError>> {
        async move {
            // Background sweep is best-effort: a dead session (the
            // common case before the student signs in again) or a
            // failed sweep must not stop the stale sweep or report
            // a background problem every cooldown. Manual refresh
            // calls `erp_refresh_all` directly and sees the error.
            match self.erp_refresh_all(flow, false).await {
                Ok(_) => Ok(()),
                Err(error) => {
                    tracing::warn!(error = error.kind(), "background erp sweep skipped");
                    Ok(())
                }
            }
        }
        .boxed()
    }

    fn has_exam_on(&self, flow: &str, _semester: &str, day: i32) -> bool {
        // Clean record, stored current term only: a legacy semester
        // id names no bridge term, so it cannot select a schedule.
        self.cached_exams(flow.to_owned()).is_some_and(|exams| {
            exams
                .exams
                .iter()
                .any(|exam| page_client::dates::parse_iso_date(&exam.date) == Some(i64::from(day)))
        })
    }
}

/// Student-facing lowercase label for activity rows (`"Refreshing class history"`).
pub(crate) fn page_label(page: &PageId) -> &'static str {
    match page {
        PageId::Attendance => "attendance",
        PageId::AttendanceDetail => "class history",
        PageId::Timetable => "timetable",
        PageId::Calendar => "calendar",
        PageId::Marks => "marks",
        PageId::Exams => "exams",
        PageId::Grades => "grades",
        PageId::Profile => "profile",
        PageId::Fees => "fees",
        PageId::Notices => "notices",
        PageId::Dashboard => "dashboard",
        PageId::ExamRegistration => "exam registration",
        PageId::AdmitCard => "admit card",
        PageId::StudentDetail => "student detail",
        PageId::CourseRegistered => "registered courses",
        PageId::OdRecords => "OD records",
        PageId::Placement => "placement",
        PageId::Assignments => "assignments",
        PageId::Mentor => "mentor",
        PageId::Feedback => "feedback",
        PageId::GrievanceHistory => "grievance history",
    }
}

/// One page a run fetches: the semester list, or a page with its item (see [`PageId`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SyncPage {
    Semesters,
    Page(PageId, String),
}

impl SyncPage {
    fn of(page: PageId) -> Self {
        Self::Page(page, String::new())
    }

    /// The name in logs (`attendance`).
    fn name(&self) -> &'static str {
        match self {
            Self::Semesters => "semesters",
            Self::Page(page, _) => page.sync_name(),
        }
    }

    /// Student-facing lowercase label for activity rows (`"Syncing attendance"`).
    fn label(&self) -> &'static str {
        match self {
            Self::Semesters => "semesters",
            Self::Page(page, _) => page_label(page),
        }
    }

    /// The id in `page` fields (`history.<key>`).
    fn id(&self) -> String {
        match self {
            Self::Page(PageId::AttendanceDetail, item) => {
                format!("{}.{item}", self.name())
            }
            _ => self.name().into(),
        }
    }

    /// The typed queue key, matching [`watch`].
    pub(crate) fn key(&self, core: &Core) -> RunKey {
        match self {
            Self::Semesters => RunKey::Semesters {
                semester: core.selected_semester(),
            },
            Self::Page(page, item) => core.run_key(page.clone(), item.clone()),
        }
    }
}

/// What a run reads and fetches; the core's pages, or a test's.
pub(crate) trait SyncSource: Send + Sync {
    fn fetch(&self, flow: String, page: SyncPage) -> BoxFuture<'static, Result<(), CoreError>>;
    /// Reads the cached semester list into the choice; the pick.
    fn read_semesters(&self, flow: &str) -> Option<String>;
    /// Cached `updated_at` (unix seconds) of `page`, when known on disk; None forces a fetch.
    fn cached_at(&self, _flow: &str, _page: &SyncPage) -> Option<i64> {
        None
    }
}

struct CoreSource(Arc<Core>);

impl SyncSource for CoreSource {
    fn fetch(&self, flow: String, page: SyncPage) -> BoxFuture<'static, Result<(), CoreError>> {
        let core = self.0.clone();
        match page {
            SyncPage::Semesters => {
                async move { core.fetch_semesters(flow).await.map(drop) }.boxed()
            }
            SyncPage::Page(page, item) => watch::fetch(page, core, flow, item)
                .map(|got| got.map(drop))
                .boxed(),
        }
    }

    fn read_semesters(&self, flow: &str) -> Option<String> {
        self.0.semester_read_cache(flow.into());
        self.0.selected_semester()
    }

    fn cached_at(&self, flow: &str, page: &SyncPage) -> Option<i64> {
        match page {
            SyncPage::Semesters => self
                .0
                .cached_semesters(flow.into())
                .map(|semesters| semesters.updated_at),
            SyncPage::Page(page, item) => {
                watch::cached(page, &self.0, flow, item).map(|data| data.updated_at)
            }
        }
    }
}

/// Why a run stopped before its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// ERP turned the password down: every other page would be too.
    Rejected,
    /// ERP asked for an OTP; there is no code path to answer it.
    Otp,
    Cancelled,
}

/// Progress counters shared with `RunKey::FetchAll` so sign-out cancellation reports what landed.
#[derive(Default)]
struct SyncCounts {
    fetched: AtomicU32,
    failed: AtomicU32,
}

/// One run's state.
struct Run {
    core: Arc<Core>,
    source: Arc<dyn SyncSource>,
    flow: String,
    label: &'static str,
    kind: SyncKind,
    page_timeout_ms: Option<u64>,
    counts: Arc<SyncCounts>,
}

/// How a queued page ended.
#[derive(Clone)]
enum Fetched {
    Ok,
    TimedOut,
}

impl Run {
    fn counts(&self) -> [(&'static str, String); 2] {
        [
            (
                "fetched",
                self.counts.fetched.load(Ordering::SeqCst).to_string(),
            ),
            (
                "failed",
                self.counts.failed.load(Ordering::SeqCst).to_string(),
            ),
        ]
    }

    /// `page` through the queue. A page ERP answers with an OTP demand
    /// stops the run: MasterSoft sign-in is manual-captcha, so no code
    /// can be given for it here.
    async fn page(&self, page: SyncPage) -> Result<(), Stop> {
        match self.queued(&page).await {
            Ok(Fetched::Ok) => {
                self.counts.fetched.fetch_add(1, Ordering::SeqCst);
                Ok(())
            }
            Ok(Fetched::TimedOut) => {
                self.counts.failed.fetch_add(1, Ordering::SeqCst);
                sync_log(
                    "warn",
                    "sync",
                    &self.flow,
                    "page timed out",
                    [("page", page.id())],
                );
                Ok(())
            }
            Err(FlightError::Failed(CoreError::InvalidCredentials)) => Err(Stop::Rejected),
            Err(FlightError::Failed(CoreError::OtpRequired { .. })) => Err(Stop::Otp),
            Err(FlightError::Cancelled) => Err(Stop::Cancelled),
            Err(error) => {
                self.counts.failed.fetch_add(1, Ordering::SeqCst);
                let kind = match &error {
                    FlightError::Failed(error) => error.kind(),
                    FlightError::Dropped => "Dropped",
                    FlightError::Cancelled => "Cancelled",
                };
                sync_log(
                    "warn",
                    "sync",
                    &self.flow,
                    &format!("page failed: {kind}"),
                    [("page", page.id())],
                );
                Ok(())
            }
        }
    }

    /// One try of `page` once it has a lane, tracked as `<label> <page>`, within the page
    /// timeout.
    async fn queued(&self, page: &SyncPage) -> Result<Fetched, FlightError> {
        // Two attempts at most: joining a run the queue then drops (an
        // automatic cached fetch left waiting off screen) fetched nothing
        // and must not fail this page; the second attempt starts its own
        // run, which sync's `has_cache: false` keeps from being dropped.
        for attempt in 0..2 {
            let core = self.core.clone();
            let source = self.source.clone();
            let page_owned = page.clone();
            let (flow, timeout) = (self.flow.clone(), self.page_timeout_ms);
            let label = format!("{} {}", self.label, page.label());
            let everything = self.kind == SyncKind::FetchAll;
            let fetch_all_status = everything.then(|| format!("Updating {}…", page.label()));
            let opts = RunOpts {
                source: RunSource::Sync,
                user: everything,
                has_cache: false,
                priority: None,
            };
            let timed_out = Arc::new(AtomicBool::new(false));
            let timed_out_run = timed_out.clone();
            let work = async move {
                if let Some(status) = fetch_all_status {
                    core.events
                        .shell
                        .update(|view| view.fetch_all_status = Some(status));
                }
                core.schedule
                    .activity
                    .track(&label, &flow, async {
                        let fetch = source.fetch(flow.clone(), page_owned);
                        let Some(ms) = timeout else {
                            return fetch.await;
                        };
                        match core.schedule.runtime.timeout(ms, fetch).await {
                            Ok(fetched) => fetched,
                            Err(TimedOut) => {
                                timed_out_run.store(true, Ordering::SeqCst);
                                Err(CoreError::ErpUnavailable {
                                    reason: "ERP took too long to answer".into(),
                                })
                            }
                        }
                    })
                    .await
            };
            let key = page.key(&self.core);
            let run = self.core.schedule.flight.start(key, &self.flow, opts, work);
            let joined = run.joined;
            let outcome = if joined && let Some(ms) = timeout {
                if run.started.await {
                    match self.core.schedule.runtime.timeout(ms, run.result).await {
                        Ok(outcome) => outcome,
                        Err(TimedOut) => return Ok(Fetched::TimedOut),
                    }
                } else {
                    run.result.await
                }
            } else {
                run.result.await
            };
            match outcome {
                Ok(()) => return Ok(Fetched::Ok),
                Err(FlightError::Failed(_)) if timed_out.load(Ordering::SeqCst) => {
                    return Ok(Fetched::TimedOut);
                }
                Err(FlightError::Dropped) if joined && attempt == 0 => {}
                Err(error) => return Err(error),
            }
        }
        Err(FlightError::Dropped)
    }

    /// Whether `page` is due for a background sync run at `now_s` given its minimum cadence
    /// `max_age_s` (in seconds). `FetchAll` always returns true.
    fn bg_due(&self, page: &SyncPage, now_s: i64, max_age_s: i64) -> bool {
        if self.kind == SyncKind::FetchAll {
            return true;
        }
        match self.source.cached_at(&self.flow, page) {
            None => true,
            Some(updated_at) => {
                let max_age_s = max_age_s.max(0);
                let age_s = now_s.saturating_sub(updated_at);
                // Far-future copy (clock set back): due, else it stalls until catch-up.
                age_s >= max_age_s || age_s < -max_age_s
            }
        }
    }

    /// Every page in order; Err when the run stopped.
    async fn pages(&self) -> Result<(), Stop> {
        const DAY: i64 = 86_400;
        let everything = self.kind == SyncKind::FetchAll;
        let settings = self.core.settings();
        let now_ms = self.core.schedule.runtime.clock().now_ms();
        let now_s = now_ms / 1000;
        let muted = |kind| !everything && settings.notify_off.contains(&kind);
        // Semesters first: the pick comes from them. Attendance is
        // not scheduled: it rides the bridge envelope now
        // (fees/notices pattern) and its fetch refuses until the
        // Phase F transport lands, so scheduling it would stop
        // every sweep; class histories have no bridge record yet.
        // Re-add both when the transport can fetch them.
        if self.bg_due(&SyncPage::Semesters, now_s, 7 * DAY) {
            self.page(SyncPage::Semesters).await?;
        }
        let _selected = self.source.read_semesters(&self.flow);
        let mut pages: Vec<SyncPage> = Vec::new();

        // Timetable, exams, marks and calendar are not scheduled:
        // they ride the bridge envelope now (fees/notices pattern)
        // and their fetches refuse until the Phase F transport
        // lands, so scheduling them would stop every sweep. Re-add
        // them here when the transport can fetch them. (The
        // calendar is the light holidays+exams model; it has no
        // legacy page left to ask for.)
        let scheduled: [(PageId, mmate_domain::erp_pages::ErpInboxKind, i64); 0] = [];
        for (page_id, kind, max_age_s) in scheduled {
            let sync_page = SyncPage::of(page_id);
            if !muted(kind) && self.bg_due(&sync_page, now_s, max_age_s) {
                pages.push(sync_page);
            }
        }
        // Grades are not scheduled either: they ride the bridge
        // envelope now (fees/notices pattern) and the fetch refuses
        // until the Phase F transport lands, so scheduling them
        // would stop every sweep. Re-add when the transport can
        // fetch them. (The summaries are the history; there is no
        // separate grade-history page to schedule.)
        // Profile is not scheduled either, FetchAll included: it
        // rides the bridge envelope now (fees/notices pattern) and
        // its fetch refuses until the Phase F transport lands, so
        // scheduling it would fail every FetchAll. Re-add it here
        // when the transport can fetch it.
        // The rest at once; the lanes keep them in this order. Every page settles
        // before a stop is reported: dropping the other futures would not cancel
        // their queued runs, which would keep fetching after the run had
        // already reported its outcome and counts.
        let results =
            futures::future::join_all(pages.into_iter().map(|page| self.page(page))).await;
        for stop in [Stop::Rejected, Stop::Cancelled, Stop::Otp] {
            if results.contains(&Err(stop)) {
                return Err(stop);
            }
        }
        Ok(())
    }
}

/// Shows the shell a `FetchAll` run ended or was cancelled.
struct FetchAllEvent<'a>(&'a Core);

impl Drop for FetchAllEvent<'_> {
    fn drop(&mut self) {
        self.0.events.shell.update(|view| {
            view.fetch_all_running = false;
            view.fetch_all_status = None;
        });
    }
}

impl Core {
    /// [`Core::sync`] over `source`. `SyncKind::FetchAll` runs through [`Flight`]
    /// under [`RunKey::FetchAll`] so a second caller joins the running one.
    pub(crate) async fn sync_with(
        self: Arc<Self>,
        flow: String,
        kind: SyncKind,
        page_timeout_ms: Option<u64>,
        source: Arc<dyn SyncSource>,
    ) -> SyncResult {
        if kind == SyncKind::Background && self.background_sync_paused() {
            sync_log("info", "sync", &flow, "skipped: background sync paused", []);
            return SyncResult {
                outcome: SyncOutcome::Done,
                fetched: 0,
                failed: 0,
            };
        }
        if kind == SyncKind::FetchAll {
            let core = self.clone();
            let flow_run = flow.clone();
            let opts = RunOpts {
                source: RunSource::Sync,
                user: true,
                has_cache: false,
                priority: None,
            };
            // Register this run's counters before it can be cancelled: a run dropped
            // before it gets a lane never executes its work, and must not report the
            // previous FetchAll's counts. The slot lock is held across `prepare` so a
            // joining caller cannot overwrite (or read) them mid-registration. The
            // counters this caller reports are captured here too: re-reading the slot
            // after a cancellation could pick up the next FetchAll's counters if it
            // registered before this caller woke.
            let counts = Arc::new(SyncCounts::default());
            let counts_run = counts.clone();
            let (run, acts, counts) = {
                let mut slot = self
                    .sync
                    .fetch_all_counts
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                let (run, acts) =
                    self.schedule
                        .flight
                        .prepare(RunKey::FetchAll, &flow, opts, async move {
                            core.events.shell.update(|view| {
                                view.fetch_all_running = true;
                                view.fetch_all_status = Some("Starting…".into());
                            });
                            let _done = FetchAllEvent(&core);
                            Ok(core
                                .clone()
                                .run_sync_now(flow_run, kind, page_timeout_ms, source, counts_run)
                                .await)
                        });
                let counts = if run.joined {
                    slot.clone()
                } else {
                    *slot = counts.clone();
                    counts
                };
                (run, acts, counts)
            };
            acts.perform();
            return match run.result.await {
                Ok(result) => result,
                Err(FlightError::Cancelled | FlightError::Dropped) => SyncResult {
                    outcome: SyncOutcome::Cancelled,
                    fetched: counts.fetched.load(Ordering::SeqCst),
                    failed: counts.failed.load(Ordering::SeqCst),
                },
                Err(FlightError::Failed(_)) => SyncResult {
                    outcome: SyncOutcome::Failed,
                    fetched: counts.fetched.load(Ordering::SeqCst),
                    failed: counts.failed.load(Ordering::SeqCst),
                },
            };
        }
        self.run_sync_now(
            flow,
            kind,
            page_timeout_ms,
            source,
            Arc::new(SyncCounts::default()),
        )
        .await
    }

    async fn run_sync_now(
        self: Arc<Self>,
        flow: String,
        kind: SyncKind,
        page_timeout_ms: Option<u64>,
        source: Arc<dyn SyncSource>,
        counts: Arc<SyncCounts>,
    ) -> SyncResult {
        // Background runs never ask: consent uses the chosen route only with its "Don't ask
        // again" ticked, else Direct.
        let _unattended =
            (kind == SyncKind::Background).then(|| self.events.mark_unattended(flow.clone()));
        let run = Run {
            core: self.clone(),
            source,
            flow: flow.clone(),
            label: match kind {
                SyncKind::Background => "Syncing",
                SyncKind::FetchAll => "Updating",
            },
            kind,
            page_timeout_ms,
            counts,
        };
        let outcome = match run.pages().await {
            Ok(()) => {
                sync_log("info", "sync", &flow, "done", run.counts());
                SyncOutcome::Done
            }
            Err(Stop::Rejected) => {
                sync_log(
                    "info",
                    "sync",
                    &flow,
                    "stopped: password rejected",
                    run.counts(),
                );
                SyncOutcome::Rejected
            }
            Err(Stop::Otp) => {
                sync_log("info", "sync", &flow, "stopped at the otp", run.counts());
                SyncOutcome::StoppedAtOtp
            }
            Err(Stop::Cancelled) => {
                sync_log("info", "sync", &flow, "cancelled", run.counts());
                SyncOutcome::Cancelled
            }
        };
        let fetched = run.counts.fetched.load(Ordering::SeqCst);
        if kind == SyncKind::Background {
            match outcome {
                SyncOutcome::Rejected => {
                    self.change_sync_health(&flow, |_| SyncHealth::Paused {
                        reason: PauseReason::PasswordRejected,
                    });
                }
                // A run that fetched nothing (offline, ERP down) says nothing about health.
                SyncOutcome::Done if fetched > 0 => {
                    self.change_sync_health(&flow, |_| SyncHealth::OK);
                }
                _ => {}
            }
        }
        SyncResult {
            outcome,
            fetched,
            failed: run.counts.failed.load(Ordering::SeqCst),
        }
    }
}

/// A course is tried at most once in this long per semester.
const HISTORY_RETRY_MS: i64 = 15 * 60_000;

/// Sync state on the core: the semester choice, the health lock and active `FetchAll` counters.
#[derive(Default)]
pub(crate) struct SyncState {
    pub(crate) choice: crate::semester_choice::Choice,
    pub(crate) health: Mutex<()>,
    fetch_all_counts: Mutex<Arc<SyncCounts>>,
}

/// Fetches class histories of `keys` over `fetcher`, each course queued through [`Flight`] and
/// gated per semester by [`Tries`].
pub(crate) async fn histories_refresh_on(
    fetcher: &Arc<dyn PageFetcher>,
    flow: String,
    src: String,
    semester: Option<String>,
    keys: Vec<String>,
) -> Vec<String> {
    let try_key = |key: &str| {
        semester.as_ref().map(|sem| RunKey::Page {
            page: PageId::AttendanceDetail,
            item: key.to_owned(),
            semester: Some(sem.clone()),
        })
    };
    let schedule = fetcher.schedule();
    let mut seen_keys = HashSet::new();
    let due: Vec<String> = keys
        .into_iter()
        .filter(|key| seen_keys.insert(key.clone()))
        .filter(|key| {
            let flight_key = fetcher.run_key(PageId::AttendanceDetail, key);
            if schedule.flight.is_running(&flight_key) {
                return true;
            }
            try_key(key).is_none_or(|tk| !schedule.tries.is_recent(&tk, HISTORY_RETRY_MS))
        })
        .collect();
    if due.is_empty() {
        return Vec::new();
    }
    let ui = format!("ui.{src}");
    sync_log(
        "info",
        &ui,
        &flow,
        "histories to fetch",
        [("courses", due.len().to_string())],
    );
    let count = due.len().to_string();
    let mut arrived = Vec::new();
    for key in due {
        let flight_key = fetcher.run_key(PageId::AttendanceDetail, &key);
        let try_guard = if schedule.flight.is_running(&flight_key) {
            None
        } else if let Some(tk) = try_key(&key) {
            match schedule.tries.begin(tk, HISTORY_RETRY_MS) {
                Some(guard) => Some(guard),
                // Another caller began the try and started the run between
                // the check above and here: join that run instead of
                // reporting the key as not arrived.
                None if schedule.flight.is_running(&flight_key) => None,
                None => continue,
            }
        } else {
            None
        };
        // Two attempts at most: this run's `has_cache: false` could never be
        // dropped itself, but a droppable automatic run it joined (a watch's
        // cached refresh left waiting off screen) can be, and that fetched
        // nothing — the second attempt starts its own run instead of
        // reporting the key as not arrived and keeping the try for 15 min.
        let mut arrived_key = false;
        let mut cancelled = false;
        for attempt in 0..2 {
            let opts = RunOpts {
                source: RunSource::History,
                user: false,
                has_cache: false,
                priority: None,
            };
            let fetcher_run = fetcher.clone();
            let flow_run = flow.clone();
            let key_run = key.clone();
            let run = schedule
                .flight
                .start(flight_key.clone(), &flow, opts, async move {
                    fetcher_run
                        .schedule()
                        .activity
                        .track("Refreshing class history", &flow_run, async {
                            fetcher_run
                                .clone()
                                .fetch_page(PageId::AttendanceDetail, &key_run, flow_run.clone())
                                .await
                                .map(drop)
                        })
                        .await
                });
            let joined = run.joined;
            match run.result.await {
                Ok(()) => {
                    arrived_key = true;
                    break;
                }
                Err(FlightError::Failed(error)) => {
                    sync_log(
                        "warn",
                        &ui,
                        &flow,
                        "history not fetched",
                        [("course", key.clone()), ("error", error.kind().into())],
                    );
                    break;
                }
                Err(FlightError::Dropped) if joined && attempt == 0 => {}
                Err(FlightError::Dropped) => {
                    // Waited off screen past the queue drop: still this course's one
                    // try in the window, or every screen open re-queues it at once.
                    break;
                }
                Err(FlightError::Cancelled) => {
                    cancelled = true;
                    break;
                }
            }
        }
        if cancelled {
            // The try guard drops unkept: sign-out forgets the try anyway.
            break;
        }
        if let Some(guard) = try_guard {
            guard.keep();
        }
        if arrived_key {
            arrived.push(key);
        }
    }
    sync_log(
        "info",
        &ui,
        &flow,
        "histories fetched",
        [("fetched", arrived.len().to_string()), ("due", count)],
    );
    arrived
}

impl Core {
    /// Fetches ERP's pages in `flow`: semesters first, then the rest through
    /// the queue. Each page gets `page_timeout_ms` once it has a lane (None: the transports'
    /// own timeouts).
    pub async fn sync(
        self: Arc<Self>,
        flow: String,
        kind: SyncKind,
        page_timeout_ms: Option<u64>,
    ) -> SyncResult {
        let source = Arc::new(CoreSource(self.clone()));
        self.sync_with(flow, kind, page_timeout_ms, source).await
    }

    /// Fetches the class histories of `keys` in `flow` (`<src>.histories`, log src `ui.<src>`);
    /// with `semester`, each course at most once per 15 minutes in it. The keys that arrived.
    pub async fn histories_refresh(
        self: Arc<Self>,
        flow: String,
        src: String,
        semester: Option<String>,
        keys: Vec<String>,
    ) -> Vec<String> {
        let fetcher: Arc<dyn PageFetcher> = self;
        histories_refresh_on(&fetcher, flow, src, semester, keys).await
    }
}

/// A line through the app's log, as Kotlin's `Log` wrote it.
fn sync_log<const N: usize>(
    level: &str,
    src: &str,
    flow: &str,
    msg: &str,
    fields: [(&str, String); N],
) {
    let fields: HashMap<String, String> = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    crate::obs::log_event(
        level.into(),
        src.into(),
        Some(flow.into()),
        msg.into(),
        fields,
    );
}

#[cfg(test)]
mod tests;
