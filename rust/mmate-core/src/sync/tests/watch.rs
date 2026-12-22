//! Watches over a fake page on a manual clock; the status machine's rules are tested in
//! `mmate_domain::policy::page_state`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::FutureExt;
use futures::future::BoxFuture;
use futures_lite::future::block_on;

use super::{PageListener, PageWatch, line_fields};
use crate::Core;
use crate::runtime::{ManualClock, Runtime};
use crate::sync::{PageFetcher, RunOpts, Schedule, histories_refresh_on};
use mmate_domain::policy::page_state::{
    PageActivity, PageContent, PageData, PageId, PageSnapshot, PageStatus,
};
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::problem::{Problem, ProblemKind};
use mmate_domain::policy::queue::RunKey;
use mmate_domain::policy::settings_rows::{SettingChange, Settings, TunableKey};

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

fn loading() -> PageStatus {
    PageStatus::Loading { waiting: None }
}

fn stale() -> PageActivity {
    PageActivity::Stale { problem: offline() }
}

#[test]
fn log_fields_match_kotlin() {
    let shown = PageStatus::Ready {
        updated_at: 100,
        count: Some(7),
        flow: "f".into(),
        activity: stale(),
    };
    let fields = line_fields(
        "stale_kept",
        &shown,
        42,
        160,
        &[("error", "Offline".into())],
    );
    let keys: Vec<&str> = fields.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        keys,
        ["state", "kind", "ms", "count", "age_s", "problem", "error"]
    );
    let values: Vec<&str> = fields.iter().map(|(_, value)| value.as_str()).collect();
    assert_eq!(
        values,
        ["stale_kept", "Ready", "42", "7", "60", "Offline", "Offline"]
    );
    let none = line_fields("no_cache", &loading(), 3, 0, &[]);
    assert_eq!(
        none.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
        ["state", "kind", "ms"]
    );
}

// Watches over a lightweight fake PageFetcher (no Core, Store, or Edge).

type CachedReadHook = Box<dyn FnOnce(&str) + Send>;

/// A fake fetcher whose cache and fetch the test sets; a fetch waits for `gate` (when set) and
/// saves what it got, as the real ones do.
struct FakeFetcher {
    schedule: Schedule,
    settings: Arc<Mutex<Settings>>,
    resumed: Mutex<Vec<async_channel::Sender<()>>>,
    saved: Mutex<Option<PageData>>,
    answer: Mutex<Option<PageData>>,
    gate: Mutex<Option<async_channel::Receiver<()>>>,
    on_cached_read: Mutex<Option<CachedReadHook>>,
    fetches: AtomicUsize,
}

impl FakeFetcher {
    fn new(clock: &ManualClock) -> Arc<Self> {
        let settings = Arc::new(Mutex::new(Settings {
            auto_refresh: true,
            ..Settings::default()
        }));
        let settings_read = settings.clone();
        let runtime = Arc::new(Runtime::new(Arc::new(clock.clone())));
        let schedule = Schedule::with_settings(
            runtime,
            Arc::new(|_| {}),
            Arc::new(move || settings_read.lock().unwrap().clone()),
        );
        Arc::new(Self {
            schedule,
            settings,
            resumed: Mutex::default(),
            saved: Mutex::default(),
            answer: Mutex::default(),
            gate: Mutex::default(),
            on_cached_read: Mutex::default(),
            fetches: AtomicUsize::new(0),
        })
    }

    fn set_setting(&self, change: SettingChange) {
        self.settings.lock().unwrap().apply(change);
    }

    fn notify_resumed(&self) {
        self.resumed
            .lock()
            .unwrap()
            .retain(|tx| tx.try_send(()).is_ok());
    }

    fn saved(&self, data: Option<PageData>) {
        *self.saved.lock().unwrap() = data;
    }

    fn answer(&self, updated_at: i64) {
        *self.answer.lock().unwrap() = Some(PageData {
            updated_at,
            count: Some(1),
        });
    }

    /// Fetches wait until the returned sender closes.
    fn gated(&self) -> async_channel::Sender<()> {
        let (open, wait) = async_channel::bounded(1);
        *self.gate.lock().unwrap() = Some(wait);
        open
    }

    fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }
}

impl PageFetcher for FakeFetcher {
    fn schedule(&self) -> &Schedule {
        &self.schedule
    }

    fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    fn selected_semester(&self) -> Option<String> {
        None
    }

    fn on_screen(&self) -> bool {
        false
    }

    fn resumed(&self) -> async_channel::Receiver<()> {
        let (tx, rx) = async_channel::unbounded();
        self.resumed.lock().unwrap().push(tx);
        rx
    }

    fn mark_unattended(&self, _flow: &str, _on: bool) {}

    fn report_background_problem(&self, _problem: Problem) {}

    fn cached_page(&self, _page: &PageId, _item: &str, flow: &str) -> Option<PageData> {
        let hook = self.on_cached_read.lock().unwrap().take();
        if let Some(hook) = hook {
            hook(flow);
        }
        *self.saved.lock().unwrap()
    }

    fn cached_content(&self, _page: &PageId, _item: &str, _flow: &str) -> Option<PageContent> {
        self.saved.lock().unwrap().map(|data| PageContent::Marks {
            data: mmate_domain::erp_pages::ErpInternalMarks {
                semester: None,
                session: None,
                courses: Vec::new(),
                fetched_at_unix: u64::try_from(data.updated_at).unwrap_or(0),
            },
        })
    }

    fn fetch_page(
        self: Arc<Self>,
        _page: PageId,
        _item: &str,
        _flow: String,
    ) -> BoxFuture<'static, Result<PageData, CoreError>> {
        self.fetches.fetch_add(1, Ordering::SeqCst);
        async move {
            let gate = self.gate.lock().unwrap().clone();
            if let Some(gate) = gate {
                gate.recv().await.ok();
            }
            let answer = self.answer.lock().unwrap().ok_or(CoreError::Offline)?;
            *self.saved.lock().unwrap() = Some(answer);
            Ok(answer)
        }
        .boxed()
    }
}

/// Every status, in order.
struct Heard(async_channel::Sender<PageStatus>);

impl PageListener for Heard {
    fn on_snapshot(&self, snapshot: PageSnapshot) {
        self.0.try_send(snapshot.status).unwrap();
    }
}

/// Every full snapshot (status + delta content), in order.
struct HeardSnapshots(async_channel::Sender<PageSnapshot>);

impl PageListener for HeardSnapshots {
    fn on_snapshot(&self, snapshot: PageSnapshot) {
        self.0.try_send(snapshot).unwrap();
    }
}

struct Lab {
    fake: Arc<FakeFetcher>,
    fetcher: Arc<dyn PageFetcher>,
    clock: ManualClock,
}

fn lab() -> Lab {
    let clock = ManualClock::default();
    let fake = FakeFetcher::new(&clock);
    let fetcher: Arc<dyn PageFetcher> = fake.clone();
    Lab {
        fake,
        fetcher,
        clock,
    }
}

impl Lab {
    fn open(&self) -> (Arc<PageWatch>, async_channel::Receiver<PageStatus>) {
        self.open_page(PageId::Marks, "")
    }

    fn open_page(
        &self,
        page: PageId,
        item: &str,
    ) -> (Arc<PageWatch>, async_channel::Receiver<PageStatus>) {
        let (heard, statuses) = async_channel::unbounded();
        let watch = PageWatch::open(
            self.fetcher.clone(),
            "f.open",
            page,
            item,
            Arc::new(Heard(heard)),
        );
        (watch, statuses)
    }

    /// [`Lab::open`], once its fetch holds a lane (it shows Loading a moment before).
    fn open_fetching(&self) -> (Arc<PageWatch>, async_channel::Receiver<PageStatus>) {
        let flight = &self.fake.schedule.flight;
        let marks = self.fake.run_key(PageId::Marks, "");
        let changes = flight.watch_running();
        let opened = self.open();
        while !flight.is_running(&marks) {
            block_on(changes.recv()).unwrap();
        }
        opened
    }

    /// Waits until nothing runs under `key`.
    fn settle(&self, key: &RunKey) {
        let flight = &self.fake.schedule.flight;
        let changes = flight.watch_running();
        while flight.is_running(key) {
            block_on(changes.recv()).unwrap();
        }
    }
}

/// The next status that matches.
fn until(
    statuses: &async_channel::Receiver<PageStatus>,
    wanted: impl Fn(&PageStatus) -> bool,
) -> PageStatus {
    loop {
        let status = block_on(statuses.recv()).unwrap();
        if wanted(&status) {
            return status;
        }
    }
}

fn is_ready_at(updated_at: i64) -> impl Fn(&PageStatus) -> bool {
    move |status| matches!(status, PageStatus::Ready { updated_at: at, activity: PageActivity::Idle, .. } if *at == updated_at)
}

fn is_loading(status: &PageStatus) -> bool {
    matches!(status, PageStatus::Loading { waiting: None })
}

#[test]
fn open_reads_cache_then_fetches_when_none() {
    let lab = lab();
    lab.fake.answer(100);
    let (watch, statuses) = lab.open();
    assert_eq!(watch.key(), "marks//null");
    until(&statuses, is_loading);
    until(&statuses, is_ready_at(100));
    block_on(watch.opened.clone());
    assert_eq!(lab.fake.fetches(), 1);
    assert!(
        lab.fake
            .schedule
            .fetched(&lab.fake.run_key(PageId::Marks, ""))
    );
}

#[test]
fn open_rejoins_running_fetch_without_second_request() {
    let lab = lab();
    lab.fake.answer(100);
    let gate = lab.fake.gated();
    let (first, statuses) = lab.open_fetching();
    until(&statuses, is_loading);
    // The tab goes mid-fetch; the fetch runs on.
    first.stop();
    lab.fake.saved(Some(at(50)));
    let (again, statuses) = lab.open();
    until(&statuses, |s| {
        matches!(
            s,
            PageStatus::Ready {
                activity: PageActivity::Refreshing { .. },
                ..
            }
        )
    });
    gate.close();
    until(&statuses, is_ready_at(100));
    assert_eq!(lab.fake.fetches(), 1);
    block_on(again.opened.clone());
}

#[test]
fn open_within_just_fetched_skips_request() {
    let lab = lab();
    let marks = lab.fake.run_key(PageId::Marks, "");
    lab.fake.answer(100);
    let gate = lab.fake.gated();
    let (first, statuses) = lab.open_fetching();
    until(&statuses, is_loading);
    first.stop();
    gate.close();
    lab.settle(&marks);
    // Shown again: the cache is that fetch's result, so no second request.
    let (again, statuses) = lab.open();
    block_on(again.opened.clone());
    assert_eq!(
        block_on(statuses.recv()).unwrap(),
        PageStatus::Ready {
            updated_at: 100,
            count: Some(1),
            flow: "f.open".into(),
            activity: PageActivity::Idle,
        }
    );
    assert!(statuses.is_empty());
    assert_eq!(lab.fake.fetches(), 1);
    assert!(lab.fake.schedule.fetched(&marks));
}

#[test]
fn resume_fetches_only_when_stale_and_auto_refresh() {
    let lab = lab();
    lab.fake.saved(Some(at(0)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::Marks, ""));
    let (watch, statuses) = lab.open();
    block_on(watch.opened.clone());
    // Fresh at open: nothing fetched. Back 7 h later (PageMaxAge is 6): fetched.
    lab.clock.advance(7 * 3_600_000);
    lab.fake.answer(25_200);
    lab.fake.notify_resumed();
    until(&statuses, is_ready_at(25_200));
    assert_eq!(lab.fake.fetches(), 1);
}

#[test]
fn waiting_text_after_300ms_names_running_page() {
    let lab = lab();
    lab.fake.set_setting(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    let (open, hold) = async_channel::bounded::<()>(1);
    let blocker = lab.fake.schedule.flight.start(
        lab.fake.run_key(PageId::Attendance, ""),
        "f.b",
        RunOpts::default(),
        async move {
            hold.recv().await.ok();
            Ok(at(1))
        },
    );
    lab.fake.answer(100);
    let (_watch, statuses) = lab.open();
    until(&statuses, is_loading);
    lab.clock.wait_for_sleepers(1);
    lab.clock.advance(300);
    assert_eq!(
        until(&statuses, |s| matches!(
            s,
            PageStatus::Loading { waiting: Some(_) }
        )),
        PageStatus::Loading {
            waiting: Some("Waiting for Attendance to finish".into())
        }
    );
    open.close();
    block_on(blocker.result).unwrap();
    until(&statuses, is_loading);
    until(&statuses, is_ready_at(100));
}

#[test]
fn close_stops_all_listener_calls() {
    let lab = lab();
    let marks = lab.fake.run_key(PageId::Marks, "");
    lab.fake.answer(100);
    let gate = lab.fake.gated();
    let (watch, statuses) = lab.open_fetching();
    until(&statuses, is_loading);
    watch.stop();
    gate.close();
    lab.settle(&marks);
    assert!(statuses.is_empty());
    // The fetch still counted: it ran to the end in the queue.
    assert!(lab.fake.schedule.flight.succeeded_within(&marks, 60_000));
}

#[test]
fn cancel_all_turns_loading_into_not_loaded_without_toast() {
    let lab = lab();
    lab.fake.answer(100);
    let _gate = lab.fake.gated();
    let (_watch, statuses) = lab.open_fetching();
    until(&statuses, is_loading);
    lab.fake.schedule.cancel_all();
    let PageStatus::Failed { problem } =
        until(&statuses, |s| matches!(s, PageStatus::Failed { .. }))
    else {
        unreachable!();
    };
    assert_eq!(problem.title, "Couldn't finish loading");
    assert!(!problem.toasts(false));
}

#[test]
fn reload_cache_updates_without_fetching() {
    let lab = lab();
    lab.fake.saved(Some(at(100)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::AttendanceDetail, "CSE1001.theory"));
    let (watch, statuses) = lab.open_page(PageId::AttendanceDetail, "CSE1001.theory");
    block_on(watch.opened.clone());
    until(&statuses, is_ready_at(100));
    assert_eq!(lab.fake.fetches(), 0);

    // Background fetch writes a newer copy; reload_cache picks it up with no ERP fetch.
    lab.fake.saved(Some(at(200)));
    watch.reload_cache("f.cache".into());
    until(&statuses, is_ready_at(200));
    assert_eq!(lab.fake.fetches(), 0);

    // Same timestamp again: no redundant status push and no fetch.
    watch.reload_cache("f.cache2".into());
    assert!(statuses.is_empty());
    assert_eq!(lab.fake.fetches(), 0);
}

#[test]
fn user_refresh_joins_same_watch_auto_fetch_and_promotes_problem() {
    let lab = lab();
    let marks = lab.fake.run_key(PageId::Marks, "");
    let gate = lab.fake.gated();
    // Automatic fetch on open starts (will fail with Offline because no answer is set).
    let (watch, statuses) = lab.open_fetching();
    until(&statuses, is_loading);
    let joined = lab.fake.schedule.flight.watch_joined(&marks);
    let watch_pull = watch.clone();
    let pull = std::thread::spawn(move || {
        block_on(watch_pull.refresh("f.pull".into(), "pull".into(), true))
    });
    block_on(joined.recv()).unwrap();
    gate.close();
    assert_eq!(pull.join().unwrap(), Err(CoreError::Offline));
    let PageStatus::Failed { problem } =
        until(&statuses, |s| matches!(s, PageStatus::Failed { .. }))
    else {
        unreachable!();
    };
    assert!(problem.user_initiated, "user pull promoted the joined run");
    assert!(statuses.is_empty(), "no duplicate status pushes");
    assert_eq!(lab.fake.fetches(), 1);
    block_on(watch.opened.clone());
}

#[test]
fn page_watch_and_history_sync_share_one_in_flight_request_and_refetch_after() {
    let lab = lab();
    let key = lab.fake.run_key(PageId::AttendanceDetail, "CSE1001.theory");

    // 1) History sync starts first (gated); PageWatch opens and joins the single request.
    lab.fake.answer(100);
    let gate = lab.fake.gated();
    let changes = lab.fake.schedule.flight.watch_running();
    let fetcher_sync = lab.fetcher.clone();
    let history_thread = std::thread::spawn(move || {
        block_on(histories_refresh_on(
            &fetcher_sync,
            "f.hist".into(),
            "attendance".into(),
            None,
            vec!["CSE1001.theory".into()],
        ))
    });
    while !lab.fake.schedule.flight.is_running(&key) {
        block_on(changes.recv()).unwrap();
    }
    let joined = lab.fake.schedule.flight.watch_joined(&key);
    let (watch, statuses) = lab.open_page(PageId::AttendanceDetail, "CSE1001.theory");
    until(&statuses, is_loading);
    block_on(joined.recv()).unwrap();
    gate.close();
    assert_eq!(history_thread.join().unwrap(), vec!["CSE1001.theory"]);
    until(&statuses, is_ready_at(100));
    block_on(watch.opened.clone());
    assert_eq!(lab.fake.fetches(), 1);

    // 2) Immediately after it finished (0 ms elapsed), user reload makes a new request;
    // a concurrent history sync joins it so still only one new ERP request runs.
    lab.fake.answer(200);
    let gate2 = lab.fake.gated();
    let changes2 = lab.fake.schedule.flight.watch_running();
    let watch_ref = watch.clone();
    let reload_thread = std::thread::spawn(move || {
        block_on(watch_ref.refresh("f.btn".into(), "button".into(), true))
    });
    while !lab.fake.schedule.flight.is_running(&key) {
        block_on(changes2.recv()).unwrap();
    }
    let joined2 = lab.fake.schedule.flight.watch_joined(&key);
    let fetcher_sync2 = lab.fetcher.clone();
    let history_thread2 = std::thread::spawn(move || {
        block_on(histories_refresh_on(
            &fetcher_sync2,
            "f.hist2".into(),
            "attendance".into(),
            None,
            vec!["CSE1001.theory".into()],
        ))
    });
    block_on(joined2.recv()).unwrap();
    gate2.close();
    reload_thread.join().unwrap().unwrap();
    assert_eq!(history_thread2.join().unwrap(), vec!["CSE1001.theory"]);
    until(&statuses, is_ready_at(200));
    assert_eq!(lab.fake.fetches(), 2);

    // 3) Immediately after that finishes, another user reload makes a third request.
    lab.fake.answer(300);
    *lab.fake.gate.lock().unwrap() = None;
    block_on(
        watch
            .clone()
            .refresh("f.btn2".into(), "button".into(), true),
    )
    .unwrap();
    until(&statuses, is_ready_at(300));
    assert_eq!(lab.fake.fetches(), 3);
}

// Every ERP request goes through the queue (`Core::page`), whoever asks.

use crate::test_erp::signed_in;

fn watch(core: &Arc<Core>, page: PageId) -> (Arc<PageWatch>, async_channel::Receiver<PageStatus>) {
    watch_item(core, page, "")
}

fn watch_item(
    core: &Arc<Core>,
    page: PageId,
    item: &str,
) -> (Arc<PageWatch>, async_channel::Receiver<PageStatus>) {
    let (heard, statuses) = async_channel::unbounded();
    let watch = core
        .clone()
        .page_watch("f.open".into(), page, item.into(), Arc::new(Heard(heard)));
    (watch, statuses)
}

fn is_ready(status: &PageStatus) -> bool {
    matches!(status, PageStatus::Ready { .. })
}

#[test]
fn grades_watch_reads_results_envelope_and_refuses_fetch() {
    // Grades swapped to the bridge record (fees/notices pattern):
    // with no stored current term the watch reads nothing (never
    // the legacy grades cache), a real account's fetch refuses by
    // spec name until the Phase F transport lands, and a stored
    // envelope serves its per-semester summaries as the count.
    let clock = ManualClock::default();
    let (core, _erp) = signed_in("grades-watch", &clock);
    assert!(super::cached_with_content(&PageId::Grades, &core, "f", "").is_none());
    let err = block_on(super::fetch_with_content(
        PageId::Grades,
        core.clone(),
        "f".into(),
        String::new(),
    ))
    .unwrap_err();
    assert_eq!(
        err,
        CoreError::Other {
            reason: "erp transport not wired yet: results".into(),
        }
    );

    let term = erp_proto::term::TermKey::new("2026-27", "Semester 3").unwrap();
    core.erp_store_current_term(crate::erp_bridge::cache_io::CacheNamespace::Real, &term)
        .unwrap();
    let summary = |sgpa: f32, cgpa: f32| erp_proto::types::ResultSummary {
        session: Some("2025-26".into()),
        section: None,
        registered_courses: Some(6),
        failed_courses: Some(0),
        registered_credits: Some(22.0),
        earned_credits: Some(22.0),
        sgpa: Some(sgpa),
        cgpa: Some(cgpa),
        result_date: None,
    };
    let results = erp_proto::types::ResultData {
        semester: Some("Semester 3".into()),
        session: Some("2026-27".into()),
        courses: Vec::new(),
        sgpa: Some(8.71),
        cgpa: Some(8.56),
        summaries: vec![summary(8.42, 8.42), summary(8.71, 8.56)],
        fetched_at_unix: 1_700_000_000,
    };
    let generation = core
        .erp_cache_reserve_generation(crate::erp_bridge::cache_io::CacheNamespace::Real)
        .unwrap();
    core.erp_cache_store(
        crate::erp_bridge::cache_io::CacheNamespace::Real,
        &erp_proto::pagespec::RESULTS,
        &erp_proto::pagespec::Query::for_term(&term),
        generation,
        results.fetched_at_unix,
        &results,
    )
    .unwrap();
    let (data, content) =
        super::cached_with_content(&PageId::Grades, &core, "f", "").expect("seeded results");
    assert_eq!(data.updated_at, 1_700_000_000);
    // Summaries are the rows (the history); no course rows exist.
    assert_eq!(data.count, Some(2));
    let PageContent::Grades { data } = content else {
        panic!("grades content");
    };
    assert_eq!(data.cgpa, Some(8.56));
    assert_eq!(data.summaries.len(), 2);
    assert!(data.is_published);
}

/// Each spec is a [`PageId`] row's one request, or listed here with why it has no row of its own.
#[test]
fn every_spec_has_a_page_row_or_a_reason() {
    let without_row = [
        // The semester list: read with the timetable's machine, not a page on screen.
        page_client::spec::SEMESTERS.name,
        // Pages with arguments, reached through a row's item: AttendanceDetail.
        page_client::spec::FULL_ATTENDANCE.name,
        // Grades swapped to the bridge record: its row reads the
        // ERP envelope, not these legacy specs; they stay listed
        // until page-client drops them.
        page_client::spec::GRADES.name,
        page_client::spec::GRADE_HISTORY.name,
        // The legacy course page: MITAOE has no LMS, so no row reads these
        // specs any more; they stay listed until page-client drops them.
        page_client::spec::COURSE_PAGE_COURSES.name,
        page_client::spec::COURSE_PAGE_CLASSES.name,
        page_client::spec::COURSE_PAGE_DETAIL.name,
        // The legacy outing pages: MITAOE has no general/weekend outing, so
        // no row reads these specs any more; they stay listed until
        // page-client drops them.
        page_client::spec::GENERAL_OUTING.name,
        page_client::spec::WEEKEND_OUTING.name,
        page_client::spec::VACATION_OUTING.name,
        // One course's breakdown: no bridge record, and the grades
        // screen is results display-only now.
        page_client::spec::GRADE_DETAILS.name,
        // No row reads the mentor spec any more: the profile page
        // swapped to the bridge record (redacted subset, no mentor
        // surface) and mentor has no bridge record yet; the spec
        // stays listed until page-client drops it.
        page_client::spec::MENTOR.name,
        // Profile swapped to the bridge record: its row reads the
        // ERP envelope, not this legacy spec; the spec stays listed
        // until page-client drops it.
        page_client::spec::PROFILE.name,
        // Timetable swapped to the bridge record: its row reads the
        // ERP envelope, not this legacy spec; the spec stays listed
        // until page-client drops it.
        page_client::spec::TIMETABLE.name,
        // Exams swapped to the bridge record: its row reads the
        // ERP envelope, not this legacy spec; the spec stays listed
        // until page-client drops it.
        page_client::spec::EXAM_SCHEDULE.name,
        // Attendance swapped to the bridge record: its row reads
        // the ERP envelope, not this legacy spec; the spec stays
        // listed until page-client drops it.
        page_client::spec::ATTENDANCE.name,
        // Marks swapped to the bridge record: its row reads the
        // ERP envelope, not this legacy spec; the spec stays listed
        // until page-client drops it.
        page_client::spec::MARKS.name,
        // Calendar swapped to the clean merged record: its row
        // reads the bridge envelopes, not this legacy spec.
        page_client::spec::ACADEMIC_CALENDAR.name,
    ];
    for name in page_client::spec::names() {
        assert_ne!(
            super::of_spec(name).is_some(),
            without_row.contains(&name),
            "{name}: give it a PageId row, or list it here with why not"
        );
    }
}

#[test]
fn delta_snapshots_send_content_only_when_version_changes() {
    let lab = lab();
    lab.fake.saved(Some(at(50)));
    lab.fake.answer(100);
    let gate = lab.fake.gated();
    let (tx, snapshots) = async_channel::unbounded();
    let watch = PageWatch::open(
        lab.fetcher.clone(),
        "f.open",
        PageId::Marks,
        "",
        Arc::new(HeardSnapshots(tx)),
    );

    // 1) Initial cached push delivers content for updated_at = 50.
    let first = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        first.status,
        PageStatus::Ready {
            updated_at: 50,
            activity: PageActivity::Idle,
            ..
        }
    ));
    assert!(matches!(
        first.content,
        Some(PageContent::Marks { ref data }) if data.fetched_at_unix == 50
    ));

    // 2) Refreshing while cache is unchanged omits content (delta None).
    let refreshing = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        refreshing.status,
        PageStatus::Ready {
            updated_at: 50,
            activity: PageActivity::Refreshing { .. },
            ..
        }
    ));
    assert!(refreshing.content.is_none());

    // 3) Fetch completes with updated_at = 100 -> delivers new content.
    gate.close();
    let fresh = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        fresh.status,
        PageStatus::Ready {
            updated_at: 100,
            activity: PageActivity::Idle,
            ..
        }
    ));
    assert!(matches!(
        fresh.content,
        Some(PageContent::Marks { ref data }) if data.fetched_at_unix == 100
    ));
    block_on(watch.opened.clone());

    // 4) Failed refresh keeps cache and sends Stale with content: None.
    *lab.fake.answer.lock().unwrap() = None;
    *lab.fake.gate.lock().unwrap() = None;
    assert_eq!(
        block_on(watch.clone().refresh("f.fail".into(), "pull".into(), true)),
        Err(CoreError::Offline)
    );
    let refreshing2 = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        refreshing2.status,
        PageStatus::Ready {
            updated_at: 100,
            activity: PageActivity::Refreshing { .. },
            ..
        }
    ));
    assert!(refreshing2.content.is_none());
    let stale = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        stale.status,
        PageStatus::Ready {
            updated_at: 100,
            activity: PageActivity::Stale { .. },
            ..
        }
    ));
    assert!(stale.content.is_none());

    // 5) reload_cache with newer timestamp (200) delivers new content.
    lab.fake.saved(Some(at(200)));
    watch.reload_cache("f.reload".into());
    let reloaded = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        reloaded.status,
        PageStatus::Ready {
            updated_at: 200,
            activity: PageActivity::Idle,
            ..
        }
    ));
    assert!(matches!(
        reloaded.content,
        Some(PageContent::Marks { ref data }) if data.fetched_at_unix == 200
    ));
}

#[test]
fn listener_callback_may_reenter_watch_without_deadlocking() {
    let lab = lab();
    lab.fake.saved(Some(at(50)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::Marks, ""));

    let watch_slot: Arc<Mutex<Option<Arc<PageWatch>>>> = Arc::default();
    let (done_tx, done_rx) = async_channel::bounded(1);

    struct Reentrant {
        watch: Arc<Mutex<Option<Arc<PageWatch>>>>,
        done: async_channel::Sender<()>,
    }

    impl PageListener for Reentrant {
        fn on_snapshot(&self, _snapshot: PageSnapshot) {
            if let Some(watch) = self.watch.lock().unwrap().as_ref() {
                watch.shown(true);
                watch.stop();
            }
            let _ = self.done.try_send(());
        }
    }

    let watch = PageWatch::open(
        lab.fetcher.clone(),
        "f.reenter",
        PageId::Marks,
        "",
        Arc::new(Reentrant {
            watch: watch_slot.clone(),
            done: done_tx,
        }),
    );
    *watch_slot.lock().unwrap() = Some(watch.clone());
    block_on(done_rx.recv()).unwrap();
    // If WatchState had been held across on_snapshot, calling shown()/stop() above would deadlock.
    watch.stop();
}

#[test]
fn superseded_driver_does_not_overwrite_newer_refresh_or_data() {
    let lab = lab();
    lab.fake.saved(Some(at(50)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::Marks, ""));
    let (watch, statuses) = lab.open();
    block_on(watch.opened.clone());
    assert!(matches!(
        block_on(statuses.recv()).unwrap(),
        PageStatus::Ready {
            updated_at: 50,
            activity: PageActivity::Idle,
            ..
        }
    ));

    // Start an external run R1 that Driver 1 joins, so Driver 1 must read the cache unlocked on
    // completion.
    let (r1_open, r1_wait) = async_channel::bounded::<()>(1);
    let fake_r1 = lab.fake.clone();
    let _ext = lab.fake.schedule.flight.start(
        lab.fake.run_key(PageId::Marks, ""),
        "f.ext1",
        RunOpts::default(),
        async move {
            let _ = r1_wait.recv().await;
            fake_r1.saved(Some(at(100)));
            Ok(())
        },
    );

    // Pause Driver 1 inside its unlocked cache read after R1 completes.
    let (entered_tx, entered_rx) = std::sync::mpsc::channel::<()>();
    let (release_tx, release_rx) = std::sync::mpsc::channel::<()>();
    *lab.fake.on_cached_read.lock().unwrap() = Some(Box::new(move |flow| {
        if flow == "f.ext1" {
            let _ = entered_tx.send(());
            let _ = release_rx.recv();
        }
    }));

    let d1_watch = watch.clone();
    let d1 =
        std::thread::spawn(move || block_on(d1_watch.refresh("f.d1".into(), "pull".into(), true)));
    // Wait until Driver 1 has moved the watch to Refreshing.
    assert!(matches!(
        block_on(statuses.recv()).unwrap(),
        PageStatus::Ready {
            updated_at: 50,
            activity: PageActivity::Refreshing { .. },
            ..
        }
    ));

    // Finish R1 so Driver 1 enters its unlocked cache read and pauses there.
    r1_open.close();
    entered_rx.recv().unwrap();

    // While Driver 1 is paused in disk read, Driver 2 starts a brand-new fetch R2 (updated_at=200).
    let r2_gate = lab.fake.gated();
    lab.fake.answer(200);
    let d2_watch = watch.clone();
    let d2 =
        std::thread::spawn(move || block_on(d2_watch.refresh("f.d2".into(), "pull".into(), true)));
    // Wait for Driver 2 to start R2 (fetch count becomes 1).
    while lab.fake.fetches() == 0 {
        std::thread::yield_now();
    }

    // Release Driver 1's disk read while R2 is still in flight: Driver 1 must NOT overwrite
    // Driver 2's Refreshing status with Idle(100).
    let _ = release_tx.send(());
    d1.join().unwrap().unwrap();
    assert!(
        matches!(
            watch.status(),
            PageStatus::Ready {
                activity: PageActivity::Refreshing { .. },
                ..
            }
        ),
        "stale Driver 1 clobbered Driver 2's Refreshing status: {:?}",
        watch.status()
    );

    // Finish R2 and verify Driver 2 lands updated_at = 200.
    r2_gate.close();
    d2.join().unwrap().unwrap();
    assert!(
        matches!(
            watch.status(),
            PageStatus::Ready {
                updated_at: 200,
                activity: PageActivity::Idle,
                ..
            }
        ),
        "expected Driver 2's updated_at=200, got {:?}",
        watch.status()
    );
    watch.stop();
}

#[test]
fn erp_fees_and_notices_read_bridge_envelopes_and_refuse_fetch() {
    // Watch increment: fees/notices rows read the bridge cache
    // envelopes (identity-gated namespaces); with nothing stored the
    // watch reads nothing, and a real account's fetch refuses by
    // name until the Phase F session transport lands — never mock
    // data, never a legacy-shaped stand-in, never a silent re-login.
    let clock = ManualClock::default();
    let (core, _erp) = signed_in("erp-watch-rows", &clock);
    for page in [PageId::Fees, PageId::Notices] {
        assert!(super::row(&page).is_some(), "{page:?}");
        assert!(super::cached_with_content(&page, &core, "f", "").is_none());
        let err = block_on(super::fetch_with_content(
            page.clone(),
            core.clone(),
            "f".into(),
            String::new(),
        ))
        .unwrap_err();
        assert_eq!(
            err,
            CoreError::Other {
                reason: format!("erp transport not wired yet: {}", page.name()),
            }
        );
    }

    // A stored envelope (as the sweep will write it, or demo seeding
    // writes the demo mirror) is what the watch serves, stamp and
    // all; the fetch refusal above must not have cleared it.
    let fees = erp_proto::types::FeeStatus {
        kind: erp_proto::types::FeeKind::Academic,
        rows: Vec::new(),
        installments: Vec::new(),
        fetched_at_unix: 1_700_000_000,
    };
    let generation = core
        .erp_cache_reserve_generation(crate::erp_bridge::cache_io::CacheNamespace::Real)
        .unwrap();
    core.erp_cache_store(
        crate::erp_bridge::cache_io::CacheNamespace::Real,
        &erp_proto::pagespec::FEES,
        &erp_proto::pagespec::Query::NONE,
        generation,
        fees.fetched_at_unix,
        &fees,
    )
    .unwrap();
    let (data, content) =
        super::cached_with_content(&PageId::Fees, &core, "f", "").expect("seeded fees envelope");
    assert_eq!(data.updated_at, 1_700_000_000);
    assert_eq!(data.count, Some(0));
    assert!(matches!(content, PageContent::Fees { .. }));

    // Timetable (swapped off the legacy row): term-scoped, so with
    // no stored current term the watch reads nothing and the fetch
    // refuses by name; once the term is stored (demo seeding today,
    // session discovery in Phase F) the envelope under it is served.
    assert!(super::cached_with_content(&PageId::Timetable, &core, "f", "").is_none());
    let err = block_on(super::fetch_with_content(
        PageId::Timetable,
        core.clone(),
        "f".into(),
        String::new(),
    ))
    .unwrap_err();
    assert_eq!(
        err,
        CoreError::Other {
            reason: "erp transport not wired yet: timetable".into(),
        }
    );
    let term = erp_proto::term::TermKey::new("2026-27", "Sem 5").unwrap();
    core.erp_store_current_term(crate::erp_bridge::cache_io::CacheNamespace::Real, &term)
        .unwrap();
    let timetable = (erp_proto::pagespec::TIMETABLE.parse)(
        include_str!("../../../../erp-proto/fixtures/timetable.html"),
        1_700_000_000,
    )
    .unwrap();
    core.erp_cache_store(
        crate::erp_bridge::cache_io::CacheNamespace::Real,
        &erp_proto::pagespec::TIMETABLE,
        &erp_proto::pagespec::Query::for_term(&term),
        generation,
        timetable.fetched_at_unix,
        &timetable,
    )
    .unwrap();
    let (data, content) = super::cached_with_content(&PageId::Timetable, &core, "f", "")
        .expect("seeded timetable envelope");
    assert_eq!(data.updated_at, 1_700_000_000);
    assert_eq!(data.count, Some(4));
    assert!(matches!(content, PageContent::Timetable { .. }));
    // Agenda days build from the clean slots alone (Mon 2026-11-09
    // is epoch day 20 766): held classes, no calendar mark invented.
    let days = core.timetable_days("f".into(), 20_766, 1);
    assert_eq!(days.len(), 1);
    assert!(!days[0].classes.is_empty());
    assert!(days[0].mark.is_none());
}

#[test]
fn dropped_driver_still_settles_the_status() {
    // A task-driven refresh drives the status and a pull joins the same run;
    // then the driver task is dropped mid-run (its caller cancelled it). The
    // joiner only returns the outcome, so without a takeover nobody applies
    // the terminal event and the page spins in Refreshing forever.
    let lab = lab();
    lab.fake.saved(Some(at(50)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::Marks, ""));
    let (watch, statuses) = lab.open();
    block_on(watch.opened.clone());
    until(&statuses, is_ready_at(50));

    lab.fake.answer(200);
    let gate = lab.fake.gated();
    let driver_watch = watch.clone();
    let driver = lab.fake.schedule.runtime.spawn("f.driver", async move {
        let _ = driver_watch
            .refresh("f.driver".into(), "button".into(), false)
            .await;
    });
    while !watch.watching() {
        std::thread::yield_now();
    }
    let marks = lab.fake.run_key(PageId::Marks, "");
    let joined = lab.fake.schedule.flight.watch_joined(&marks);
    let watch_pull = watch.clone();
    let pull = std::thread::spawn(move || {
        block_on(watch_pull.refresh("f.pull".into(), "pull".into(), true))
    });
    block_on(joined.recv()).unwrap();
    drop(driver);
    while watch.watching() {
        std::thread::yield_now();
    }
    gate.close();
    pull.join().unwrap().unwrap();
    until(&statuses, is_ready_at(200));
    assert_eq!(lab.fake.fetches(), 1);
    watch.stop();
}

#[test]
fn older_content_never_rides_a_newer_status() {
    // A stale fetch finishing after a newer copy landed (or a cache reload
    // behind the shown version): its content must not be attached to the
    // newer status, or the screen draws old data under the new version and
    // that version is marked delivered, suppressing the right content.
    let lab = lab();
    lab.fake.saved(Some(at(100)));
    lab.fake
        .schedule
        .mark_fetched(&lab.fake.run_key(PageId::Marks, ""));
    let (tx, snapshots) = async_channel::unbounded();
    let watch = PageWatch::open(
        lab.fetcher.clone(),
        "f.open",
        PageId::Marks,
        "",
        Arc::new(HeardSnapshots(tx)),
    );
    block_on(watch.opened.clone());
    let first = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        first.content,
        Some(PageContent::Marks { ref data }) if data.fetched_at_unix == 100
    ));

    let ready100 = PageStatus::Ready {
        updated_at: 100,
        count: Some(1),
        flow: "f".into(),
        activity: PageActivity::Idle,
    };
    let content_at = |updated_at: i64| {
        Some(PageContent::Marks {
            data: mmate_domain::erp_pages::ErpInternalMarks {
                semester: None,
                session: None,
                courses: Vec::new(),
                fetched_at_unix: u64::try_from(updated_at).unwrap_or(0),
            },
        })
    };
    {
        let mut state = watch.lock();
        watch.enqueue(
            &mut state,
            ready100.clone(),
            Some("other".into()),
            content_at(50),
            Some(50),
        );
    }
    let stale = block_on(snapshots.recv()).unwrap();
    assert!(
        stale.content.is_none(),
        "older content attached to the newer status: {:?}",
        stale.content
    );
    // The matching version still attaches (the semester tag moved).
    {
        let mut state = watch.lock();
        watch.enqueue(
            &mut state,
            ready100,
            Some("other".into()),
            content_at(100),
            Some(100),
        );
    }
    let fresh = block_on(snapshots.recv()).unwrap();
    assert!(matches!(
        fresh.content,
        Some(PageContent::Marks { ref data }) if data.fetched_at_unix == 100
    ));
    watch.stop();
}
