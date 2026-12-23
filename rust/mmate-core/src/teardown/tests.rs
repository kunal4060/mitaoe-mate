use std::fs;
use std::sync::{Arc, Mutex};

use crate::host::{PlatformCleanup, SystemPort};
use crate::{Core, Shared};
use erp_analytics::records::{Semester, Semesters};
use mmate_domain::account::SemesterState;
use mmate_domain::foundations::session_phase::{AppPhase, SessionEvent, Setup};
use mmate_domain::policy::page_state::PageActivity;
use mmate_domain::policy::settings_rows::SettingChange;
use mmate_domain::server::ProofConnectivity;

/// Each cleanup asked of the platform.
#[derive(Default)]
struct Told {
    cleanups: Mutex<Vec<PlatformCleanup>>,
}

impl SystemPort for Told {
    fn connectivity(&self) -> ProofConnectivity {
        // No proof in tests: it would ask the server.
        ProofConnectivity {
            unmetered: false,
            validated: false,
            cellular: false,
        }
    }
    fn trust_roots(&self) -> Vec<Vec<u8>> {
        Vec::new()
    }
    fn on_platform_cleanup(&self, kind: PlatformCleanup) {
        self.cleanups.lock().unwrap().push(kind);
    }
}

fn core(name: &str) -> (Arc<Core>, Arc<Told>, std::path::PathBuf) {
    let dir =
        std::env::temp_dir().join(format!("mmate-core-teardown-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let told = Arc::new(Told::default());
    let core = Arc::new(Core::for_test_on(
        &dir,
        Shared {
            system: Some(told.clone()),
            ..Shared::default()
        },
    ));
    (core, told, dir)
}

fn user(user: &str) -> String {
    user.to_owned()
}

#[test]
fn a_first_real_sign_in_enters_directly_onboards_and_signing_out_ends_it() {
    // MITAOE fixes the current term: no cached pick and nothing pickable
    // is direct entry (setup page first), never the ChooseSemester gate.
    // Term discovery runs behind entry; its failure is the degraded shell.
    let (core, _told, dir) = core("phase");
    let phase = || core.events.shell.view().phase.clone();
    assert_eq!(phase(), AppPhase::Booting);
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE1")), false));
    assert_eq!(
        phase(),
        AppPhase::Onboarding {
            user: user("22BCE1")
        }
    );
    assert_eq!(core.settings().student.as_deref(), Some("22BCE1"));
    assert_eq!(core.settings().setup, Setup::Pending);
    core.onboarding_done("f".into());
    assert_eq!(core.settings().setup, Setup::Done);
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    let state = |ids: &[&str], selected: Option<&str>| SemesterState::Ready {
        semesters: Semesters {
            items: ids
                .iter()
                .map(|id| Semester::new(id.to_string(), id.to_string()))
                .collect(),
            selected: selected.map(str::to_owned),
            updated_at: 0,
        },
        activity: PageActivity::Idle,
    };
    // Discovery landed and auto-picked the sole fixed term: shell stays.
    core.pick_changed(&state(&["s1"], Some("s1")));
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    // That pick forgotten / discovery failed with no choice on offer:
    // degraded shell, not a picker trap.
    core.pick_changed(&state(&["s1"], None));
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    core.pick_changed(&SemesterState::Failed {
        problem: mmate_domain::policy::problem::Problem::of(
            &mmate_domain::policy::problem::CoreError::NotSignedIn,
            "f",
            false,
        ),
    });
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    // A multi-row legacy/backup list with no pick never gates a
    // real account either: only demo/preview pick. The shell stays
    // up while discovery labels the fixed term behind entry.
    core.pick_changed(&state(&["s1", "s2"], None));
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    core.pick_changed(&state(&["s1", "s2"], Some("s2")));
    assert_eq!(
        phase(),
        AppPhase::Ready {
            user: user("22BCE1")
        }
    );
    futures_lite::future::block_on(core.clone().on_account(None, false));
    assert_eq!(phase(), AppPhase::SignedOut);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn another_student_loses_the_last_ones_photo_and_setup() {
    let (core, told, dir) = core("switch");
    assert!(!core.is_another_student("22BCE0001"));
    // The stored form is the bare name under the data dir, never a path.
    let photo = dir.join("avatar-1700000000000.webp");
    fs::write(&photo, b"webp").unwrap();
    core.settings.set(SettingChange::Student {
        value: Some("22bce0001".into()),
    });
    core.settings.set(SettingChange::AvatarPath {
        value: Some("avatar-1700000000000.webp".into()),
    });
    assert!(!core.is_another_student("22BCE0001"));
    assert!(core.is_another_student("22BCE0002"));
    // The same student again keeps it all.
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE0001")), false));
    assert!(photo.exists());
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE0002")), false));
    assert!(!photo.exists());
    let s = core.settings();
    assert_eq!(
        (s.student.as_deref(), s.avatar_path),
        (Some("22BCE0002"), None)
    );
    let cleanups = told.cleanups.lock().unwrap().clone();
    let forgot: Vec<_> = cleanups
        .into_iter()
        .filter(|kind| *kind != PlatformCleanup::MailSourcesChanged)
        .collect();
    assert_eq!(
        forgot,
        [
            PlatformCleanup::StudentForgotten,
            PlatformCleanup::RescheduleBackgroundSync,
        ]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_tampered_avatar_path_deletes_nothing_on_switch() {
    // `settings.json` round-trips through backup verbatim: a restored/tampered
    // avatar_path aimed at another file in the data dir must not get it deleted
    // when the student is forgotten.
    let dir = std::env::temp_dir().join(format!(
        "mmate-core-teardown-tampered-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let keep = dir.join("keep.txt");
    fs::write(&keep, b"keep").unwrap();
    fs::write(
        dir.join("settings.json"),
        format!(
            r#"{{"student":"22BCE0001","avatar_path":"{}"}}"#,
            keep.to_string_lossy()
        ),
    )
    .unwrap();
    let told = Arc::new(Told::default());
    let core = Arc::new(Core::for_test_on(
        &dir,
        Shared {
            system: Some(told),
            ..Shared::default()
        },
    ));
    assert_eq!(core.settings().avatar_path, None);
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE0002")), false));
    assert!(keep.exists(), "tampered avatar_path deleted another file");
    assert!(dir.join("settings.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn account_statuses_queue_in_order_instead_of_coalescing() {
    // A -> B -> signed-out must all be delivered: coalescing to the latest
    // would skip forgetting A when B signed in.
    let (wake, _rx) = async_channel::bounded(1);
    let signal = super::AccountSignal {
        pending: Arc::new(Mutex::new(std::collections::VecDeque::new())),
        wake,
    };
    signal.push(Some(user("22BCE0001")), false);
    signal.push(Some(user("22BCE0001")), false); // consecutive duplicate drops
    signal.push(Some(user("22BCE0002")), false);
    signal.push(None, false);
    signal.push(Some(user("22BCE0001")), false);
    let queued: Vec<_> = signal.pending.lock().unwrap().drain(..).collect();
    assert_eq!(
        queued,
        [
            (Some(user("22BCE0001")), false),
            (Some(user("22BCE0002")), false),
            (None, false),
            (Some(user("22BCE0001")), false),
        ]
    );
}

#[test]
fn onboarding_done_outside_onboarding_is_a_noop() {
    let (core, _told, dir) = core("onboarding-stale");
    // Booting / signed-out: a stale call must not persist Done and skip the
    // setup page for a student who never saw it.
    core.onboarding_done("f".into());
    assert_eq!(core.settings().setup, Setup::NotYet);
    futures_lite::future::block_on(core.clone().on_account(None, false));
    core.onboarding_done("f".into());
    assert_eq!(core.settings().setup, Setup::NotYet);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_preview_status_processed_after_exit_forgets_nobody() {
    // The follow task was busy while the preview entered and exited, so the
    // queued DEMO status runs with no preview active. Its push-time tag is
    // what keeps it from running another-student teardown on the restored
    // real student.
    let (core, _told, dir) = core("preview-stale");
    let photo = dir.join("avatar-1700000000000.webp");
    fs::write(&photo, b"webp").unwrap();
    core.settings.set(SettingChange::Student {
        value: Some("22BCE0001".into()),
    });
    core.settings.set(SettingChange::AvatarPath {
        value: Some("avatar-1700000000000.webp".into()),
    });
    assert!(!core.is_demo_preview());
    futures_lite::future::block_on(
        core.clone()
            .on_account(Some(user(crate::demo::USERNAME)), true),
    );
    assert!(photo.exists(), "stale preview status deleted the photo");
    assert_eq!(
        core.current_phase(),
        AppPhase::Booting,
        "stale preview status moved the phase onto the demo"
    );
    let s = core.settings();
    assert_eq!(
        (s.student.as_deref(), s.avatar_path.as_deref()),
        (Some("22BCE0001"), Some("avatar-1700000000000.webp"))
    );
    let _ = fs::remove_dir_all(&dir);
}

fn semester_state(selected: Option<&str>) -> SemesterState {
    // The demo bundle's multi-option list: forgetting its pick reopens
    // the picker (a sole fixed term would leave the shell up instead).
    SemesterState::Ready {
        semesters: Semesters {
            items: ["s1", "s2"]
                .iter()
                .map(|id| Semester::new(id.to_string(), id.to_string()))
                .collect(),
            selected: selected.map(str::to_owned),
            updated_at: 0,
        },
        activity: PageActivity::Idle,
    }
}

#[test]
fn preview_pick_forgotten_and_repiked_never_writes_real_setup() {
    // The preview pick is RAM-only (Developer reset, then re-pick): reading
    // the real student's unfinished setup routed it through Onboarding and
    // persisted Pending into their settings.json.
    let (core, _told, dir) = core("preview-pick");
    futures_lite::future::block_on(
        core.open_demo_preview("f", crate::demo::BUNDLE.as_bytes().to_vec()),
    )
    .unwrap();
    assert_eq!(
        core.current_phase(),
        AppPhase::Ready {
            user: user(crate::demo::USERNAME)
        }
    );
    core.pick_changed(&semester_state(None));
    assert_eq!(
        core.current_phase(),
        AppPhase::PickingSemester {
            user: user(crate::demo::USERNAME),
            first_time: false,
        }
    );
    core.pick_changed(&semester_state(Some("s1")));
    assert_eq!(
        core.current_phase(),
        AppPhase::Ready {
            user: user(crate::demo::USERNAME)
        }
    );
    assert_eq!(core.settings().setup, Setup::NotYet);
    assert!(
        !dir.join("settings.json").exists(),
        "preview pick wrote the real student's settings"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn entering_onboarding_never_regresses_a_finished_setup() {
    // A stale first_time picker (setup was unfinished when it opened, Done
    // since) still routes through Onboarding; writing Pending there made
    // the finished setup page reopen on the next launch.
    let (core, _told, dir) = core("setup-done");
    core.settings
        .set(SettingChange::Setup { value: Setup::Done });
    core.step_phase(SessionEvent::Account {
        user: Some(user("22BCE1")),
    });
    core.step_phase(SessionEvent::AccountRead {
        picked: false,
        pickable: true,
        setup: Setup::NotYet,
    });
    core.pick_changed(&semester_state(Some("s1")));
    assert_eq!(
        core.current_phase(),
        AppPhase::Onboarding {
            user: user("22BCE1")
        }
    );
    assert_eq!(core.settings().setup, Setup::Done);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn orphan_student_fields_without_a_recorded_student_are_forgotten_on_sign_in() {
    // The last student's `Student` persist failed but a later avatar
    // persist succeeded, then the process died: settings hold their
    // photo/OTP source with `student: None`, and the next sign-in must
    // not inherit them just because no student was recorded.
    let (core, _told, dir) = core("orphan-fields");
    let photo = dir.join("avatar-1700000000000.webp");
    fs::write(&photo, b"webp").unwrap();
    core.settings.set(SettingChange::AvatarPath {
        value: Some("avatar-1700000000000.webp".into()),
    });
    assert_eq!(core.settings().student, None);
    assert!(core.is_another_student("22BCE0002"));
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE0002")), false));
    assert!(!photo.exists(), "orphan photo kept for the next student");
    let s = core.settings();
    assert_eq!(
        (s.student.as_deref(), s.avatar_path),
        (Some("22BCE0002"), None)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn orphan_developer_and_traffic_flags_without_a_student_are_forgotten() {
    // Same failed-`Student`-persist remnant as the orphan photo, but only
    // the flags `ForgetStudent` clears: the next student must not inherit
    // Developer mode or traffic inspection they never turned on.
    let (core, _told, dir) = core("orphan-flags");
    core.settings
        .set(SettingChange::DeveloperEnabled { value: true });
    core.settings
        .set(SettingChange::InspectTraffic { value: true });
    assert_eq!(core.settings().student, None);
    assert!(core.is_another_student("22BCE0002"));
    futures_lite::future::block_on(core.clone().on_account(Some(user("22BCE0002")), false));
    let s = core.settings();
    assert!(!s.developer_enabled && !s.inspect_traffic);
    let _ = fs::remove_dir_all(&dir);
}
