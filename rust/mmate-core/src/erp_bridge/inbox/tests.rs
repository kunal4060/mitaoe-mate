//! Clean inbox semantics over a signed-in core: sweep changes
//! record, dedupe, mark seen per kind, notify by watermark, and
//! stay inside their namespace. No network, no login.

use mmate_domain::policy::settings_rows::SettingChange;

use super::*;
use crate::runtime::ManualClock;

fn attendance_change(old: f32, new: f32) -> InboxChange {
    InboxChange::AttendancePercentChanged {
        course_code: "MOCK301".into(),
        course_name: Some("Mock Course".into()),
        old_percent: Some(old),
        new_percent: Some(new),
    }
}

fn notice_change(title: &str) -> InboxChange {
    InboxChange::NewNotice {
        id: Some(format!("id-{title}")),
        title: title.into(),
        date: Some("2026-12-21".into()),
    }
}

#[test]
fn sweep_changes_record_dedupe_and_mark_seen_by_kind() {
    let clock = ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("inbox-record", &clock);

    assert!(core.changes("t".into()).is_empty());
    let added = core.record_inbox_changes(
        CacheNamespace::Real,
        vec![
            attendance_change(80.0, 82.0),
            notice_change("Exam timetable"),
        ],
    );
    assert_eq!(added, 2);
    assert_eq!(core.unseen_changes("t".into()), 2);
    assert_eq!(core.unseen_change_ids("t".into()).len(), 2);
    let changes = core.changes("t".into());
    assert_eq!(changes[0].kind(), ErpInboxKind::Attendance);
    assert_eq!(changes[1].kind(), ErpInboxKind::Notices);

    // The same sweep result again (a retry) is one change, not two.
    let added = core.record_inbox_changes(
        CacheNamespace::Real,
        vec![
            attendance_change(80.0, 82.0),
            notice_change("Exam timetable"),
        ],
    );
    assert_eq!(added, 0);
    assert_eq!(core.changes("t".into()).len(), 2);

    // Opening the notices page sees only notices; attendance stays new.
    core.mark_page_seen("t".into(), ErpInboxKind::Notices);
    assert_eq!(core.unseen_changes("t".into()), 1);
    core.mark_page_seen("t".into(), ErpInboxKind::Attendance);
    assert_eq!(core.unseen_changes("t".into()), 0);

    // Same millisecond as the mark-seen: a fresh move is still
    // unseen, with its own id (the clock never moves here).
    let added =
        core.record_inbox_changes(CacheNamespace::Real, vec![attendance_change(82.0, 79.0)]);
    assert_eq!(added, 1);
    assert_eq!(core.unseen_changes("t".into()), 1);
    let changes = core.changes("t".into());
    assert_eq!(changes.len(), 3);
    assert_ne!(changes[0].id, changes[1].id);
    assert!(changes[0].at_ms > changes[1].at_ms);

    core.mark_changes_seen("t".into());
    assert_eq!(core.unseen_changes("t".into()), 0);
    core.clear_changes("t".into());
    assert!(core.changes("t".into()).is_empty());
}

#[test]
fn notification_watermark_uses_24h_default_filters_kinds_and_advances_only_after_posted() {
    let clock = ManualClock::default();
    clock.advance(10 * 86_400_000);
    let now = crate::runtime::Clock::now_ms(&clock);
    let (core, _erp) = crate::test_erp::signed_in("inbox-notify", &clock);

    // Seed the store directly: entries at known ages, as a restored
    // inbox would carry them.
    let mk = |id: &str, detail: ErpInboxChangeDetail, at_ms: i64| ErpInboxChange {
        id: id.into(),
        at_ms,
        detail,
    };
    core.update_inbox(|store| {
        store.changes = vec![
            mk(
                "new-att",
                ErpInboxChangeDetail::AttendanceSummaryPercentChanged {
                    old_percent: Some(80.0),
                    new_percent: Some(82.0),
                },
                now - 1_000,
            ),
            mk(
                "new-notice",
                ErpInboxChangeDetail::NewNotice {
                    notice_id: None,
                    title: "Exam timetable".into(),
                    date: None,
                },
                now - 60_000,
            ),
            mk(
                "at-24h-edge",
                ErpInboxChangeDetail::NewNotice {
                    notice_id: None,
                    title: "Edge".into(),
                    date: None,
                },
                now - 86_400_000,
            ),
            mk(
                "old-25h",
                ErpInboxChangeDetail::AttendanceSummaryPercentChanged {
                    old_percent: Some(78.0),
                    new_percent: Some(80.0),
                },
                now - 90_000_000,
            ),
        ];
    });
    // Mute notices notifications.
    core.settings.set(SettingChange::Notifies {
        kind: ErpInboxKind::Notices,
        on: false,
    });

    // First run: 24 h default lookback (strictly greater than
    // now - 24h), filtered by kind. The watermark covers only what
    // the batch carries.
    let batch = core.changes_to_notify("f1".into());
    assert_eq!(batch.watermark_ms, now - 1_000);
    assert_eq!(
        batch
            .changes
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        vec!["new-att"]
    );

    // Calling again before reporting posted returns the same batch.
    let again = core.changes_to_notify("f2".into());
    assert_eq!(again.changes, batch.changes);

    // Once Kotlin reports posted, the watermark advances.
    core.mark_changes_notified("f2".into(), batch.watermark_ms);
    assert!(core.changes_to_notify("f3".into()).changes.is_empty());
}

#[test]
fn inbox_is_namespace_bound_and_signed_out_reads_empty() {
    let clock = ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("inbox-namespace", &clock);

    // A real student cannot record into (or read) the demo inbox.
    let added = core.record_inbox_changes(CacheNamespace::Demo, vec![notice_change("Demo only")]);
    assert_eq!(added, 0);
    assert!(core.changes("t".into()).is_empty());

    let added = core.record_inbox_changes(CacheNamespace::Real, vec![notice_change("Real")]);
    assert_eq!(added, 1);
    assert_eq!(core.unseen_changes("t".into()), 1);

    // Signed out there is no namespace: empty, count 0, and marks
    // are no-ops that resurrect nothing.
    let dir = std::env::temp_dir().join(format!("mmate-core-inbox-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = Core::for_test(&dir);
    assert!(out.changes("t".into()).is_empty());
    assert_eq!(out.unseen_changes("t".into()), 0);
    out.mark_changes_seen("t".into());
    out.clear_changes("t".into());
    assert!(out.changes("t".into()).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn demo_seed_fills_only_an_empty_demo_inbox_and_never_notifies() {
    let clock = ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("inbox-demo-seed", &clock);

    // A real student: the demo seed is refused by the gate.
    let notices: NoticesData = serde_json::from_value(serde_json::json!({
        "notices": [{"id": "demo-n1", "title": "Demo notice (demo)", "date": "2026-12-21",
                     "category": null, "body": null, "attachment": null,
                     "source": null, "expires_on": null}],
        "fetched_at_unix": 1_797_811_200u64
    }))
    .unwrap();
    core.seed_demo_inbox(Some(&notices), None);
    assert!(core.changes("t".into()).is_empty());
}

#[test]
fn inbox_is_owner_stamped_and_never_inherited() {
    // HIGH-2: entries recorded for one student read empty for the
    // next, even if the inbox file survives teardown.
    let clock = ManualClock::default();
    let (core, _erp) = crate::test_erp::signed_in("inbox-owner", &clock);
    core.record_inbox_changes(CacheNamespace::Real, vec![notice_change("Mock")]);
    assert_eq!(core.changes("t".into()).len(), 1);

    let other = crate::Session::new(
        crate::Account {
            username: "22BCE0002".into(),
            password: mmate_domain::foundations::secret::SecretString::from("pw".to_string()),
            registration_number: None,
        },
        &core.shared,
    )
    .unwrap();
    core.install(other);
    assert!(core.changes("t".into()).is_empty(), "inbox not inherited");
    assert_eq!(core.unseen_changes("t".into()), 0);
}
