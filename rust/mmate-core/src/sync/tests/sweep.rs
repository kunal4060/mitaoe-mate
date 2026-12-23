use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use futures::FutureExt;
use futures::future::BoxFuture;
use futures_lite::future::{block_on, poll_once};

use super::*;
use crate::runtime::{Clock, ManualClock, Runtime};
use crate::sync::Schedule;
use mmate_domain::activity::TrackEnd;
use mmate_domain::policy::page_state::PageData;
use mmate_domain::policy::problem::Problem;
use mmate_domain::policy::settings_rows::{SettingChange, Settings};

struct FakeFetcher {
    schedule: Schedule,
    settings: Arc<Mutex<Settings>>,
    on_screen: AtomicBool,
    unattended: Mutex<HashSet<String>>,
    problems: Mutex<Vec<Problem>>,
    cached: Mutex<HashMap<String, PageData>>,
    fetched_ids: Mutex<Vec<String>>,
    page_result: Mutex<Result<(), CoreError>>,
    page_advance_ms: Mutex<u64>,
    page_gate: Mutex<Option<(async_channel::Sender<()>, async_channel::Receiver<()>)>>,
    clock: ManualClock,
    semester: Mutex<Option<String>>,
    calendar_calls: AtomicUsize,
    erp_sweeps: AtomicUsize,
    page_fetches: Mutex<HashMap<PageId, usize>>,
}

impl FakeFetcher {
    fn new(clock: ManualClock) -> Arc<Self> {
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
            on_screen: AtomicBool::new(true),
            unattended: Mutex::default(),
            problems: Mutex::default(),
            cached: Mutex::default(),
            fetched_ids: Mutex::default(),
            page_result: Mutex::new(Ok(())),
            page_advance_ms: Mutex::new(0),
            page_gate: Mutex::default(),
            clock,
            semester: Mutex::new(Some("SEM1".into())),
            calendar_calls: AtomicUsize::new(0),
            erp_sweeps: AtomicUsize::new(0),
            page_fetches: Mutex::default(),
        })
    }

    fn set_setting(&self, change: SettingChange) {
        self.settings.lock().unwrap().apply(change);
    }

    fn set_shown(&self, on: bool) {
        self.on_screen.store(on, Ordering::SeqCst);
    }

    fn has_unattended(&self) -> bool {
        !self.unattended.lock().unwrap().is_empty()
    }

    fn problems(&self) -> Vec<Problem> {
        self.problems.lock().unwrap().clone()
    }

    fn set_cached(&self, id: &str, updated_at: i64) {
        self.cached.lock().unwrap().insert(
            id.into(),
            PageData {
                updated_at,
                count: None,
            },
        );
    }

    fn set_page_result(&self, res: Result<(), CoreError>) {
        *self.page_result.lock().unwrap() = res;
    }

    fn set_page_duration_ms(&self, ms: u64) {
        *self.page_advance_ms.lock().unwrap() = ms;
    }

    fn fetched_ids(&self) -> Vec<String> {
        self.fetched_ids.lock().unwrap().clone()
    }

    fn calendar_calls(&self) -> usize {
        self.calendar_calls.load(Ordering::SeqCst)
    }

    fn erp_sweeps(&self) -> usize {
        self.erp_sweeps.load(Ordering::SeqCst)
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
        self.semester.lock().unwrap().clone()
    }

    fn on_screen(&self) -> bool {
        self.on_screen.load(Ordering::SeqCst)
    }

    fn resumed(&self) -> async_channel::Receiver<()> {
        async_channel::bounded(1).1
    }

    fn mark_unattended(&self, flow: &str, on: bool) {
        let mut set = self.unattended.lock().unwrap();
        if on {
            set.insert(flow.to_owned());
        } else {
            set.remove(flow);
        }
    }

    fn report_background_problem(&self, problem: Problem) {
        self.problems.lock().unwrap().push(problem);
    }

    fn cached_page(&self, page: &PageId, _item: &str, _flow: &str) -> Option<PageData> {
        self.cached.lock().unwrap().get(page.name()).copied()
    }

    fn cached_semesters_at(&self, _flow: &str) -> Option<i64> {
        self.cached
            .lock()
            .unwrap()
            .get("semesters")
            .map(|data| data.updated_at)
    }

    fn fetch_semesters(
        self: Arc<Self>,
        _flow: String,
    ) -> BoxFuture<'static, Result<(), CoreError>> {
        async move {
            self.fetched_ids.lock().unwrap().push("semesters".into());
            let gate = self.page_gate.lock().unwrap().take();
            if let Some((entered, release)) = gate {
                let _ = entered.send(()).await;
                let _ = release.recv().await;
            }
            let advance = *self.page_advance_ms.lock().unwrap();
            if advance > 0 {
                self.clock.advance(advance);
            }
            self.page_result.lock().unwrap().clone()
        }
        .boxed()
    }

    fn erp_sweep_background(
        self: Arc<Self>,
        _flow: String,
    ) -> BoxFuture<'static, Result<(), CoreError>> {
        async move {
            self.erp_sweeps.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
        .boxed()
    }

    fn fetch_page(
        self: Arc<Self>,
        page: PageId,
        _item: &str,
        _flow: String,
    ) -> BoxFuture<'static, Result<PageData, CoreError>> {
        async move {
            // Counted when the fetch actually runs, not when its future is
            // built: a sweep step that joins another caller's run builds
            // this future and drops it unpolled, and must not count as a
            // second request for the page.
            *self
                .page_fetches
                .lock()
                .unwrap()
                .entry(page.clone())
                .or_default() += 1;
            match page {
                PageId::Calendar => {
                    self.calendar_calls.fetch_add(1, Ordering::SeqCst);
                    Ok(PageData {
                        updated_at: self.clock.now_ms() / 1000,
                        count: Some(4),
                    })
                }
                _ => {
                    self.fetched_ids
                        .lock()
                        .unwrap()
                        .push(page.name().to_owned());
                    let gate = self.page_gate.lock().unwrap().take();
                    if let Some((entered, release)) = gate {
                        let _ = entered.send(()).await;
                        let _ = release.recv().await;
                    }
                    let advance = *self.page_advance_ms.lock().unwrap();
                    if advance > 0 {
                        self.clock.advance(advance);
                    }
                    self.page_result.lock().unwrap().clone()?;
                    Ok(PageData {
                        updated_at: 999,
                        count: Some(1),
                    })
                }
            }
        }
        .boxed()
    }
}

struct Lab {
    fake: Arc<FakeFetcher>,
    fetcher: Arc<dyn PageFetcher>,
    clock: ManualClock,
}

fn lab() -> Lab {
    let clock = ManualClock::default();
    // Start well past epoch so cached updated_at values are positive.
    clock.advance(100 * 3_600_000);
    let fake = FakeFetcher::new(clock.clone());
    let fetcher: Arc<dyn PageFetcher> = fake.clone();
    Lab {
        fake,
        fetcher,
        clock,
    }
}

/// Advances the clock through every `QUIET_MS` sleep until `done` completes.
fn drain_sweep(clock: &ManualClock, mut done: oneshot::Receiver<Step>) -> Step {
    // Capped by wall time, not iterations: a sweep over the real core
    // (file I/O and parsing on the runtime's one worker) needs longer
    // than 10_000 busy yields, which burned out in ~20 ms and reported
    // a healthy sweep as never finishing. A sweep that truly never
    // finishes still fails the test instead of hanging it.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if let Some(end) = block_on(poll_once(&mut done)) {
            return end.unwrap();
        }
        if std::time::Instant::now() >= deadline {
            panic!("sweep did not finish");
        }
        if clock.sleepers() > 0 {
            clock.advance(QUIET_MS);
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

#[test]
fn sweep_waits_for_quiet_and_idle_activity() {
    let lab = lab();
    let active = lab
        .fake
        .schedule
        .activity
        .start("f.user", "Refreshing attendance");
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    let mut done = lab.fake.schedule.sweep.wait_done();

    // While user activity is running, advancing past QUIET_MS does not trigger the first page.
    lab.clock.advance(QUIET_MS);
    assert!(block_on(poll_once(&mut done)).is_none());
    assert!(lab.fake.fetched_ids().is_empty());

    // Once activity ends, the sweep enters the QUIET_MS sleep.
    lab.fake.schedule.activity.end(active, TrackEnd::Done);
    lab.clock.wait_for_sleepers(1);
    lab.clock.advance(QUIET_MS - 1);
    assert!(block_on(poll_once(&mut done)).is_none());
    assert!(lab.fake.fetched_ids().is_empty());

    // Reaching QUIET_MS runs each page and the calendar refresh.
    lab.clock.advance(1);
    assert_eq!(drain_sweep(&lab.clock, done), Step::Continue);
    assert_eq!(lab.fake.fetched_ids(), vec!["semesters"]);
    assert_eq!(lab.fake.calendar_calls(), 1);
}

#[test]
fn sweep_stops_when_app_leaves_while_activity_never_idles() {
    let lab = lab();
    let active = lab
        .fake
        .schedule
        .activity
        .start("f.user", "Refreshing attendance");
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    let done = lab.fake.schedule.sweep.wait_done();
    lab.clock.wait_for_sleepers(1);
    // The activity never ends, but the app leaving must still stop the
    // sweep instead of leaving it (and every later sweep) blocked on idle.
    lab.fake.set_shown(false);
    lab.clock.advance(QUIET_MS);
    assert_eq!(
        block_on(done).unwrap(),
        Step::Stop("app left or auto refresh off".into())
    );
    assert!(lab.fake.fetched_ids().is_empty());
    lab.fake.schedule.activity.end(active, TrackEnd::Done);
}

#[test]
fn sweep_stops_at_first_failure_slow_or_dropped() {
    // 1) Failure: the legacy candidate's failure skips the calendar
    // but must not stop the ERP bridge sweep behind it; the final
    // verdict still reports the failure, and toasts only when enabled.
    {
        let lab = lab();
        lab.fake.set_page_result(Err(CoreError::Offline));
        lab.fake
            .set_setting(SettingChange::ShowBackgroundErrors { value: true });
        assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
        let done = lab.fake.schedule.sweep.wait_done();
        let end = drain_sweep(&lab.clock, done);
        assert!(
            matches!(&end, Step::Stop(reason) if reason.contains("failed: Offline")),
            "{end:?}"
        );
        assert_eq!(lab.fake.fetched_ids(), vec!["semesters"]);
        assert_eq!(lab.fake.calendar_calls(), 0);
        assert_eq!(
            lab.fake.erp_sweeps(),
            1,
            "ERP sweep ran despite the legacy candidate failing"
        );
        let problems = lab.fake.problems();
        assert_eq!(problems.len(), 1);
        assert!(!problems[0].user_initiated);
    }

    // 2) Slow page: page succeeds but exceeds SlowPage; stops before remaining pages.
    {
        let lab = lab();
        let slow_page_s = u64::try_from(lab.fake.settings().tunable(TunableKey::SlowPage)).unwrap();
        lab.fake.set_page_duration_ms(slow_page_s * 1000 + 1);
        assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
        let done = lab.fake.schedule.sweep.wait_done();
        lab.clock.wait_for_sleepers(1);
        lab.clock.advance(QUIET_MS);
        let end = block_on(done).unwrap();
        assert!(
            matches!(&end, Step::Stop(reason) if reason.starts_with("network is slow")),
            "{end:?}"
        );
        assert_eq!(lab.fake.fetched_ids(), vec!["semesters"]);
        assert_eq!(lab.fake.calendar_calls(), 0);
        assert_eq!(
            lab.fake.erp_sweeps(),
            0,
            "slow link stops the ERP sweep too"
        );
    }

    // 3) Dropped: lane held past QueueDrop for a cached page -> stops without background toast.
    {
        let lab = lab();
        lab.fake
            .set_setting(SettingChange::ShowBackgroundErrors { value: true });
        lab.fake.set_setting(SettingChange::Tunable {
            key: TunableKey::FetchLanesMax,
            value: Some(1),
        });
        // Semesters are due only weekly; cache them 8 days old.
        let stale_at = lab.clock.now_ms() / 1000 - 8 * 86_400;
        for candidate in SWEEP_CANDIDATES {
            lab.fake.set_cached(candidate.id(), stale_at);
        }
        let (release, hold) = async_channel::bounded::<()>(1);
        let blocker = lab.fake.schedule.flight.start(
            RunKey::Page {
                page: PageId::Profile,
                item: String::new(),
                semester: Some("SEM1".into()),
            },
            "f.hold",
            RunOpts::default(),
            async move {
                let _ = hold.recv().await;
                Ok(())
            },
        );
        assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
        let done = lab.fake.schedule.sweep.wait_done();
        lab.clock.wait_for_sleepers(1);
        lab.clock.advance(QUIET_MS);
        let semesters_key = RunKey::Semesters {
            semester: Some("SEM1".into()),
        };
        while !lab.fake.schedule.flight.is_running(&semesters_key) {
            std::thread::yield_now();
        }
        // Advance past QueueDrop (default 60 s), then release blocker so the queue drops the sweep.
        let drop_ms =
            u64::try_from(lab.fake.settings().tunable(TunableKey::QueueDrop)).unwrap() * 1000 + 1;
        lab.clock.advance(drop_ms);
        release.close();
        block_on(blocker.result).unwrap();
        let end = block_on(done).unwrap();
        assert!(
            matches!(&end, Step::Stop(reason) if reason.ends_with("waited too long")),
            "{end:?}"
        );
        assert!(lab.fake.fetched_ids().is_empty());
        assert!(lab.fake.problems().is_empty());
    }
}

#[test]
fn sweep_over_the_core_runs_on_one_lane() {
    let clock = ManualClock::default();
    let (core, erp) = crate::test_erp::signed_in("sweep-core", &clock);
    core.events.set_shown_for_test(true);
    core.settings
        .set(SettingChange::AutoRefresh { value: true });
    core.settings.set(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    let fetcher: Arc<dyn PageFetcher> = core.clone();
    assert!(core.schedule.sweep.after_fetch(&fetcher, 100));
    let done = core.schedule.sweep.wait_done();
    assert_eq!(drain_sweep(&clock, done), Step::Continue);
    let asked = erp.asked();
    // Marks and calendar ride the bridge envelope: the sweep
    // never asks a legacy page for either (the calendar fetch
    // refuses honestly until the Phase F transport lands). The
    // semester list is fresh (due only weekly), so nothing asks.
    assert!(!asked.iter().any(|a| a == "marks"), "{asked:?}");
    assert!(asked.is_empty(), "{asked:?}");
}

#[test]
fn sweep_skips_pages_on_screen() {
    let lab = lab();
    lab.fake.schedule.flight.shown("semesters", true);
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    let done = lab.fake.schedule.sweep.wait_done();
    assert_eq!(drain_sweep(&lab.clock, done), Step::Continue);
    // Semesters omitted (on screen); marks/attendance are never
    // candidates.
    assert!(lab.fake.fetched_ids().is_empty());
}

#[test]
fn sweep_needs_quick_fetch_fast_link_auto_refresh_and_shown() {
    let lab = lab();
    let quick_ms = i64::from(lab.fake.settings().tunable(TunableKey::SweepQuick)) * 1000;

    // 1) Fetch slower than SweepQuick -> refused.
    assert!(
        !lab.fake
            .schedule
            .sweep
            .after_fetch(&lab.fetcher, quick_ms + 1)
    );

    // 2) Slow link (median > SlowFetch) -> refused; recover with fast fetches.
    let slow_fetch_ms = i64::from(lab.fake.settings().tunable(TunableKey::SlowFetch)) * 1000;
    lab.fake.schedule.flight.fetched("f", slow_fetch_ms + 1);
    assert!(lab.fake.schedule.flight.slow_link());
    assert!(!lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    for _ in 0..3 {
        lab.fake.schedule.flight.fetched("f", 100);
    }
    assert!(!lab.fake.schedule.flight.slow_link());

    // 3) Auto Refresh off -> refused.
    lab.fake
        .set_setting(SettingChange::AutoRefresh { value: false });
    assert!(!lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    lab.fake
        .set_setting(SettingChange::AutoRefresh { value: true });

    // 4) App not on screen -> refused.
    lab.fake.set_shown(false);
    assert!(!lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    lab.fake.set_shown(true);

    // 5) All 4 met -> starts, and cooldown blocks an immediate second run.
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, quick_ms));
    let done = lab.fake.schedule.sweep.wait_done();
    lab.clock.wait_for_sleepers(1);
    // App leaves during QUIET_MS -> stops without fetching.
    lab.fake.set_shown(false);
    lab.clock.advance(QUIET_MS);
    assert_eq!(
        block_on(done).unwrap(),
        Step::Stop("app left or auto refresh off".into())
    );
    assert!(lab.fake.fetched_ids().is_empty());

    // Still within cooldown -> refused even after returning to screen.
    lab.fake.set_shown(true);
    assert!(!lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));

    // Past cooldown -> starts again, running unattended.
    let cooldown_ms =
        u64::try_from(lab.fake.settings().tunable(TunableKey::SweepCooldown)).unwrap() * 60_000;
    lab.clock.advance(cooldown_ms);
    let ran_unattended = Arc::new(AtomicBool::new(false));
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    let done = lab.fake.schedule.sweep.wait_done();
    lab.clock.wait_for_sleepers(1);
    if lab.fake.has_unattended() {
        ran_unattended.store(true, Ordering::SeqCst);
    }
    assert_eq!(drain_sweep(&lab.clock, done), Step::Continue);
    assert!(ran_unattended.load(Ordering::SeqCst));
    assert!(!lab.fake.has_unattended());
    assert_eq!(lab.fake.fetched_ids().len(), 1);
}

#[test]
fn sweep_page_joins_page_watch_fetch() {
    // A semesters fetch is already in flight -> the sweep joins
    // that run instead of sending a second semesters request.
    // (Marks is no longer a sweep candidate: it rides the bridge
    // envelope and its fetch refuses until the transport lands.)
    let lab = lab();
    let semesters_key = RunKey::Semesters {
        semester: Some("SEM1".into()),
    };
    let (release, hold) = async_channel::bounded::<()>(1);
    let held = lab.fake.schedule.flight.start(
        semesters_key.clone(),
        "f.watch",
        RunOpts::default(),
        async move {
            let _ = hold.recv().await;
            Ok(())
        },
    );
    let joined = lab.fake.schedule.flight.watch_joined(&semesters_key);
    assert!(lab.fake.schedule.sweep.after_fetch(&lab.fetcher, 100));
    let done = lab.fake.schedule.sweep.wait_done();
    lab.clock.wait_for_sleepers(1);
    lab.clock.advance(QUIET_MS);
    block_on(joined.recv()).unwrap();
    release.close();
    block_on(held.result).unwrap();
    assert_eq!(drain_sweep(&lab.clock, done), Step::Continue);
    // The sweep joined the in-flight run; it did NOT send a second
    // semesters request.
    assert!(lab.fake.fetched_ids().is_empty());
}
