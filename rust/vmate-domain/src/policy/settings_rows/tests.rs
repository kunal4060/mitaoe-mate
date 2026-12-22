use std::collections::BTreeMap;

use super::*;

#[test]
fn defaults_match_kotlin() {
    let s = Settings::default();
    assert!(!s.show_skip_advice);
    assert!(!s.calculated_insights);
    assert!(!s.storage_note_seen);
    assert_eq!(s.otp_source, None);
    assert!(s.haptics);
    assert!(!s.auto_refresh);
    assert!(!s.show_background_errors);
    assert!(s.semester_picker);
    assert_eq!(s.timetable_view, TimetableViewMode::Agenda);
    assert_eq!(s.theme_mode, ThemeMode::System);
    assert_eq!(s.color_choice, None);
    assert_eq!(s.design_config, None);
    assert!(!s.pure_black);
    assert_eq!(s.display_size, 100);
    assert_eq!(s.avatar_path, None);
    assert_eq!(s.nav_tabs, vec!["timetable", "attendance", "more"]);
    assert!(!s.developer_enabled);
    assert!(!s.inspect_traffic);
    assert!(s.http_engine);
    assert!(!s.background_sync);
    assert!(!s.live_updates);
    assert!(!s.class_mode);
    assert!(!s.assistant);
    assert!(!s.calendar_sync);
    assert_eq!(s.setup, Setup::NotYet);
    assert_eq!(s.student, None);
    assert!(s.wrapped_seen.is_empty());
    assert!(s.wrapped_hide_grades.is_empty());
    assert!(!s.wrapped_hide_name);
    assert!(!s.wrapped_hide_hostel);
    assert_eq!(s.sync_hours, 3);
    assert_eq!(s.sync_health, SyncHealth::OK);
    assert_eq!(s.sync_course, None);
    assert!(s.notify_off.is_empty());
    assert!(s.live_updates_off.is_empty());
    assert!(s.tuned.is_empty());

    type ExpectedTunable = (
        TunableKey,
        &'static str,
        &'static str,
        &'static str,
        i32,
        i32,
        i32,
        &'static str,
    );
    let expected_tunables: &[ExpectedTunable] = &[
        (
            TunableKey::PageMaxAge,
            "dev_page_max_age_h",
            "Page max age",
            "h",
            6,
            1,
            168,
            "Older pages fetch again on open and on return",
        ),
        (
            TunableKey::JustFetched,
            "dev_just_fetched_min",
            "Just fetched",
            "min",
            10,
            0,
            120,
            "A page that finished this recently while away isn't fetched again",
        ),
        (
            TunableKey::CalendarMaxAge,
            "dev_calendar_max_age_h",
            "Calendar max age",
            "h",
            24,
            1,
            720,
            "The academic calendar fetches again when this old",
        ),
        (
            TunableKey::SweepMaxAge,
            "dev_sweep_max_age_h",
            "Background refresh age",
            "h",
            12,
            1,
            168,
            "Pages not on screen this old refresh in the open-app sweep",
        ),
        (
            TunableKey::SweepCooldown,
            "dev_sweep_cooldown_min",
            "Background refresh gap",
            "min",
            15,
            0,
            1440,
            "At most one sweep in this long",
        ),
        (
            TunableKey::SweepQuick,
            "dev_sweep_quick_s",
            "Quick fetch",
            "s",
            2,
            1,
            60,
            "A sweep starts only after a page fetch this fast",
        ),
        (
            TunableKey::SlowPage,
            "dev_slow_page_s",
            "Background page timeout",
            "s",
            5,
            1,
            120,
            "A slower page stops the sweep",
        ),
        (
            TunableKey::FetchLanes,
            "dev_fetch_lanes",
            "Pages at once",
            "pages",
            10,
            2,
            40,
            "Page fetches that run at the same time at first; quick fetches add one, a failed or slow one halves it",
        ),
        (
            TunableKey::SlowFetch,
            "dev_slow_fetch_s",
            "Slow link",
            "s",
            4,
            1,
            60,
            "A page fetch this slow halves the pages at once; when recent ones are, the sweep waits",
        ),
        (
            TunableKey::QueueDrop,
            "dev_queue_drop_s",
            "Waiting fetch limit",
            "s",
            60,
            5,
            600,
            "An automatic fetch for a page left behind is dropped after waiting this long",
        ),
        (
            TunableKey::VtopTimeout,
            "dev_vtop_timeout_s",
            "VTOP request timeout",
            "s",
            30,
            5,
            180,
            "One VTOP request, from the next launch",
        ),
        (
            TunableKey::SessionReuse,
            "dev_session_reuse_min",
            "VTOP sign-in reuse",
            "min",
            0,
            0,
            10_080,
            "A saved sign-in older than this signs in again at launch; 0: any age",
        ),
        (
            TunableKey::OtpPoll,
            "dev_otp_poll_s",
            "OTP check interval (fallback)",
            "s",
            2,
            1,
            30,
            "How often the OTP prompt checks Gmail, or forwarded mail when the server can't push it",
        ),
        (
            TunableKey::SessionAnswer,
            "dev_session_answer_s",
            "Sign-in request timeout",
            "s",
            15,
            3,
            60,
            "How long this phone tries to answer a connected app's sign-in request",
        ),
        (
            TunableKey::CookieAsk,
            "dev_cookie_ask_s",
            "Sign-in approval wait",
            "s",
            60,
            10,
            300,
            "How long the sign-in approval prompt waits before automatically cancelling",
        ),
        (
            TunableKey::SyncBiometricDays,
            "dev_sync_bio_days",
            "Biometric days per sync",
            "days",
            3,
            0,
            7,
            "Recent days not final in the cache, newest first; 0 turns it off",
        ),
        (
            TunableKey::CampusFetchGap,
            "dev_campus_gap_s",
            "Campus fetch gap",
            "s",
            3,
            0,
            30,
            "Pause between biometric days in the Wrapped fetch",
        ),
        (
            TunableKey::CampusFetchAtOnce,
            "dev_campus_at_once",
            "Campus fetch at once",
            "days",
            2,
            1,
            3,
            "Biometric days the Wrapped fetch asks VTOP for at the same time",
        ),
        (
            TunableKey::WrappedRefetch,
            "dev_wrapped_refetch_h",
            "Wrapped refetch age",
            "h",
            12,
            1,
            168,
            "Pages with nothing posted yet fetch again for Wrapped when this old",
        ),
        (
            TunableKey::ProofTimeout,
            "dev_proof_bg_timeout_s",
            "Account verification timeout",
            "s",
            90,
            20,
            300,
            "Background account verification gives up after this long and retries next time you open the app",
        ),
        (
            TunableKey::ProofOnCellular,
            "dev_proof_cellular",
            "Verify account on mobile data",
            "on",
            0,
            0,
            1,
            "1: allow background account verification after sign-in to run on mobile data too",
        ),
        (
            TunableKey::QueueUserWeight,
            "dev_queue_user_pts",
            "User fetch bonus",
            "pts",
            2000,
            0,
            10_000,
            "Priority bonus for runs the student asked for",
        ),
        (
            TunableKey::QueueShownWeight,
            "dev_queue_shown_pts",
            "On-screen bonus",
            "pts",
            300,
            0,
            2000,
            "Priority bonus while the page is on screen",
        ),
        (
            TunableKey::QueueScreenWeight,
            "dev_queue_screen_pts",
            "Screen fetch priority",
            "pts",
            100,
            0,
            1000,
            "Base priority for fetches started by a screen",
        ),
        (
            TunableKey::QueueSyncWeight,
            "dev_queue_sync_pts",
            "Sync priority",
            "pts",
            60,
            0,
            1000,
            "Base priority for Fetch all and background sync",
        ),
        (
            TunableKey::QueueSweepWeight,
            "dev_queue_sweep_pts",
            "Sweep priority",
            "pts",
            40,
            0,
            1000,
            "Base priority for the open-app stale-page sweep",
        ),
        (
            TunableKey::QueueHistoryWeight,
            "dev_queue_history_pts",
            "History sync priority",
            "pts",
            20,
            0,
            1000,
            "Base priority for background class-history refreshes",
        ),
        (
            TunableKey::QueueWaiterWeight,
            "dev_queue_waiter_pts",
            "Waiter bonus",
            "pts",
            20,
            0,
            500,
            "Priority bonus per caller currently waiting on a fetch",
        ),
        (
            TunableKey::QueueAgeWeight,
            "dev_queue_age_pts",
            "Queue age bonus",
            "pts/s",
            1,
            0,
            100,
            "Priority gained per second waited so background runs don't starve",
        ),
        (
            TunableKey::FetchLanesMin,
            "dev_fetch_lanes_min",
            "Fewest pages at once",
            "pages",
            2,
            1,
            40,
            "Failed or slow fetches never halve the pages at once below this",
        ),
        (
            TunableKey::FetchLanesMax,
            "dev_fetch_lanes_max",
            "Most pages at once",
            "pages",
            40,
            1,
            40,
            "Quick fetches never raise the pages at once above this",
        ),
    ];

    let all = tunables();
    assert_eq!(all.len(), expected_tunables.len());
    for (info, &(key, pref_key, title, unit, default, min, max, note)) in
        all.iter().zip(expected_tunables)
    {
        assert_eq!(info.key, key);
        assert_eq!(info.pref_key, pref_key);
        assert_eq!(info.title, title);
        assert_eq!(info.unit, unit);
        assert_eq!(info.default, default);
        assert_eq!(info.min, min);
        assert_eq!(info.max, max);
        assert_eq!(info.note, note);
        assert_eq!(s.tunable(key), default);
    }
}
#[test]
fn stored_roundtrip() {
    let stored = StoredSettings {
        show_skip_advice: true,
        calculated_insights: true,
        storage_note_seen: true,
        otp_source: Some(OtpSource::Forwarding),
        haptics: false,
        auto_refresh: true,
        show_background_errors: true,
        timetable_view: TimetableViewMode::Weekly,
        theme_mode: ThemeMode::Light,
        color_choice: Some("wallpaper".into()),
        pure_black: true,
        display_size: 110,
        avatar_path: Some("/a/b.jpg".into()),
        nav_tabs: vec!["attendance".into(), "more".into()],
        developer_enabled: true,
        inspect_traffic: true,
        http_engine: false,
        background_sync: true,
        live_updates: true,
        class_mode: true,
        assistant: true,
        calendar_sync: true,
        onboarded: true,
        onboarding_pending: false,
        student: Some("22BCE1234".into()),
        wrapped_seen: vec!["AP1".into()],
        wrapped_hide_grades: vec!["AP2".into()],
        wrapped_hide_name: true,
        wrapped_hide_hostel: true,
        sync_hours: 24,
        sync_paused: Some("gmail_reconnect".into()),
        sync_otp_misses: 0,
        sync_course: Some("MAT1001".into()),
        notify_off: vec![ChangeKind::Calendar],
        live_updates_off: vec![LiveUpdateKind::Exams],
        tuned: BTreeMap::from([("dev_fetch_lanes".into(), 3)]),
        vtop_compact: false,
        vtop_desktop: true,
        semester_picker: false,
        outing_contact: Some("9876543210".into()),
        download_folder: DownloadFolder::Chosen {
            uri: "content://tree/1".into(),
        },
        design_config: Some(r#"{"v":1,"preset":"liquid_glass"}"#.into()),
        ..StoredSettings::default()
    };
    let json = serde_json::to_string(&stored).unwrap();
    let parsed: StoredSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, stored);

    // An empty JSON object reads back as defaults (forward/backward compatibility).
    let empty: StoredSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(Settings::from(empty), Settings::default());
}

#[test]
fn live_update_kinds_switch_on_their_own_under_live_updates() {
    let mut s = Settings::default();
    // Off with Live updates off, whatever the kinds say.
    for kind in LiveUpdateKind::ALL {
        assert!(!s.live_update_enabled(kind));
    }
    s.apply(SettingChange::LiveUpdates { value: true });
    for kind in LiveUpdateKind::ALL {
        assert!(s.live_update_enabled(kind), "{kind:?}");
    }
    s.apply(SettingChange::LiveUpdate {
        kind: LiveUpdateKind::Outings,
        on: false,
    });
    s.apply(SettingChange::LiveUpdate {
        kind: LiveUpdateKind::Timetable,
        on: false,
    });
    // Twice off stays one entry, sorted.
    s.apply(SettingChange::LiveUpdate {
        kind: LiveUpdateKind::Outings,
        on: false,
    });
    assert_eq!(
        s.live_updates_off,
        [LiveUpdateKind::Timetable, LiveUpdateKind::Outings]
    );
    assert!(s.live_update_enabled(LiveUpdateKind::Exams));
    assert!(!s.live_update_enabled(LiveUpdateKind::Timetable));
    // Live updates off and on again keeps the kinds' choices.
    s.apply(SettingChange::LiveUpdates { value: false });
    s.apply(SettingChange::LiveUpdates { value: true });
    assert!(!s.live_update_enabled(LiveUpdateKind::Outings));
    s.apply(SettingChange::LiveUpdate {
        kind: LiveUpdateKind::Outings,
        on: true,
    });
    assert_eq!(s.live_updates_off, [LiveUpdateKind::Timetable]);
}

#[test]
fn live_updates_off_saves_deduped_and_older_settings_read_all_on() {
    let s = Settings {
        live_updates: true,
        live_updates_off: vec![
            LiveUpdateKind::Outings,
            LiveUpdateKind::Exams,
            LiveUpdateKind::Outings,
        ],
        ..Settings::default()
    };
    let json = serde_json::to_value(StoredSettings::from(&s)).unwrap();
    assert_eq!(
        json["live_updates_off"],
        serde_json::json!(["Exams", "Outings"])
    );
    let back = Settings::from(serde_json::from_value::<StoredSettings>(json).unwrap());
    assert_eq!(
        back.live_updates_off,
        [LiveUpdateKind::Exams, LiveUpdateKind::Outings]
    );
    // Saved before the kinds had switches: every kind shows.
    let old: StoredSettings =
        serde_json::from_str(r#"{"live_updates": true, "notify_off": ["Marks"]}"#).unwrap();
    let old = Settings::from(old);
    assert!(old.live_updates_off.is_empty());
    for kind in LiveUpdateKind::ALL {
        assert!(old.live_update_enabled(kind));
    }
}

#[test]
fn avatar_path_is_confined_to_a_bare_minted_name() {
    // The names the platform savers mint.
    assert!(is_avatar_name("avatar-1700000000000.webp"));
    assert!(is_avatar_name("avatar-1700000000000.png"));
    for bad in [
        "settings.json",
        "avatar.jpg",
        "avatar-.webp",
        "avatar-12a3.webp",
        "avatar-123.gif",
        "avatar-123.webp.bak",
        "../avatar-123.webp",
        "/data/user/0/app/files/avatar-123.webp",
        "avatar-123.webp/..",
        "",
    ] {
        assert!(!is_avatar_name(bad), "{bad}");
    }

    // Load/persist normalization: a legacy or restored absolute path reduces to its
    // confined basename; anything aimed elsewhere is dropped, never kept as a path.
    assert_eq!(
        confined_avatar_path(Some(
            "/data/user/0/com.mitaoe.mate/files/avatar-1700000000000.webp".into()
        ))
        .as_deref(),
        Some("avatar-1700000000000.webp")
    );
    assert_eq!(
        confined_avatar_path(Some("avatar-1700000000000.png".into())).as_deref(),
        Some("avatar-1700000000000.png")
    );
    for bad in [
        "/data/user/0/com.mitaoe.mate/files/settings.json",
        "settings.json",
        "../../settings.json",
        "/etc/passwd",
        "avatar.jpg",
    ] {
        assert_eq!(confined_avatar_path(Some(bad.into())), None, "{bad}");
    }
    assert_eq!(confined_avatar_path(None), None);

    // Set is stricter: only the bare name, so no caller can store a path at all.
    let mut s = Settings::default();
    s.apply(SettingChange::AvatarPath {
        value: Some("/data/user/0/app/files/avatar-1700000000000.webp".into()),
    });
    assert_eq!(s.avatar_path, None);
    s.apply(SettingChange::AvatarPath {
        value: Some("avatar-1700000000000.webp".into()),
    });
    assert_eq!(s.avatar_path.as_deref(), Some("avatar-1700000000000.webp"));
    s.apply(SettingChange::AvatarPath {
        value: Some("settings.json".into()),
    });
    assert_eq!(s.avatar_path, None);

    // A tampered stored value reads back dropped, and an unconfined in-memory value
    // is never written back out.
    let stored: StoredSettings =
        serde_json::from_str(r#"{"avatar_path":"/data/user/0/app/files/settings.json"}"#).unwrap();
    assert_eq!(Settings::from(stored).avatar_path, None);
    let s = Settings {
        avatar_path: Some("/data/user/0/app/files/settings.json".into()),
        ..Settings::default()
    };
    assert_eq!(StoredSettings::from(&s).avatar_path, None);
}

#[test]
fn one_unreadable_stored_field_never_loses_the_rest() {
    // A backup from a newer build (unknown variants, a retyped field) or a
    // tampered file: each bad field falls back alone, good fields survive,
    // and list entries that still parse are kept.
    let stored: StoredSettings = serde_json::from_str(
        r#"{
            "theme_mode": "Sepia",
            "timetable_view": 7,
            "otp_source": "Pigeon",
            "display_size": "110",
            "haptics": "yes",
            "pure_black": true,
            "student": "22BCE1234",
            "notify_off": ["Marks", "Teleportation", 3],
            "live_updates_off": ["Exams", "Naps"],
            "nav_tabs": ["marks", 9, "more"],
            "wrapped_seen": ["AP1", null],
            "tuned": {"dev_fetch_lanes": 3, "dev_slow_page_s": "fast"},
            "download_folder": {"Shared": {"uri": "content://x/tree/y"}},
            "mess_timings": [{"start": "7:15", "end": 540}]
        }"#,
    )
    .unwrap();
    let s = Settings::from(stored);
    assert_eq!(s.theme_mode, ThemeMode::System);
    assert_eq!(s.timetable_view, TimetableViewMode::Agenda);
    assert_eq!(s.otp_source, None);
    assert_eq!(s.display_size, 100);
    assert!(s.haptics);
    assert!(s.pure_black);
    assert_eq!(s.student.as_deref(), Some("22BCE1234"));
    assert_eq!(s.notify_off, [ChangeKind::Marks]);
    assert_eq!(s.live_updates_off, [LiveUpdateKind::Exams]);
    assert_eq!(s.nav_tabs, ["marks", "more"]);
    assert_eq!(s.wrapped_seen, ["AP1"]);
    assert_eq!(s.tunable(TunableKey::FetchLanes), 3);
    assert_eq!(s.tunable(TunableKey::SlowPage), 5);
    assert_eq!(s.download_folder, DownloadFolder::Unasked);
    assert_eq!(s.mess_timings, None);

    // Not even an object: defaults, not an error the store would overwrite.
    let stored: StoredSettings = serde_json::from_str(r#"["theme_mode"]"#).unwrap();
    assert_eq!(Settings::from(stored), Settings::default());
}

#[test]
fn restored_fields_are_normalized_like_set_ones() {
    let stored: StoredSettings = serde_json::from_str(
        r#"{
            "color_choice": "  ",
            "student": "",
            "sync_course": " ",
            "outing_contact": "",
            "mess_sheet": "",
            "design_config": " ",
            "wrapped_seen": [" AP1 ", "", "AP1"],
            "sync_otp_misses": 2147483647,
            "download_folder": {"Chosen": {"uri": "file:///sdcard/Download"}},
            "mess_timings": [{"start": 435, "end": 2147483647}]
        }"#,
    )
    .unwrap();
    let s = Settings::from(stored);
    assert_eq!(s.color_choice, None);
    assert_eq!(s.student, None);
    assert_eq!(s.sync_course, None);
    assert_eq!(s.outing_contact, None);
    assert_eq!(s.mess_sheet, None);
    assert_eq!(s.design_config, None);
    assert_eq!(s.wrapped_seen, ["AP1"]);
    assert_eq!(s.sync_health, SyncHealth::Active { otp_misses: 1 });
    assert_eq!(s.download_folder, DownloadFolder::Unasked);
    assert_eq!(s.mess_timings, None);

    // The same values set through SettingChange, and a legacy two-window
    // mess file / a real SAF tree URI, survive untouched.
    let mut s = Settings::default();
    s.apply(SettingChange::MessTimings {
        windows: Some(vec![
            MealWindow {
                start: 450,
                end: 570,
            },
            MealWindow {
                start: 750,
                end: 870,
            },
        ]),
    });
    s.apply(SettingChange::DownloadFolder {
        value: DownloadFolder::Chosen {
            uri: "content://com.android.externalstorage.documents/tree/primary%3ADownload".into(),
        },
    });
    s.apply(SettingChange::Student {
        value: Some("  ".into()),
    });
    assert_eq!(s.mess_timings.as_ref().map(Vec::len), Some(2));
    assert!(matches!(s.download_folder, DownloadFolder::Chosen { .. }));
    assert_eq!(s.student, None);
    for bad in [
        Some(Vec::new()),
        Some(vec![MealWindow {
            start: 540,
            end: 540,
        }]),
        Some(vec![MealWindow {
            start: -1,
            end: 540,
        }]),
        Some(vec![MealWindow {
            start: 0,
            end: 1441,
        }]),
        Some(vec![MealWindow { start: 0, end: 60 }; 5]),
    ] {
        s.apply(SettingChange::MessTimings { windows: bad });
        assert_eq!(s.mess_timings, None);
    }
    // An avatar name no saver minted: an unbounded digit run.
    assert!(!is_avatar_name(&format!("avatar-{}.webp", "1".repeat(64))));
}

#[test]
fn forget_student_turns_off_every_host_surface_including_assistant() {
    let mut s = Settings {
        live_updates: true,
        class_mode: true,
        calendar_sync: true,
        // Android's assistant reads saved classes/marks while this is on: the
        // next student must not inherit that exposure.
        assistant: true,
        background_sync: true,
        student: Some("22BCE0001".into()),
        avatar_path: Some("avatar-1700000000000.webp".into()),
        // The hidden Developer unlock and Inspect traffic are the unlocking
        // student's, not the device's: neither carries to the next sign-in.
        developer_enabled: true,
        inspect_traffic: true,
        ..Settings::default()
    };
    s.apply(SettingChange::ForgetStudent);
    assert!(!s.live_updates);
    assert!(!s.class_mode);
    assert!(!s.calendar_sync);
    assert!(!s.assistant);
    assert!(!s.background_sync);
    assert!(!s.developer_enabled);
    assert!(!s.inspect_traffic);
    assert_eq!(s.student, None);
    assert_eq!(s.avatar_path, None);
}

#[test]
fn normalize_nav_tabs_depends_only_on_the_first_five_distinct_ids() {
    // more among the first five distinct: exactly those five.
    assert_eq!(
        normalize_nav_tabs(["a", "b", "c", "d", "more", "e", "f"].map(str::to_owned)),
        ["a", "b", "c", "d", "more"]
    );
    // more only after five distinct: first four plus more, the rest ignored
    // however many a restored file carries.
    let mut ids: Vec<String> = ["a", "b", "c", "d", "e", "more"].map(str::to_owned).into();
    ids.extend((0..100_000).map(|i| format!("tab{i}")));
    assert_eq!(normalize_nav_tabs(ids), ["a", "b", "c", "d", "more"]);
    // Fewer than five distinct still dedupes/trims and appends more.
    assert_eq!(
        normalize_nav_tabs([" a ", "", "a", "b"].map(str::to_owned)),
        ["a", "b", "more"]
    );
    assert_eq!(normalize_nav_tabs(Vec::<String>::new()), ["more"]);
}

#[test]
fn a_restored_file_cannot_bloat_the_stored_collections() {
    // Within the store's size cap a restored/tampered file can repeat a kind
    // or an id ~10^5 times and carry ~10^5 unknown tunable keys: what is
    // retained is bounded by what the conversion can use, and the settings
    // that come out are the same as from the unrepeated file.
    let mut json = String::from(r#"{"nav_tabs":["a","b","c","d","e","more""#);
    for i in 0..100_000 {
        json.push_str(&format!(r#","tab{i}""#));
    }
    json.push_str(r#"],"notify_off":["#);
    json.push_str(&vec![r#""Marks""#; 100_000].join(","));
    json.push_str(r#"],"live_updates_off":["#);
    json.push_str(&vec![r#""Exams""#; 100_000].join(","));
    json.push_str(r#"],"tuned":{"dev_fetch_lanes":3"#);
    for i in 0..100_000 {
        json.push_str(&format!(r#","dev_unknown_{i}":1"#));
    }
    json.push_str("}}");
    let stored: StoredSettings = serde_json::from_str(&json).unwrap();
    assert_eq!(stored.nav_tabs, ["a", "b", "c", "d", "e"]);
    assert_eq!(stored.notify_off, [ChangeKind::Marks]);
    assert_eq!(stored.live_updates_off, [LiveUpdateKind::Exams]);
    assert_eq!(stored.tuned.len(), 1);
    let s = Settings::from(stored);
    assert_eq!(s.nav_tabs, ["a", "b", "c", "d", "more"]);
    assert_eq!(s.tunable(TunableKey::FetchLanes), 3);
}

#[test]
fn out_of_order_mess_timings_and_a_non_tree_download_folder_read_as_unset() {
    let mut s = Settings::default();
    // Breakfast timed at dinner: the meal lookup would pin to it all day.
    s.apply(SettingChange::MessTimings {
        windows: Some(vec![
            MealWindow {
                start: 1080,
                end: 1140,
            },
            MealWindow {
                start: 750,
                end: 840,
            },
        ]),
    });
    assert_eq!(s.mess_timings, None);
    // Starts in order but ends not: lunch outlasts dinner.
    s.apply(SettingChange::MessTimings {
        windows: Some(vec![
            MealWindow {
                start: 450,
                end: 570,
            },
            MealWindow {
                start: 750,
                end: 1300,
            },
            MealWindow {
                start: 990,
                end: 1095,
            },
        ]),
    });
    assert_eq!(s.mess_timings, None);
    // Overlapping but in meal order is the student's own timings, kept.
    s.apply(SettingChange::MessTimings {
        windows: Some(vec![
            MealWindow {
                start: 450,
                end: 780,
            },
            MealWindow {
                start: 750,
                end: 840,
            },
        ]),
    });
    assert_eq!(s.mess_timings.as_ref().map(Vec::len), Some(2));

    // An invalid list already in memory (public FFI fields) reads as the
    // default windows, never as an empty/out-of-order set.
    let invalid = Settings {
        mess_timings: Some(Vec::new()),
        ..Settings::default()
    };
    assert_eq!(invalid.mess_windows(), Settings::default().mess_windows());
    assert!(!invalid.mess_windows().is_empty());

    // A content: URI that names no SAF tree is not a chosen folder: the
    // ask-where prompt must come back instead of downloads failing.
    for bad in [
        "content://com.android.externalstorage.documents",
        "content://com.android.externalstorage.documents/document/primary%3ADownload",
        "content://com.android.externalstorage.documents/tree/",
        "content:///tree/primary%3ADownload",
        "content://user@evil/tree/primary%3ADownload",
        "content://com.android.externalstorage.documents/tree/primary%3ADownload?x=1",
        "content://com.android.externalstorage.documents/tree//primary%3ADownload",
        "content://com.android.externalstorage.documents/tree/primary%3A\\Download",
        "content://com.android.externalstorage.documents\\tree/primary%3ADownload",
    ] {
        s.apply(SettingChange::DownloadFolder {
            value: DownloadFolder::Chosen { uri: bad.into() },
        });
        assert_eq!(s.download_folder, DownloadFolder::Unasked, "{bad}");
    }
    s.apply(SettingChange::DownloadFolder {
        value: DownloadFolder::Chosen {
            uri: "content://com.android.externalstorage.documents/tree/primary%3ADownload".into(),
        },
    });
    assert!(matches!(s.download_folder, DownloadFolder::Chosen { .. }));
}

#[test]
fn overlong_text_and_wrapped_ids_read_as_unset_not_retained() {
    // settings.json round-trips through backup: a restored/tampered file
    // within the store's 4 MiB cap could carry a megabyte student/design
    // string or ~10^5 Wrapped ids, retained and cloned into every snapshot
    // and re-persisted on every set. Over-long reads as unset, like blank;
    // values the app itself writes are far inside the bounds.
    let huge = "x".repeat(100_000);
    let mut json = String::from(r#"{"wrapped_seen":["AP2024251""#);
    for i in 0..100_000 {
        json.push_str(&format!(r#","SEM{i}""#));
    }
    json.push_str(&format!(
        r#"],"student":"{huge}","design_config":"{huge}","outing_contact":"9876543210"}}"#
    ));
    let stored: StoredSettings = serde_json::from_str(&json).unwrap();
    // Bounded as read, not just in the conversion.
    assert_eq!(stored.wrapped_seen.len(), WRAPPED_IDS_MAX);
    let s = Settings::from(stored);
    assert_eq!(s.wrapped_seen.len(), WRAPPED_IDS_MAX);
    assert!(s.wrapped_seen.contains(&"AP2024251".to_owned()));
    assert_eq!(s.student, None);
    // 100k is inside the design bound (Kotlin discards past 512k); a
    // megabyte is not.
    assert_eq!(s.design_config.as_ref().map(String::len), Some(100_000));
    assert_eq!(s.outing_contact.as_deref(), Some("9876543210"));

    let mut s = Settings::default();
    s.apply(SettingChange::Student {
        value: Some("y".repeat(MAX_TEXT_BYTES + 1)),
    });
    assert_eq!(s.student, None);
    s.apply(SettingChange::DesignConfig {
        value: Some("y".repeat(MAX_DESIGN_CONFIG_BYTES + 1)),
    });
    assert_eq!(s.design_config, None);
    s.apply(SettingChange::WrappedSeen {
        ids: vec!["z".repeat(WRAPPED_ID_MAX_BYTES + 1), "AP2024251".into()],
    });
    assert_eq!(s.wrapped_seen, ["AP2024251"]);
    // A nav id and a download URI past any real one likewise drop.
    assert_eq!(
        normalize_nav_tabs(vec!["n".repeat(NAV_TAB_ID_MAX_BYTES + 1), "marks".into()]),
        ["marks", "more"]
    );
    s.apply(SettingChange::DownloadFolder {
        value: DownloadFolder::Chosen {
            uri: format!(
                "content://com.android.externalstorage.documents/tree/{}",
                "d".repeat(MAX_DOWNLOAD_URI_BYTES)
            ),
        },
    });
    assert_eq!(s.download_folder, DownloadFolder::Unasked);
}

#[test]
fn lane_floor_never_reads_above_the_ceiling() {
    // Min and Max are tuned/restored independently: crossed, the queue runs
    // at Max, so the floor every reader sees must too — while the stored
    // pair survives for when Max is raised again.
    let mut s = Settings::default();
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMin,
        value: Some(40),
    });
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    assert_eq!(s.tunable(TunableKey::FetchLanesMax), 1);
    assert_eq!(s.tunable(TunableKey::FetchLanesMin), 1);
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: None,
    });
    assert_eq!(s.tunable(TunableKey::FetchLanesMin), 40);
    // The starting lanes read clamped into the floor..=ceiling the queue
    // runs in, while the stored start survives for when they move back.
    assert_eq!(s.tunable(TunableKey::FetchLanes), 40);
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMin,
        value: None,
    });
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: Some(1),
    });
    assert_eq!(s.tunable(TunableKey::FetchLanes), 1);
    s.apply(SettingChange::Tunable {
        key: TunableKey::FetchLanesMax,
        value: None,
    });
    assert_eq!(s.tunable(TunableKey::FetchLanes), 10);
}

#[test]
fn inspect_traffic_never_outlives_the_developer_unlock() {
    let mut s = Settings::default();
    // Cannot be turned on without the unlock, by either change shape.
    s.apply(SettingChange::InspectTraffic { value: true });
    assert!(!s.inspect_traffic);
    s.apply(SettingChange::Switch {
        key: SwitchKey::InspectTraffic,
        value: true,
    });
    assert!(!s.inspect_traffic);
    // With the unlock it turns on; turning Developer off turns it off.
    s.apply(SettingChange::DeveloperEnabled { value: true });
    s.apply(SettingChange::InspectTraffic { value: true });
    assert!(s.inspect_traffic);
    s.apply(SettingChange::DeveloperEnabled { value: false });
    assert!(!s.developer_enabled);
    assert!(!s.inspect_traffic);
    // A restored/persisted pair with inspect on but no unlock reads and
    // writes back off; with the unlock it survives.
    let stored: StoredSettings =
        serde_json::from_str(r#"{"developer_enabled":false,"inspect_traffic":true}"#).unwrap();
    assert!(!Settings::from(stored).inspect_traffic);
    let s = Settings {
        inspect_traffic: true,
        ..Settings::default()
    };
    assert!(!StoredSettings::from(&s).inspect_traffic);
    let stored: StoredSettings =
        serde_json::from_str(r#"{"developer_enabled":true,"inspect_traffic":true}"#).unwrap();
    assert!(Settings::from(stored).inspect_traffic);
}

#[test]
fn control_characters_drop_text_fields_but_not_design_json_whitespace() {
    let mut s = Settings::default();
    for bad in ["22BCE\nINFO forged", "98765\t43210", "blue\u{7}"] {
        s.apply(SettingChange::Student {
            value: Some(bad.into()),
        });
        assert_eq!(s.student, None, "{bad:?}");
    }
    s.apply(SettingChange::Student {
        value: Some("22BCE1234".into()),
    });
    assert_eq!(s.student.as_deref(), Some("22BCE1234"));
    // Pretty-printed design JSON keeps its whitespace; other controls drop it.
    s.apply(SettingChange::DesignConfig {
        value: Some("{\n\t\"v\": 1\r\n}".into()),
    });
    assert!(s.design_config.is_some());
    s.apply(SettingChange::DesignConfig {
        value: Some("{\"v\":1}\u{7}".into()),
    });
    assert_eq!(s.design_config, None);
    // The same on load.
    let stored: StoredSettings =
        serde_json::from_str(r#"{"student":"22BCE\nforged","outing_contact":"9876543210"}"#)
            .unwrap();
    let s = Settings::from(stored);
    assert_eq!(s.student, None);
    assert_eq!(s.outing_contact.as_deref(), Some("9876543210"));
}

#[test]
fn bidi_format_characters_drop_text_and_ids_but_zwj_names_survive() {
    // Bidi overrides/isolates are format characters, not controls, so the
    // control check alone let a restored value reorder how a row renders.
    let mut s = Settings::default();
    for bad in [
        "22BCE\u{202e}4321",
        "\u{2066}22BCE1234\u{2069}",
        "blue\u{feff}",
    ] {
        s.apply(SettingChange::Student {
            value: Some(bad.into()),
        });
        assert_eq!(s.student, None, "{bad:?}");
    }
    // A zero-width joiner is legitimate in an Indic sheet name.
    s.apply(SettingChange::MessSheet {
        value: Some("विशेष\u{200d}मेनू".into()),
    });
    assert!(s.mess_sheet.is_some());
    // Nav-tab and Wrapped ids carrying one are no route/semester either.
    assert_eq!(
        normalize_nav_tabs(vec!["marks\u{202e}".into(), "grades".into()]),
        ["grades", "more"]
    );
    s.apply(SettingChange::WrappedSeen {
        ids: vec!["AP1\u{2066}".into(), "AP2".into()],
    });
    assert_eq!(s.wrapped_seen, ["AP2"]);
    // A download-folder URI is ASCII (authority + percent-encoded id):
    // a raw bidi override in it is no picker-minted tree URI.
    s.apply(SettingChange::DownloadFolder {
        value: DownloadFolder::Chosen {
            uri: "content://com.android.externalstorage.documents/tree/primary%3A\u{202e}Download"
                .into(),
        },
    });
    assert_eq!(s.download_folder, DownloadFolder::Unasked);
}
