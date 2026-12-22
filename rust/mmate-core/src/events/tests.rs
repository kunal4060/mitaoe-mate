use super::*;
use mmate_domain::policy::problem::ProblemKind;

/// A core on a directory no parallel test shares. Bare
/// `std::env::temp_dir()` shares one process-wide `SettingsStore` (cached
/// by directory) and `<temp>/settings.json` across every such core.
fn test_core(tag: &str) -> Core {
    use std::sync::atomic::{AtomicU64, Ordering};

    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mmate-core-events-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Core::for_test(dir)
}

fn after(steps: &[bool]) -> Shown {
    steps.iter().fold(Shown::default(), |s, &on| s.next(on))
}

#[test]
fn app_shown_counts_resumes_only_after_leaving() {
    // The first start is not a comeback.
    assert_eq!(after(&[true]).resumes, 0);
    // Nor is a first start after a spurious stop with nothing started.
    assert_eq!(after(&[false, true]).resumes, 0);
    assert!(after(&[true]).on_screen());
    assert!(!after(&[true, false]).on_screen());
    assert_eq!(after(&[true, false, true]).resumes, 1);
    // A second start without a stop doesn't count.
    assert_eq!(after(&[true, false, true, true]).resumes, 1);
}

#[test]
fn an_old_activity_stopping_after_a_new_one_started_leaves_the_app_shown() {
    // A second MainActivity (from the launcher); the first one's onStop comes after.
    let both = after(&[true, true, false]);
    assert!(both.on_screen());
    assert!(!both.next(false).on_screen());
    // It never left, so the next start is no comeback... until both stopped.
    assert_eq!(after(&[true, true, false, true]).resumes, 0);
    assert_eq!(after(&[true, true, false, false, true]).resumes, 1);
}

struct Panics;

impl AppEvents for Panics {
    fn on_background_problem(&self, _problem: Problem) {
        panic!("listener threw");
    }

    fn on_handover_status(&self, _flow: String, _request_id: String, _status: HandoverStatus) {
        panic!("listener threw");
    }

    fn is_flow_unattended(&self, _flow: String) -> bool {
        panic!("listener threw");
    }
}

struct Counts(Mutex<u32>);

impl AppEvents for Counts {
    fn on_background_problem(&self, _problem: Problem) {
        *self.0.lock().unwrap() += 1;
    }

    fn on_handover_status(&self, _flow: String, _request_id: String, _status: HandoverStatus) {}

    fn is_flow_unattended(&self, _flow: String) -> bool {
        false
    }
}

fn offline() -> Problem {
    Problem {
        kind: ProblemKind::Offline,
        title: "Offline".into(),
        message: "Connect and try again.".into(),
        flow: "f1".into(),
        retryable: true,
        user_initiated: false,
        scope: None,
    }
}

#[test]
fn listener_panic_is_caught_and_logged() {
    let core = test_core("panic").into_arc();
    core.set_events(Arc::new(Panics));
    let pushing = core.clone();
    let task = core.schedule.runtime.spawn("f1", async move {
        pushing
            .events
            .tell("background_problem", |e| e.on_background_problem(offline()));
        "carried on"
    });
    assert_eq!(futures_lite::future::block_on(task), "carried on");

    // The pool still runs work, and a later listener hears it.
    let counts = Arc::new(Counts(Mutex::new(0)));
    core.set_events(counts.clone());
    let pushing = core.clone();
    futures_lite::future::block_on(core.schedule.runtime.spawn("f2", async move {
        pushing
            .events
            .tell("background_problem", |e| e.on_background_problem(offline()));
    }));
    assert_eq!(*counts.0.lock().unwrap(), 1);
}

#[test]
fn two_unattended_guards_on_one_flow_do_not_clear_each_other() {
    let events = Arc::new(Events::default());
    let first = events.mark_unattended("sync");
    let second = events.mark_unattended("sync");
    assert!(events.is_flow_unattended("sync"));
    drop(first);
    assert!(
        events.is_flow_unattended("sync"),
        "second guard still holds"
    );
    drop(second);
    assert!(!events.is_flow_unattended("sync"));
}

#[test]
fn resumes_follow_app_shown() {
    let core = test_core("resumes");
    core.app_shown("f".into(), true);
    core.app_shown("f".into(), false);
    core.app_shown("f".into(), true);
    assert_eq!(core.resumes(), 1);
}
