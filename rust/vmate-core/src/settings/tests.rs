use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use vmate_domain::foundations::session_phase::Setup;
use vmate_domain::policy::settings_rows::*;
use vmate_domain::policy::sync_health::{PauseReason, SyncHealth};
use vtop_analytics::changes_diff::ChangeKind;

fn scratch(name: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("vmate-core-settings-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn tunable_clamps_to_range() {
    let dir = scratch("tunable-clamp");
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    let s = store.set(SettingChange::Tunable {
        key: TunableKey::FetchLanes,
        value: Some(99),
    });
    assert_eq!(s.tunable(TunableKey::FetchLanes), 40);
    let s = store.set(SettingChange::Tunable {
        key: TunableKey::FetchLanes,
        value: Some(-5),
    });
    assert_eq!(s.tunable(TunableKey::FetchLanes), 2);
    // Setting to default drops the override.
    let s = store.set(SettingChange::Tunable {
        key: TunableKey::FetchLanes,
        value: Some(10),
    });
    assert_eq!(s.tunable(TunableKey::FetchLanes), 10);
    assert!(!s.tuned.contains_key(&TunableKey::FetchLanes));
    // Setting to None resets to default.
    store.set(SettingChange::Tunable {
        key: TunableKey::SlowPage,
        value: Some(20),
    });
    let s = store.set(SettingChange::Tunable {
        key: TunableKey::SlowPage,
        value: None,
    });
    assert_eq!(s.tunable(TunableKey::SlowPage), 5);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn set_persists_then_reopen_reads_it() {
    let dir = scratch("persist");
    let path = dir.to_string_lossy().into_owned();
    let shell = Arc::new(ShellHub::default());
    {
        let store = SettingsStore::open(path.clone());
        store.watch(&shell);
        store.set(SettingChange::ThemeMode {
            value: ThemeMode::Dark,
        });
        store.set(SettingChange::NavTabs {
            ids: vec!["marks".into(), "exams".into()],
        });
        store.set(SettingChange::Notifies {
            kind: ChangeKind::Marks,
            on: false,
        });
        store.set(SettingChange::Tunable {
            key: TunableKey::PageMaxAge,
            value: Some(24),
        });
        store.set(SettingChange::LiveUpdate {
            kind: LiveUpdateKind::Exams,
            on: false,
        });
    }
    // The shell heard each change.
    assert_eq!(shell.view().version, 5);
    assert_eq!(shell.view().settings.theme_mode, ThemeMode::Dark);

    let reopened = SettingsStore::open(path);
    let s = reopened.get();
    assert_eq!(s.theme_mode, ThemeMode::Dark);
    assert_eq!(s.nav_tabs, vec!["marks", "exams", "more"]);
    assert_eq!(s.notify_off, vec![ChangeKind::Marks]);
    assert_eq!(s.live_updates_off, vec![LiveUpdateKind::Exams]);
    assert_eq!(s.tunable(TunableKey::PageMaxAge), 24);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn forget_student_clears_student_fields_and_keeps_device_prefs() {
    let dir = scratch("forget-student");
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    store.set(SettingChange::ThemeMode {
        value: ThemeMode::Dark,
    });
    store.set(SettingChange::OtpSource {
        value: Some(OtpSource::Gmail),
    });
    store.set(SettingChange::BackgroundSync { value: true });
    store.set(SettingChange::SyncHealth {
        value: SyncHealth::Paused {
            reason: PauseReason::NoCode,
        },
    });
    store.set(SettingChange::SyncCourse {
        value: Some("CSE1001".into()),
    });
    store.set(SettingChange::WrappedSeen {
        ids: vec!["AP1".into()],
    });
    store.set(SettingChange::WrappedHideGrades {
        ids: vec!["AP1".into()],
    });
    store.set(SettingChange::WrappedHideName { value: true });
    store.set(SettingChange::WrappedHideHostel { value: true });
    store.set(SettingChange::StorageNoteSeen { value: true });
    store.set(SettingChange::Student {
        value: Some("22BCE0001".into()),
    });
    store.set(SettingChange::LiveUpdates { value: true });
    store.set(SettingChange::LiveUpdate {
        kind: LiveUpdateKind::Exams,
        on: false,
    });
    store.set(SettingChange::ClassMode { value: true });
    store.set(SettingChange::CalendarSync { value: true });

    let s = store.set(SettingChange::ForgetStudent);
    assert_eq!(s.theme_mode, ThemeMode::Dark);
    assert_eq!(s.otp_source, None);
    assert!(!s.background_sync);
    // Host surfaces of the last student don't carry over to the next.
    assert!(!s.live_updates);
    assert!(s.live_updates_off.is_empty());
    assert!(!s.class_mode);
    assert!(!s.calendar_sync);
    assert_eq!(s.sync_health, SyncHealth::Active { otp_misses: 0 });
    assert_eq!(s.sync_course, None);
    assert!(s.wrapped_seen.is_empty());
    assert!(s.wrapped_hide_grades.is_empty());
    assert!(!s.wrapped_hide_name);
    assert!(!s.wrapped_hide_hostel);
    assert!(!s.storage_note_seen);
    assert_eq!(s.student, None);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn open_shares_live_instance_so_core_sees_updates() {
    let dir = scratch("shared-live");
    let path = dir.to_string_lossy().into_owned();
    let store_a = SettingsStore::open(path.clone());
    let store_b = SettingsStore::open(path);
    store_a.set(SettingChange::AutoRefresh { value: true });
    assert!(store_b.get().auto_refresh);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn set_failure_leaves_in_memory_state_unchanged_and_set_many_coalesces() {
    let dir = scratch("set-fail");
    let blocked = dir.join("settings.json");
    fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("keep"), "x").unwrap();

    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    let got = store.set(SettingChange::ThemeMode {
        value: ThemeMode::Dark,
    });
    assert_eq!(got.theme_mode, ThemeMode::System);
    assert_eq!(store.get().theme_mode, ThemeMode::System);
    // The checked write tells that refusal apart from a landed no-op: a
    // differing change that cannot persist is None, while the value
    // already held in memory is Some even though its rewrite also fails.
    assert!(
        store
            .set_checked(SettingChange::ThemeMode {
                value: ThemeMode::Dark,
            })
            .is_none()
    );
    assert!(
        store
            .set_checked(SettingChange::ThemeMode {
                value: ThemeMode::System,
            })
            .is_some()
    );
    let _ = fs::remove_dir_all(&dir);

    let dir2 = scratch("set-many");
    let shell = Arc::new(ShellHub::default());
    let store2 = SettingsStore::open(dir2.to_string_lossy().into_owned());
    store2.watch(&shell);
    let s = store2.set_many([
        SettingChange::Setup {
            value: Setup::Pending,
        },
        SettingChange::Setup { value: Setup::Done },
    ]);
    assert_eq!(s.setup, Setup::Done);
    assert_eq!(shell.view().version, 1, "coalesced into one shell update");
    // A checked write that persists reports its snapshot.
    let s = store2
        .set_checked(SettingChange::Setup {
            value: Setup::Pending,
        })
        .expect("persisted write lands");
    assert_eq!(s.setup, Setup::Pending);
    let _ = fs::remove_dir_all(&dir2);
}

#[test]
fn open_with_fs_is_isolated_from_process_global_stores() {
    use crate::store::fs::InMemoryFs;

    let same_path = PathBuf::from("/sim/isolated-settings");
    let fs_a = Arc::new(InMemoryFs::new());
    let fs_b = Arc::new(InMemoryFs::new());

    let store_a = SettingsStore::open_with_fs(same_path.clone(), fs_a);
    let store_b = SettingsStore::open_with_fs(same_path, fs_b);

    store_a.set(SettingChange::ThemeMode {
        value: ThemeMode::Dark,
    });
    assert_eq!(store_a.get().theme_mode, ThemeMode::Dark);
    assert_eq!(
        store_b.get().theme_mode,
        ThemeMode::System,
        "isolated stores on the same virtual path must not share global STORES state"
    );
}

#[test]
fn restored_avatar_without_its_file_is_dropped_and_legacy_path_migrates() {
    // Backup restores `settings.json` but not the photo: a bare name whose file is
    // absent is a stale pointer and drops at load instead of aiming later
    // read/delete at a missing (or since-replaced) file.
    let dir = scratch("avatar-stale");
    fs::write(
        dir.join("settings.json"),
        r#"{"avatar_path":"avatar-1700000000000.webp"}"#,
    )
    .unwrap();
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    assert_eq!(store.get().avatar_path, None);
    let _ = fs::remove_dir_all(&dir);

    // A legacy Android absolute path under this install's filesDir migrates to the
    // bare name when the file is here.
    let dir = scratch("avatar-legacy");
    fs::write(dir.join("avatar-1700000000000.webp"), b"webp").unwrap();
    fs::write(
        dir.join("settings.json"),
        format!(
            r#"{{"avatar_path":"{}/avatar-1700000000000.webp"}}"#,
            dir.to_string_lossy()
        ),
    )
    .unwrap();
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    assert_eq!(
        store.get().avatar_path.as_deref(),
        Some("avatar-1700000000000.webp")
    );
    let _ = fs::remove_dir_all(&dir);

    // A tampered value aimed at settings.json itself drops at load.
    let dir = scratch("avatar-tampered");
    fs::write(
        dir.join("settings.json"),
        format!(
            r#"{{"avatar_path":"{}/settings.json"}}"#,
            dir.to_string_lossy()
        ),
    )
    .unwrap();
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    assert_eq!(store.get().avatar_path, None);
    assert!(dir.join("settings.json").exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn aliased_dirs_share_one_live_store_and_watch_is_idempotent() {
    let dir = scratch("alias");
    fs::create_dir_all(dir.join("sub")).unwrap();
    let a = SettingsStore::open(dir.to_string_lossy().into_owned());
    let b = SettingsStore::open(dir.join("sub").join("..").to_string_lossy().into_owned());
    assert!(Arc::ptr_eq(&a, &b), "a/../a must not open a second store");
    let shell = Arc::new(ShellHub::default());
    a.watch(&shell);
    a.watch(&shell);
    a.set(SettingChange::ThemeMode {
        value: ThemeMode::Dark,
    });
    assert_eq!(shell.view().version, 1, "repeat watch told the shell twice");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
#[cfg(unix)]
fn symlinked_ancestor_of_a_new_dir_shares_one_live_store() {
    // `link/new` (not created yet) and `real/new` are one directory once
    // created: keying the first lexically opened a second live store on the
    // same settings.json, with lost updates between them.
    let dir = scratch("symlink-ancestor");
    let real = dir.join("real");
    fs::create_dir_all(&real).unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let a = SettingsStore::open(link.join("new").to_string_lossy().into_owned());
    let b = SettingsStore::open(real.join("new").to_string_lossy().into_owned());
    assert!(
        Arc::ptr_eq(&a, &b),
        "symlinked ancestor opened a second store"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn normalize_dir_never_pops_the_root_into_a_relative_path() {
    // Nonexistent dirs take the lexical path (canonicalize fails): a `..`
    // past the root must stay at the root, not leave a relative path that
    // resolves against the working directory.
    assert_eq!(
        normalize_dir(PathBuf::from("/../vmate-no-such-dir-64")),
        PathBuf::from("/vmate-no-such-dir-64")
    );
    assert_eq!(
        normalize_dir(PathBuf::from("/a/../../vmate-no-such-dir-64")),
        PathBuf::from("/vmate-no-such-dir-64")
    );
}

#[test]
fn corrupt_or_stale_file_is_rewritten_by_a_noop_set() {
    // Corrupt JSON loads as defaults; setting a default-valued change must
    // still rewrite the file instead of early-returning forever.
    let dir = scratch("corrupt-rewrite");
    fs::write(dir.join("settings.json"), b"\xff\xfe\x00").unwrap();
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    assert_eq!(store.get(), Settings::default());
    store.set(SettingChange::ThemeMode {
        value: ThemeMode::System,
    });
    let bytes = fs::read(dir.join("settings.json")).unwrap();
    assert!(
        serde_json::from_slice::<StoredSettings>(&bytes).is_ok(),
        "no-op set left the corrupt file in place"
    );
    let _ = fs::remove_dir_all(&dir);

    // Same for a stale avatar pointer dropped at load.
    let dir = scratch("avatar-rewrite");
    fs::write(
        dir.join("settings.json"),
        r#"{"avatar_path":"avatar-1700000000000.webp"}"#,
    )
    .unwrap();
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    assert_eq!(store.get().avatar_path, None);
    store.set(SettingChange::ThemeMode {
        value: ThemeMode::System,
    });
    let text = fs::read_to_string(dir.join("settings.json")).unwrap();
    assert!(!text.contains("avatar-1700000000000"), "{text}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_change_past_the_read_cap_is_not_persisted_over_every_setting() {
    // The store reads at most MAX_SETTINGS_BYTES back: writing past it
    // loaded defaults at the next launch and the first set rewrote them
    // over the theme/student/setup that were saved before.
    let dir = scratch("oversize-change");
    let store = SettingsStore::open(dir.to_string_lossy().into_owned());
    store.set(SettingChange::ThemeMode {
        value: ThemeMode::Dark,
    });
    let got = store.set(SettingChange::DesignConfig {
        value: Some("x".repeat(MAX_SETTINGS_BYTES + 1)),
    });
    assert_eq!(got.design_config, None, "oversize change took effect");
    assert_eq!(got.theme_mode, ThemeMode::Dark);
    let bytes = fs::read(dir.join("settings.json")).unwrap();
    assert!(bytes.len() <= MAX_SETTINGS_BYTES);
    assert!(serde_json::from_slice::<StoredSettings>(&bytes).is_ok());
    let _ = fs::remove_dir_all(&dir);
}
