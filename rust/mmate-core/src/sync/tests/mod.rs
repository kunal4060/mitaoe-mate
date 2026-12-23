//! Port of Kotlin's `ErpSyncTest`, and runs over a fake source on a manual clock.

mod activity;
mod bandwidth;
mod flight;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use futures::FutureExt;
use futures::future::BoxFuture;
use futures_lite::future::block_on;

use super::{HISTORY_RETRY_MS, PageFetcher, Schedule, SyncPage, SyncSource, histories_refresh_on};
use crate::Core;
use crate::events::Events;
use crate::runtime::{ManualClock, Runtime};
use mmate_domain::activity::SyncKind;
use mmate_domain::activity::SyncOutcome;
use mmate_domain::activity::SyncResult;
use mmate_domain::policy::page_state::{PageData, PageId};
use mmate_domain::policy::problem::{CoreError, Problem};
use mmate_domain::policy::queue::RunKey;
use mmate_domain::policy::settings_rows::{SettingChange, Settings, TunableKey};
use mmate_domain::policy::sync_health::{PauseReason, SyncHealth};

fn page_key(page: PageId, semester: Option<&str>) -> RunKey {
    RunKey::Page {
        page,
        item: String::new(),
        semester: semester.map(str::to_owned),
    }
}

fn ap1(page: PageId) -> RunKey {
    page_key(page, Some("AP1"))
}

fn ap2(page: PageId) -> RunKey {
    page_key(page, Some("AP2"))
}

#[test]
fn page_keys_match_page_watch_format() {
    let lab = lab("keys");
    let history = SyncPage::Page(PageId::AttendanceDetail, "CSE1001/TH".into());
    assert_eq!("history.CSE1001/TH", history.id());
    assert_eq!(
        "attendance_detail/CSE1001/TH/null",
        history.key(&lab.core).to_string()
    );
    assert_eq!(
        "attendance//null",
        SyncPage::of(PageId::Attendance).key(&lab.core).to_string()
    );
    assert_eq!(
        "grades/AP1/null",
        SyncPage::Page(PageId::Grades, "AP1".into())
            .key(&lab.core)
            .to_string()
    );
    assert_eq!(
        "semesters//null",
        SyncPage::Semesters.key(&lab.core).to_string()
    );

    // With a selected semester on disk, keys carry that semester.
    std::fs::write(
        lab.core.at(crate::SEMESTERS),
        r#"{"semesters":[{"id":"AP1","name":"Fall 2026"}],"update_time":1}"#,
    )
    .unwrap();
    lab.core.select_semester("f".into(), "AP1".into()).unwrap();
    assert_eq!(
        "attendance_detail/CSE1001/TH/AP1",
        history.key(&lab.core).to_string()
    );
    assert_eq!(
        "attendance//AP1",
        SyncPage::of(PageId::Attendance).key(&lab.core).to_string()
    );
    assert_eq!(
        "grades/AP1/AP1",
        SyncPage::Page(PageId::Grades, "AP1".into())
            .key(&lab.core)
            .to_string()
    );
}

/// What a fake page does when fetched.
#[derive(Clone)]
enum Answer {
    Fail(CoreError),
    /// Never answers.
    Hang,
    /// Signals `entered` and waits until `release` closes.
    Gate(async_channel::Sender<()>, async_channel::Receiver<()>),
}

#[derive(Default)]
struct FakeState {
    answers: HashMap<String, Answer>,
    /// Pages ERP answers with an OTP demand.
    otp_pages: HashSet<String>,
    fetched: Vec<String>,
    /// Whether each fetch's flow was unattended when it ran.
    unattended: Vec<bool>,
}

#[derive(Clone)]
struct Fake {
    state: Arc<Mutex<FakeState>>,
    events: Arc<Events>,
}

impl Fake {
    fn answer(&self, page: &str, answer: Answer) {
        self.state
            .lock()
            .unwrap()
            .answers
            .insert(page.into(), answer);
    }

    fn fetched(&self) -> Vec<String> {
        self.state.lock().unwrap().fetched.clone()
    }
}

impl SyncSource for Fake {
    fn fetch(&self, flow: String, page: SyncPage) -> BoxFuture<'static, Result<(), CoreError>> {
        let id = page.id();
        let mut state = self.state.lock().unwrap();
        state.unattended.push(self.events.is_flow_unattended(&flow));
        if state.otp_pages.contains(&id) {
            return futures::future::ready(Err(CoreError::OtpRequired {
                reason: "otp".into(),
                issued_at: Some(1),
            }))
            .boxed();
        }
        let answer = state.answers.get(&id).cloned();
        state.fetched.push(id);
        match answer {
            None => futures::future::ready(Ok(())).boxed(),
            Some(Answer::Fail(error)) => futures::future::ready(Err(error)).boxed(),
            Some(Answer::Hang) => futures::future::pending().boxed(),
            Some(Answer::Gate(entered, release)) => async move {
                let _ = entered.send(()).await;
                let _ = release.recv().await;
                Ok(())
            }
            .boxed(),
        }
    }

    fn read_semesters(&self, _flow: &str) -> Option<String> {
        Some("AP1".into())
    }
}

struct Lab {
    core: Arc<Core>,
    clock: ManualClock,
    fake: Fake,
}

fn lab(name: &str) -> Lab {
    let dir = std::env::temp_dir().join(format!("mmate-core-sync-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let clock = ManualClock::default();
    let core = Core::for_test(&dir);
    let runtime = Arc::new(Runtime::new(Arc::new(clock.clone())));
    let (events, schedule) = crate::events::wired_on(runtime, core.settings.clone());
    let fake = Fake {
        state: Arc::default(),
        events: events.clone(),
    };
    Lab {
        core: Core {
            events,
            schedule,
            ..core
        }
        .into_arc(),
        clock,
        fake,
    }
}

impl Lab {
    fn source(&self) -> Fake {
        self.fake.clone()
    }

    fn sync(&self, kind: SyncKind, timeout: Option<u64>, source: Fake) -> SyncResult {
        block_on(
            self.core
                .clone()
                .sync_with("f.sync".into(), kind, timeout, Arc::new(source)),
        )
    }

    /// [`Lab::sync`] on its own thread, to act on it meanwhile.
    fn spawn(
        &self,
        kind: SyncKind,
        timeout: Option<u64>,
        source: Fake,
    ) -> std::thread::JoinHandle<SyncResult> {
        let core = self.core.clone();
        std::thread::spawn(move || {
            block_on(core.sync_with("f.sync".into(), kind, timeout, Arc::new(source)))
        })
    }

    /// Waits until `key` holds a lane.
    fn wait_running(&self, key: &RunKey) {
        let watch = self.core.schedule.flight.watch_running();
        while !self.core.schedule.flight.is_running(key) {
            let _ = block_on(watch.recv());
        }
    }
}

#[test]
fn background_runs_in_order() {
    let lab = lab("order");
    // Fetches start when a lane frees; with several lanes their order is a thread race.
    lab.core.settings.set(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    let result = lab.sync(SyncKind::Background, None, lab.source());
    assert_eq!(SyncOutcome::Done, result.outcome);
    let fetched = lab.fake.fetched();
    // Semesters first; attendance and class histories are not
    // scheduled (bridge envelope / no history record yet).
    assert_eq!(fetched.first().map(String::as_str), Some("semesters"));
    assert!(!fetched.contains(&"attendance".to_owned()), "{fetched:?}");
    assert!(
        !fetched.iter().any(|id| id.starts_with("history.")),
        "{fetched:?}"
    );
    // Grades ride the bridge envelope now and are not scheduled
    // (fetch refuses until the Phase F transport lands).
    assert!(!fetched.contains(&"grades".to_owned()), "{fetched:?}");
    assert!(!fetched.contains(&"calendar".to_owned()), "{fetched:?}");
    assert!(!fetched.contains(&"profile".to_owned()), "{fetched:?}");
    assert_eq!(result.fetched as usize, fetched.len());
}

#[test]
fn fetch_all_adds_the_rest() {
    let lab = lab("all");
    let result = lab.sync(SyncKind::FetchAll, None, lab.source());
    assert_eq!(SyncOutcome::Done, result.outcome);
    let fetched = lab.fake.fetched();
    // The rest FetchAll adds; profile rides the bridge envelope
    // now and is not scheduled (its fetch refuses until the
    // Phase F transport lands).
    assert!(
        !fetched.contains(&"grade_history".to_owned()),
        "{fetched:?}"
    );
    assert!(!fetched.contains(&"grades".to_owned()), "{fetched:?}");
    assert!(!fetched.contains(&"calendar".to_owned()), "{fetched:?}");
    assert!(!fetched.contains(&"profile".to_owned()), "{fetched:?}");
}

#[test]
fn otp_on_bridge_pages_never_stops_the_run() {
    let lab = lab("otp-stop-pages");
    {
        let mut state = lab.fake.state.lock().unwrap();
        for page in ["timetable", "marks", "exams", "calendar"] {
            state.otp_pages.insert(page.into());
        }
    }
    // Every page rides the bridge envelope now (calendar was the
    // last legacy page): none is scheduled, so no OTP demand is
    // ever met and the run completes on the semester list alone.
    // (An OTP demand on that list still stops the run:
    // stop_at_otp_when_the_first_page_needs_it.)
    let result = lab.sync(SyncKind::FetchAll, None, lab.source());
    assert_eq!(SyncOutcome::Done, result.outcome);
    for page in ["timetable", "marks", "exams", "calendar"] {
        assert!(!lab.fake.fetched().contains(&page.to_owned()), "{page}");
    }
}

#[test]
fn rejected_password_stops_whole_run() {
    let lab = lab("rejected");
    lab.fake
        .answer("semesters", Answer::Fail(CoreError::InvalidCredentials));
    let result = lab.sync(SyncKind::Background, None, lab.source());
    assert_eq!(SyncOutcome::Rejected, result.outcome);
    assert_eq!(vec!["semesters"], lab.fake.fetched());
    assert_eq!(
        SyncHealth::Paused {
            reason: PauseReason::PasswordRejected
        },
        lab.core.sync_health()
    );
}

#[test]
fn stop_at_otp_when_the_first_page_needs_it() {
    let lab = lab("otp-stop");
    lab.fake
        .state
        .lock()
        .unwrap()
        .otp_pages
        .insert("semesters".into());
    let result = lab.sync(SyncKind::FetchAll, None, lab.source());
    assert_eq!(SyncOutcome::StoppedAtOtp, result.outcome);
    assert!(lab.fake.fetched().is_empty());
}

#[test]
fn page_timeout_counts_failed_and_continues() {
    let lab = lab("timeout");
    // Semesters is the one scheduled fetch left (every page rides
    // the bridge envelope); it is the timeout vehicle now.
    lab.fake.answer("semesters", Answer::Hang);
    let running = lab.spawn(SyncKind::Background, Some(20_000), lab.source());
    lab.clock.wait_for_sleepers(1);
    lab.clock.advance(20_000);
    let result = running.join().unwrap();
    assert_eq!(SyncOutcome::Done, result.outcome);
    assert_eq!(1, result.failed);
    assert_eq!(lab.fake.fetched().len() as u32 - 1, result.fetched);
    assert!(lab.fake.fetched().contains(&"semesters".to_owned()));
    assert!(!lab.fake.fetched().contains(&"attendance".to_owned()));
}

#[test]
fn background_never_prompts() {
    let lab = lab("unattended");
    lab.sync(SyncKind::Background, None, lab.source());
    let seen = std::mem::take(&mut lab.fake.state.lock().unwrap().unattended);
    assert!(!seen.is_empty() && seen.iter().all(|u| *u), "{seen:?}");
    assert!(!lab.core.events.is_flow_unattended("f.sync"));
    lab.sync(SyncKind::FetchAll, None, lab.source());
    let seen = std::mem::take(&mut lab.fake.state.lock().unwrap().unattended);
    assert!(seen.iter().all(|u| !*u), "{seen:?}");
}

#[test]
fn sign_out_mid_sync_cancels() {
    let lab = lab("sign-out");
    lab.fake.answer("semesters", Answer::Hang);
    let running = lab.spawn(SyncKind::FetchAll, None, lab.source());
    lab.wait_running(&SyncPage::Semesters.key(&lab.core));
    lab.core.schedule.cancel_all();
    let result = running.join().unwrap();
    assert_eq!(SyncOutcome::Cancelled, result.outcome);
    assert_eq!(result.fetched, 0, "{result:?}");
}

#[test]
fn sync_joins_in_flight_page_fetch_without_second_request() {
    let lab = lab("join-flight");
    let att_key = SyncPage::Semesters.key(&lab.core);
    let (release, hold) = async_channel::bounded::<()>(1);
    let held = lab.core.schedule.flight.start(
        att_key.clone(),
        "f.watch",
        crate::sync::RunOpts::default(),
        async move {
            let _ = hold.recv().await;
            Ok(())
        },
    );
    let joined = lab.core.schedule.flight.watch_joined(&att_key);
    let running = lab.spawn(SyncKind::Background, None, lab.source());
    block_on(joined.recv()).unwrap();
    release.close();
    block_on(held.result).unwrap();
    let result = running.join().unwrap();
    assert_eq!(SyncOutcome::Done, result.outcome);
    assert!(
        !lab.fake.fetched().contains(&"semesters".to_owned()),
        "sync should have joined the in-flight semesters fetch: {:?}",
        lab.fake.fetched()
    );
}

#[test]
fn fetch_all_second_caller_joins_running_one_and_shows_it() {
    let lab = lab("fetch-all-join");
    let running = || lab.core.events.shell.view().fetch_all_running;
    assert!(!running());
    // Works even with a single page-fetch lane: RunKey::FetchAll must not occupy a lane.
    lab.core.settings.set(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    let (entered_tx, entered_rx) = async_channel::bounded(1);
    let (release_tx, release_rx) = async_channel::bounded(1);
    lab.fake
        .answer("semesters", Answer::Gate(entered_tx, release_rx));
    let joined = lab.core.schedule.flight.watch_joined(&RunKey::FetchAll);
    let first = lab.spawn(SyncKind::FetchAll, None, lab.source());
    block_on(entered_rx.recv()).unwrap();
    let second = lab.spawn(SyncKind::FetchAll, None, lab.source());
    block_on(joined.recv()).unwrap();
    assert!(running());
    release_tx.close();

    let r1 = first.join().unwrap();
    let r2 = second.join().unwrap();
    assert_eq!(r1, r2);
    assert_eq!(r1.outcome, SyncOutcome::Done);
    assert_eq!(
        lab.fake
            .fetched()
            .iter()
            .filter(|p| p.as_str() == "semesters")
            .count(),
        1
    );
    assert!(!running());
}

#[test]
fn histories_respect_tries_window_and_forget_on_sign_out() {
    struct FakeHistoryFetcher {
        schedule: Schedule,
        calls: AtomicU32,
    }
    impl PageFetcher for FakeHistoryFetcher {
        fn schedule(&self) -> &Schedule {
            &self.schedule
        }
        fn settings(&self) -> Settings {
            Settings::default()
        }
        fn selected_semester(&self) -> Option<String> {
            None
        }
        fn on_screen(&self) -> bool {
            false
        }
        fn resumed(&self) -> async_channel::Receiver<()> {
            async_channel::bounded(1).1
        }
        fn mark_unattended(&self, _flow: &str, _on: bool) {}
        fn report_background_problem(&self, _problem: Problem) {}
        fn cached_page(&self, _page: &PageId, _item: &str, _flow: &str) -> Option<PageData> {
            None
        }
        fn fetch_page(
            self: Arc<Self>,
            _page: PageId,
            _item: &str,
            _flow: String,
        ) -> BoxFuture<'static, Result<PageData, CoreError>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            futures::future::ready(Ok(PageData {
                updated_at: 1,
                count: None,
            }))
            .boxed()
        }
    }

    let clock = ManualClock::default();
    let runtime = Arc::new(Runtime::new(Arc::new(clock.clone())));
    let fake = Arc::new(FakeHistoryFetcher {
        schedule: Schedule::with_settings(runtime, Arc::new(|_| {}), Arc::new(Settings::default)),
        calls: AtomicU32::new(0),
    });
    let fetcher: Arc<dyn PageFetcher> = fake.clone();
    let sem = Some("AP1".to_owned());
    let arrived = block_on(histories_refresh_on(
        &fetcher,
        "f1".into(),
        "attendance".into(),
        sem.clone(),
        vec!["CSE1001.theory".into()],
    ));
    assert_eq!(arrived, vec!["CSE1001.theory"]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);

    // Within 15 min: skipped by Tries.
    clock.advance((HISTORY_RETRY_MS - 1) as u64);
    let skipped = block_on(histories_refresh_on(
        &fetcher,
        "f2".into(),
        "attendance".into(),
        sem.clone(),
        vec!["CSE1001.theory".into()],
    ));
    assert!(skipped.is_empty());
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);

    // Past 15 min: runs again.
    clock.advance(1);
    let again = block_on(histories_refresh_on(
        &fetcher,
        "f3".into(),
        "attendance".into(),
        sem.clone(),
        vec!["CSE1001.theory".into()],
    ));
    assert_eq!(again, vec!["CSE1001.theory"]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 2);

    // Sign-out clears Tries, so an immediate call runs again.
    fake.schedule.cancel_all();
    let after_cancel = block_on(histories_refresh_on(
        &fetcher,
        "f4".into(),
        "attendance".into(),
        sem,
        vec!["CSE1001.theory".into()],
    ));
    assert_eq!(after_cancel, vec!["CSE1001.theory"]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 3);
}

#[test]
fn background_done_clears_a_pause() {
    let lab = lab("health");
    lab.core.change_sync_health("f", |_| SyncHealth::Paused {
        reason: PauseReason::NoCode,
    });
    lab.sync(SyncKind::Background, None, lab.source());
    assert_eq!(SyncHealth::OK, lab.core.sync_health());
}

#[test]
fn fetch_all_over_the_core_runs_on_one_lane() {
    let clock = ManualClock::default();
    let (core, erp) = crate::test_erp::signed_in("fetch-all-core", &clock);
    core.settings.set(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    // FetchAll (no lane) over page runs (the lane) over the requests in them (run in place).
    let result = block_on(core.clone().sync("f".into(), SyncKind::FetchAll, None));
    assert_eq!(result.outcome, SyncOutcome::Done);
    let asked = erp.asked();
    // The semester list is the ERP current term now, never a
    // legacy page fetch: this harness has no ERP client, so that
    // one scheduled fetch refuses honestly (manual sign-in)
    // instead of asking the legacy origin.
    assert_eq!(
        asked.iter().filter(|a| *a == "semesters").count(),
        0,
        "{asked:?}"
    );
    // Attendance/marks/calendar/profile ride the bridge envelope
    // and are not scheduled; class histories have no bridge record yet.
    for page in ["attendance", "marks", "calendar", "profile"] {
        assert!(!asked.contains(&page.to_owned()), "{page}: {asked:?}");
    }
    assert!(!asked.iter().any(|a| a.starts_with("full_attendance:")));
    assert_eq!((result.fetched, result.failed), (0, 1), "{result:?}");
}

#[test]
fn histories_joining_a_dropped_run_fetch_their_own() {
    struct FakeHistoryFetcher {
        schedule: Schedule,
        calls: AtomicU32,
    }
    impl PageFetcher for FakeHistoryFetcher {
        fn schedule(&self) -> &Schedule {
            &self.schedule
        }
        fn settings(&self) -> Settings {
            Settings::default()
        }
        fn selected_semester(&self) -> Option<String> {
            Some("AP1".into())
        }
        fn on_screen(&self) -> bool {
            false
        }
        fn resumed(&self) -> async_channel::Receiver<()> {
            async_channel::bounded(1).1
        }
        fn mark_unattended(&self, _flow: &str, _on: bool) {}
        fn report_background_problem(&self, _problem: Problem) {}
        fn cached_page(&self, _page: &PageId, _item: &str, _flow: &str) -> Option<PageData> {
            None
        }
        fn fetch_page(
            self: Arc<Self>,
            _page: PageId,
            _item: &str,
            _flow: String,
        ) -> BoxFuture<'static, Result<PageData, CoreError>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            futures::future::ready(Ok(PageData {
                updated_at: 1,
                count: None,
            }))
            .boxed()
        }
    }

    let clock = ManualClock::default();
    let runtime = Arc::new(Runtime::new(Arc::new(clock.clone())));
    // One lane: the blocker holds it while the droppable run waits.
    let mut settings = Settings::default();
    settings.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    let fake = Arc::new(FakeHistoryFetcher {
        schedule: Schedule::with_settings(
            runtime,
            Arc::new(|_| {}),
            Arc::new(move || settings.clone()),
        ),
        calls: AtomicU32::new(0),
    });
    let fetcher: Arc<dyn PageFetcher> = fake.clone();
    let (release, hold) = async_channel::bounded::<()>(1);
    let blocker = fake.schedule.flight.start(
        ap1(PageId::Profile),
        "f.hold",
        crate::sync::RunOpts::default(),
        async move {
            let _ = hold.recv().await;
            Ok(())
        },
    );
    // An automatic cached history refresh waiting off screen: droppable.
    let history_key = fetcher.run_key(PageId::AttendanceDetail, "CSE1001.theory");
    let droppable = fake.schedule.flight.start(
        history_key.clone(),
        "f.auto",
        crate::sync::RunOpts {
            source: mmate_domain::policy::queue::RunSource::Screen,
            user: false,
            has_cache: true,
            priority: None,
        },
        async { Ok(()) },
    );
    let joined = fake.schedule.flight.watch_joined(&history_key);
    let histories = std::thread::spawn({
        let fetcher = fetcher.clone();
        move || {
            block_on(histories_refresh_on(
                &fetcher,
                "f.histories".into(),
                "attendance".into(),
                Some("AP1".into()),
                vec!["CSE1001.theory".into()],
            ))
        }
    });
    block_on(joined.recv()).unwrap();
    clock.advance(60_001);
    release.close();
    block_on(blocker.result).unwrap();
    assert_eq!(
        block_on(droppable.result),
        Err(crate::sync::FlightError::Dropped)
    );
    // The joined drop fetched nothing: histories queue their own run
    // (has_cache: false, never dropped) instead of reporting not arrived.
    assert_eq!(histories.join().unwrap(), vec!["CSE1001.theory"]);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
}
