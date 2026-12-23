//! Sweep tests: planner rules as pure values, executor over the
//! in-memory filesystem mock and a scripted mock transport — no
//! network, no session, no credentials anywhere. Bodies are the
//! `erp-proto` mock fixtures (invented values, recon-verified
//! columns).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use erp_proto::cache_guard::KeepReason;
use erp_proto::pagespec::{ATTENDANCE, ATTENDANCE_HISTORY, FEES, Query};

use super::*;
use crate::store::fs::InMemoryFs;

const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3_600;
const DAY: u64 = 24 * HOUR;

/// Every active page's mock fixture body, by registry name.
fn fixture(page: &str) -> &'static str {
    match page {
        "dashboard" => include_str!("../../../../erp-proto/fixtures/dashboard.html"),
        "attendance" => include_str!("../../../../erp-proto/fixtures/attendance.html"),
        "attendance_history" => {
            include_str!("../../../../erp-proto/fixtures/attendance_history.html")
        }
        "timetable" => include_str!("../../../../erp-proto/fixtures/timetable.html"),
        "internal_marks" => include_str!("../../../../erp-proto/fixtures/internal_marks.html"),
        "internal_marks_detail" => {
            include_str!("../../../../erp-proto/fixtures/internal_marks_detail.html")
        }
        "marks_details" => include_str!("../../../../erp-proto/fixtures/marks_details.html"),
        "results" => include_str!("../../../../erp-proto/fixtures/results.html"),
        "fees" => include_str!("../../../../erp-proto/fixtures/fees.html"),
        "notices" => include_str!("../../../../erp-proto/fixtures/notices.html"),
        "exam_schedule" => include_str!("../../../../erp-proto/fixtures/exam_schedule.html"),
        "exam_registration" => {
            include_str!("../../../../erp-proto/fixtures/exam_registration.html")
        }
        "admit_card" => include_str!("../../../../erp-proto/fixtures/admit_card.html"),
        "profile" => include_str!("../../../../erp-proto/fixtures/profile.html"),
        "student_detail" => include_str!("../../../../erp-proto/fixtures/student_detail.html"),
        "course_registered" => {
            include_str!("../../../../erp-proto/fixtures/course_registered.html")
        }
        "od_records" => include_str!("../../../../erp-proto/fixtures/od_records.html"),
        "placement" => include_str!("../../../../erp-proto/fixtures/placement.html"),
        "holidays" => include_str!("../../../../erp-proto/fixtures/holidays.html"),
        "assignments" => include_str!("../../../../erp-proto/fixtures/assignments.html"),
        "mentor" => include_str!("../../../../erp-proto/fixtures/mentor.html"),
        "feedback" => include_str!("../../../../erp-proto/fixtures/feedback.html"),
        "grievance_history" => {
            include_str!("../../../../erp-proto/fixtures/grievance_history.html")
        }
        "disciplinary" => include_str!("../../../../erp-proto/fixtures/disciplinary.html"),
        "revaluation_details" => {
            include_str!("../../../../erp-proto/fixtures/revaluation_details.html")
        }
        other => panic!("no fixture for {other}"),
    }
}

/// Scripted transport: fixture body per page by default, per
/// `(page, course_code)` overrides for failures/drift/changes, and a
/// call log so tests can prove what was (and was never) fetched.
#[derive(Default)]
struct MockTransport {
    scripted: HashMap<(String, String), Result<String, ErpError>>,
    calls: Vec<(String, String)>,
}

impl MockTransport {
    fn script(&mut self, page: &str, outcome: Result<String, ErpError>) {
        self.scripted
            .insert((page.to_string(), String::new()), outcome);
    }

    fn called_pages(&self) -> Vec<&str> {
        self.calls.iter().map(|(page, _)| page.as_str()).collect()
    }
}

impl ErpTransport for MockTransport {
    fn fetch(&mut self, request: &FetchRequest) -> Result<FetchedPage, ErpError> {
        let course = request
            .args
            .iter()
            .find(|(name, _)| name == "course_code")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        self.calls.push((request.page.to_string(), course.clone()));
        if let Some(outcome) = self
            .scripted
            .get(&(request.page.to_string(), course))
            .or_else(|| {
                self.scripted
                    .get(&(request.page.to_string(), String::new()))
            })
        {
            return outcome.clone().map(FetchedPage::Body);
        }
        Ok(FetchedPage::Body(fixture(request.page).to_string()))
    }
}

fn term() -> TermKey {
    TermKey::new("2026-27", "Sem 5").unwrap()
}

fn request(now_unix: u64) -> SweepRequest {
    SweepRequest {
        term: Some(term()),
        generation: None,
        now_unix,
        mode: SweepMode::StaleOnly,
    }
}

fn stamp(page: &RegistryPage, fetched_at_unix: u64, generation: u64) -> PageStamp {
    PageStamp {
        term: page.term_scoped.then(term),
        generation: SyncGeneration(generation),
        fetched_at_unix,
        schema_version: page.schema_version,
    }
}

fn page(name: &str) -> RegistryPage {
    registry_page(name).unwrap()
}

// ---------------------------------------------------------------------------
// Planner
// ---------------------------------------------------------------------------

#[test]
fn registry_is_22_active_pages_without_disabled_or_payment() {
    let pages = registry();
    assert_eq!(pages.len(), 22);
    // Disabled/flagged specs (hostel_fees payment-routed;
    // marks_details/disciplinary/revaluation_details have no real
    // menu/tab route) are never in the active registry.
    for disabled in [
        "hostel_fees",
        "marks_details",
        "disciplinary",
        "revaluation_details",
    ] {
        assert!(
            pages.iter().all(|page| page.name != disabled),
            "{disabled} must not be active"
        );
    }
    assert!(
        pages.iter().all(|page| !page.is_excluded()),
        "no active page may route through a payment/disabled nav"
    );
    let popups: Vec<(&str, Option<&str>)> = pages
        .iter()
        .filter(|page| page.is_popup())
        .map(|page| (page.name, page.nav.popup_of))
        .collect();
    assert_eq!(
        popups,
        [
            ("attendance_history", Some("attendance")),
            ("internal_marks_detail", Some("internal_marks")),
        ]
    );
    // Defence in depth: a fabricated payment/disabled spec is excluded
    // even though the registry holds none.
    let mut payment = page("fees");
    payment.nav = NavSpec {
        menu_section: Some("Academic"),
        menu_subsection: Some("Student Related"),
        menu_label: Some("Online Payment"),
        tab_label: None,
        dashboard_widget: None,
        popup_of: None,
    };
    assert!(payment.is_excluded());
    // A payment tab/widget behind a benign menu label is excluded
    // too: every label that can route the fetch is checked.
    let mut payment_tab = page("fees");
    payment_tab.nav.tab_label = Some("Pay Now");
    assert!(payment_tab.is_excluded());
    let mut payment_widget = page("dashboard");
    payment_widget.nav.dashboard_widget = Some("Online Payment");
    assert!(payment_widget.is_excluded());
    let mut hostel = page("fees");
    hostel.name = "hostel_fees";
    assert!(hostel.is_excluded());
}

#[test]
fn planner_skips_fresh_and_plans_missing_and_expired_at_ttl_boundary() {
    let attendance = page("attendance");
    let timetable = page("timetable");
    let mut inputs = SweepInputs::default();
    // One second inside the TTL: fresh. Exactly at the TTL: expired.
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(stamp(
            &attendance,
            NOW - attendance.freshness_ttl_secs + 1,
            4,
        )),
    );
    inputs.stamps.insert(
        PageKey::plain("timetable"),
        StampState::Present(stamp(&timetable, NOW - timetable.freshness_ttl_secs, 4)),
    );
    inputs
        .popup_courses
        .insert("attendance", vec!["MOCK301".to_string()]);
    inputs.popup_courses.insert("internal_marks", Vec::new());

    let plan = plan(&request(NOW), &inputs);
    let due: HashMap<&str, DueReason> = plan
        .steps
        .iter()
        .map(|step| (step.key.page, step.due))
        .collect();
    assert_eq!(
        due.get("timetable"),
        Some(&DueReason::Expired {
            age_secs: timetable.freshness_ttl_secs,
            ttl_secs: timetable.freshness_ttl_secs,
        })
    );
    assert_eq!(due.get("dashboard"), Some(&DueReason::Missing));
    assert!(!due.contains_key("attendance"), "fresh page not planned");
    assert!(plan.skipped.iter().any(|skipped| {
        skipped.key.page == "attendance" && matches!(skipped.reason, SkipReason::Fresh { .. })
    }));
    // The popup of a fresh parent is still planned (its own cache is
    // absent), right after the parent's slot.
    let history_at = plan
        .steps
        .iter()
        .position(|step| step.key.page == "attendance_history")
        .unwrap();
    assert_eq!(plan.steps[history_at].key.course_code(), Some("MOCK301"));
    assert_eq!(plan.steps[history_at - 1].key.page, "dashboard");
    // Generation derived past the newest stamp in the snapshot.
    assert_eq!(plan.generation, SyncGeneration(5));
}

#[test]
fn planner_without_term_plans_every_page_termless() {
    // The term is a label, never a gate: termless, every plain page
    // is due as usual (term-scoped ones file under `~current`) and
    // the popups defer to executor expansion exactly as labelled.
    let mut req = request(NOW);
    req.term = None;
    let plan = plan(&req, &SweepInputs::default());
    assert_eq!(plan.steps.len(), 20, "all 20 plain pages planned");
    assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    assert_eq!(
        plan.deferred_popups,
        ["attendance_history", "internal_marks_detail"]
    );
    for name in ["attendance", "timetable", "fees", "notices"] {
        assert!(
            plan.steps.iter().any(|step| step.key.page == name),
            "{name} planned termless"
        );
    }
    // Known popup courses plan termless too, right after the parent.
    let mut inputs = SweepInputs::default();
    inputs
        .popup_courses
        .insert("attendance", vec!["MOCK301".to_string()]);
    inputs.popup_courses.insert("internal_marks", Vec::new());
    let plan = super::plan(&req, &inputs);
    assert_eq!(plan.steps.len(), 21);
    assert!(plan.skipped.is_empty(), "{:?}", plan.skipped);
    assert!(plan.deferred_popups.is_empty());
    let history_at = plan
        .steps
        .iter()
        .position(|step| step.key.page == "attendance_history")
        .unwrap();
    assert_eq!(plan.steps[history_at].key.course_code(), Some("MOCK301"));
    assert_eq!(plan.steps[history_at - 1].key.page, "attendance");
}

#[test]
fn planner_term_label_absence_never_makes_a_fresh_stamp_stale() {
    // Only two known, different labels mismatch (covered above).
    // A fresh `~current` stamp under a labelled request, and a
    // fresh labelled stamp under a termless request, both stay
    // fresh: the label's absence is not staleness.
    let attendance = page("attendance");
    let mut unlabelled = stamp(&attendance, NOW, 1);
    unlabelled.term = None;
    let mut inputs = SweepInputs::default();
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(unlabelled),
    );
    inputs.popup_courses.insert("attendance", Vec::new());
    inputs.popup_courses.insert("internal_marks", Vec::new());
    let labelled = plan(&request(NOW), &inputs);
    assert!(
        labelled.skipped.iter().any(|skipped| {
            skipped.key.page == "attendance" && matches!(skipped.reason, SkipReason::Fresh { .. })
        }),
        "unlabelled fresh stamp refetched for its label alone"
    );

    let mut inputs = SweepInputs::default();
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(stamp(&attendance, NOW, 1)),
    );
    inputs.popup_courses.insert("attendance", Vec::new());
    inputs.popup_courses.insert("internal_marks", Vec::new());
    let mut req = request(NOW);
    req.term = None;
    let termless = plan(&req, &inputs);
    assert!(
        termless.skipped.iter().any(|skipped| {
            skipped.key.page == "attendance" && matches!(skipped.reason, SkipReason::Fresh { .. })
        }),
        "labelled fresh stamp refetched by a termless sweep"
    );
}

#[test]
fn planner_refetches_schema_term_and_future_mismatches() {
    let attendance = page("attendance");
    let notices = page("notices");
    let fees = page("fees");
    let mut inputs = SweepInputs::default();
    let mut wrong_schema = stamp(&attendance, NOW, 1);
    wrong_schema.schema_version += 1;
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(wrong_schema),
    );
    let mut wrong_term = stamp(&page("timetable"), NOW, 1);
    wrong_term.term = Some(TermKey::new("2025-26", "Sem 5").unwrap());
    inputs
        .stamps
        .insert(PageKey::plain("timetable"), StampState::Present(wrong_term));
    inputs.stamps.insert(
        PageKey::plain("notices"),
        StampState::Present(stamp(&notices, NOW + DAY, 1)),
    );
    // Small future skew stays fresh; unreadable cache is skipped, not
    // fetched over.
    inputs.stamps.insert(
        PageKey::plain("fees"),
        StampState::Present(stamp(&fees, NOW + 60, 1)),
    );
    inputs
        .stamps
        .insert(PageKey::plain("profile"), StampState::Unreadable);

    let plan = plan(&request(NOW), &inputs);
    let due: HashMap<&str, DueReason> = plan
        .steps
        .iter()
        .map(|step| (step.key.page, step.due))
        .collect();
    assert!(matches!(
        due.get("attendance"),
        Some(DueReason::SchemaMismatch { .. })
    ));
    assert_eq!(due.get("timetable"), Some(&DueReason::TermMismatch));
    assert!(matches!(
        due.get("notices"),
        Some(DueReason::FutureDated { .. })
    ));
    assert!(!due.contains_key("fees"));
    assert!(plan.skipped.iter().any(|skipped| {
        skipped.key.page == "profile" && skipped.reason == SkipReason::CacheUnreadable
    }));
}

#[test]
fn planner_expands_popups_after_parent_deduped_and_validated() {
    let mut inputs = SweepInputs::default();
    inputs.popup_courses.insert(
        "attendance",
        vec![
            "MOCK301".to_string(),
            " MOCK301 ".to_string(),
            "".to_string(),
            "BAD\nCODE".to_string(),
            "MOCK302".to_string(),
        ],
    );
    // internal_marks parent unknown: its popup defers to the executor.
    let plan = plan(&request(NOW), &inputs);
    let order: Vec<(&str, Option<&str>)> = plan
        .steps
        .iter()
        .map(|step| (step.key.page, step.key.course_code()))
        .collect();
    let attendance_at = order
        .iter()
        .position(|(name, _)| *name == "attendance")
        .unwrap();
    assert_eq!(
        &order[attendance_at..attendance_at + 3],
        [
            ("attendance", None),
            ("attendance_history", Some("MOCK301")),
            ("attendance_history", Some("MOCK302")),
        ],
        "popups immediately after parent, duplicates collapsed"
    );
    assert_eq!(
        plan.skipped
            .iter()
            .filter(|skipped| matches!(skipped.reason, SkipReason::InvalidCourseCode { .. }))
            .count(),
        2,
        "blank and control-character codes are refused, not fetched"
    );
    assert_eq!(plan.deferred_popups, ["internal_marks_detail"]);
}

#[test]
fn planner_force_all_and_supplied_generation() {
    let attendance = page("attendance");
    let mut inputs = SweepInputs::default();
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(stamp(&attendance, NOW, 9)),
    );
    let mut req = request(NOW);
    req.mode = SweepMode::ForceAll;
    req.generation = Some(SyncGeneration(42));
    let plan = plan(&req, &inputs);
    assert_eq!(plan.generation, SyncGeneration(42));
    assert!(
        plan.steps
            .iter()
            .any(|step| { step.key.page == "attendance" && step.due == DueReason::Forced })
    );
    // First-ever sweep derives generation 1.
    let first = super::plan(&request(NOW), &SweepInputs::default());
    assert_eq!(first.generation, SyncGeneration(1));
}

#[test]
fn planner_generation_floor_covers_invisible_and_burned_generations() {
    let attendance = page("attendance");
    let mut inputs = SweepInputs::default();
    inputs.stamps.insert(
        PageKey::plain("attendance"),
        StampState::Present(stamp(&attendance, NOW, 4)),
    );
    // Counter ahead of every visible stamp (a higher generation sits
    // under another term, or was burned by a sweep that stored
    // nothing): derive past the counter, never reuse.
    inputs.generation_floor = Some(SyncGeneration(9));
    assert_eq!(plan(&request(NOW), &inputs).generation, SyncGeneration(10));
    // Counter behind the stamps (envelopes stored before the counter
    // existed): derive past the stamps.
    inputs.generation_floor = Some(SyncGeneration(2));
    assert_eq!(plan(&request(NOW), &inputs).generation, SyncGeneration(5));
    // A supplied generation still wins over both.
    let mut req = request(NOW);
    req.generation = Some(SyncGeneration(42));
    inputs.generation_floor = Some(SyncGeneration(9));
    assert_eq!(plan(&req, &inputs).generation, SyncGeneration(42));
}

// ---------------------------------------------------------------------------
// Inbox diffs
// ---------------------------------------------------------------------------

#[test]
fn inbox_diff_primes_on_first_fetch_and_dedupes_notices() {
    let notices: Value = serde_json::json!({
        "notices": [
            {"id": "n1", "title": "Old", "date": "2026-12-01"},
            {"title": "No id notice", "date": "2026-12-02"}
        ]
    });
    assert!(diff_inbox("notices", None, &notices).is_empty());
    let newer: Value = serde_json::json!({
        "notices": [
            {"id": "n1", "title": "Old", "date": "2026-12-01"},
            {"title": "  No   id notice ", "date": "2026-12-02"},
            {"id": "n2", "title": "Fresh", "date": "2026-12-20"},
            {"id": "n2", "title": "Fresh", "date": "2026-12-20"}
        ]
    });
    assert_eq!(
        diff_inbox("notices", Some(&notices), &newer),
        [InboxChange::NewNotice {
            id: Some("n2".to_string()),
            title: "Fresh".to_string(),
            date: Some("2026-12-20".to_string()),
        }]
    );
    // Removed notices and other pages produce nothing.
    assert!(diff_inbox("notices", Some(&newer), &notices).is_empty());
    assert!(diff_inbox("fees", Some(&notices), &newer).is_empty());
}

#[test]
fn inbox_diff_attendance_percent_moves_only_for_known_courses() {
    let old: Value = serde_json::json!({
        "summary": {"percent": 81.11},
        "courses": [
            {"course_code": "MOCK301", "course_name": "DS", "erp_percent": 85.0},
            {"course_code": "MOCK302", "course_name": "OS", "erp_percent": null}
        ]
    });
    let new: Value = serde_json::json!({
        "summary": {"percent": 81.11},
        "courses": [
            {"course_code": "MOCK301", "course_name": "DS", "erp_percent": 85.004},
            {"course_code": "MOCK302", "course_name": "OS", "erp_percent": 71.05},
            {"course_code": "MOCK999", "course_name": "New", "erp_percent": 50.0}
        ]
    });
    // Sub-precision wobble is not a change; null -> printed is; a
    // brand-new course is enrolment data, not a percent move.
    assert_eq!(
        diff_inbox("attendance", Some(&old), &new),
        [InboxChange::AttendancePercentChanged {
            course_code: "MOCK302".to_string(),
            course_name: Some("OS".to_string()),
            old_percent: None,
            new_percent: Some(71.05),
        }]
    );
}

// ---------------------------------------------------------------------------
// Executor over mock transport + in-memory cache
// ---------------------------------------------------------------------------

fn cache(fs: &InMemoryFs) -> NamespacedCache<'_> {
    NamespacedCache {
        cache: ErpCache::new(fs, PathBuf::from("/data")),
        namespace: CacheNamespace::Real,
    }
}

#[test]
fn first_sweep_stores_every_page_and_expands_popups_after_parents() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    let report = run_sweep(&cache, &mut transport, &request(NOW));

    assert_eq!(report.generation, SyncGeneration(1));
    assert_eq!(report.aborted, None);
    // 20 plain pages + 3 attendance histories + 3 internal-marks
    // details, expanded from the freshly fetched parents.
    assert_eq!(report.outcomes.len(), 26, "{:?}", report.outcomes);
    assert_eq!(report.stored_count(), 26, "{:?}", report.outcomes);
    assert_eq!(report.failed_count(), 0);
    assert!(
        report.deferred_popups.is_empty(),
        "both popups expanded from their freshly stored parents"
    );
    assert!(report.changes.is_empty(), "first fetch primes the inbox");
    assert_eq!(transport.calls.len(), 26);
    assert!(
        !transport.called_pages().contains(&"hostel_fees"),
        "disabled hostel fees are never fetched"
    );
    // Popup steps run immediately after their parent.
    let order: Vec<(&str, Option<&str>)> = report
        .outcomes
        .iter()
        .map(|outcome| (outcome.key.page, outcome.key.course_code()))
        .collect();
    let attendance_at = order
        .iter()
        .position(|(name, _)| *name == "attendance")
        .unwrap();
    assert_eq!(
        &order[attendance_at..attendance_at + 4],
        [
            ("attendance", None),
            ("attendance_history", Some("MOCK301")),
            ("attendance_history", Some("MOCK302")),
            ("attendance_history", Some("MOCK303")),
        ]
    );
    let marks_at = order
        .iter()
        .position(|(name, _)| *name == "internal_marks")
        .unwrap();
    assert_eq!(order[marks_at + 1].0, "internal_marks_detail");
    // One generation stamps the whole sweep: term page, global page
    // and popup alike.
    let term = term();
    for envelope_stamp in [
        cache
            .cache
            .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
            .unwrap()
            .unwrap()
            .stamp,
        cache
            .cache
            .read(CacheNamespace::Real, &FEES, &Query::NONE)
            .unwrap()
            .unwrap()
            .stamp,
        cache
            .cache
            .read(
                CacheNamespace::Real,
                &ATTENDANCE_HISTORY,
                &Query {
                    term: Some(&term),
                    args: &[("course_code", "MOCK301")],
                    discovered_href: None,
                },
            )
            .unwrap()
            .unwrap()
            .stamp,
    ] {
        assert_eq!(envelope_stamp.generation, SyncGeneration(1));
        assert_eq!(envelope_stamp.fetched_at_unix, NOW);
    }
}

#[test]
fn immediate_second_sweep_fetches_nothing() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    run_sweep(&cache, &mut transport, &request(NOW));
    transport.calls.clear();

    let report = run_sweep(&cache, &mut transport, &request(NOW + HOUR));
    assert!(transport.calls.is_empty(), "all pages inside their TTL");
    assert!(report.outcomes.is_empty());
    assert_eq!(report.skipped.len(), 26, "20 plain + 6 popup skips");
    assert!(
        report
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, SkipReason::Fresh { .. }))
    );
    // A no-op sweep burns no generation: it reports the vintage it
    // found (1), not a fresh number nothing was stored under.
    assert_eq!(report.generation, SyncGeneration(1));
}

#[test]
fn one_page_failing_or_drifting_never_stops_the_rest_and_keeps_good_cache() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    run_sweep(&cache, &mut transport, &request(NOW));
    let term = term();
    let good_attendance = cache
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
        .unwrap()
        .unwrap();

    // Eight days on, everything is due. Timetable's transport fails,
    // attendance returns a drifted layout, notices gains one entry.
    transport.script("timetable", Err(ErpError::NetworkError));
    transport.script(
        "attendance",
        Ok("<html><body>layout changed</body></html>".to_string()),
    );
    let notices_with_new = fixture("notices").replace(
        "</ul>",
        "<li data-mock-row=\"notice\" data-id=\"mock-n9\" \
         data-title=\"Mock: new deadline\" data-date=\"2026-12-20\"></li></ul>",
    );
    transport.script("notices", Ok(notices_with_new));
    transport.calls.clear();

    let report = run_sweep(&cache, &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(report.aborted, None);
    assert_eq!(report.outcomes.len(), 26);
    let status_of = |page: &str| {
        report
            .outcomes
            .iter()
            .find(|outcome| outcome.key.page == page)
            .map(|outcome| outcome.status.clone())
            .unwrap()
    };
    assert_eq!(
        status_of("timetable"),
        StepStatus::TransportFailed {
            error: ErpError::NetworkError
        }
    );
    assert_eq!(
        status_of("attendance"),
        StepStatus::KeptExisting {
            reason: KeepReason::Drift
        },
        "drift keeps the good cache"
    );
    // 26 outcomes = 24 stored + 1 kept (drift) + 1 failed (transport).
    assert_eq!(report.stored_count(), 24, "the rest still refreshed");
    assert_eq!(report.kept_count(), 1);
    assert_eq!(report.failed_count(), 1);
    // Good cache is byte-identical in payload and stamp.
    let after = cache
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
        .unwrap()
        .unwrap();
    assert_eq!(after, good_attendance);
    // Inbox: exactly the new notice; drift manufactured no changes.
    assert_eq!(
        report.changes,
        [InboxChange::NewNotice {
            id: Some("mock-n9".to_string()),
            title: "Mock: new deadline".to_string(),
            date: Some("2026-12-20".to_string()),
        }]
    );
    assert_eq!(report.generation, SyncGeneration(2));
}

#[test]
fn attendance_percent_change_reaches_the_inbox() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    run_sweep(&cache, &mut transport, &request(NOW));

    let moved = fixture("attendance")
        .replace(
            "data-mock-summary-percent=\"81.11\"",
            "data-mock-summary-percent=\"82.0\"",
        )
        .replace("data-percent=\"85.0\"", "data-percent=\"90.0\"");
    transport.script("attendance", Ok(moved));
    // Seven hours on: only the 6-hour pages are due.
    let report = run_sweep(&cache, &mut transport, &request(NOW + 7 * HOUR));
    assert_eq!(
        report.changes,
        [
            InboxChange::AttendanceSummaryPercentChanged {
                old_percent: Some(81.11),
                new_percent: Some(82.0),
            },
            InboxChange::AttendancePercentChanged {
                course_code: "MOCK301".to_string(),
                course_name: Some("Mock Data Structures".to_string()),
                old_percent: Some(85.0),
                new_percent: Some(90.0),
            },
        ]
    );
    assert!(
        report
            .outcomes
            .iter()
            .all(|outcome| outcome.key.page != "fees"),
        "day-TTL pages stay fresh"
    );
}

#[test]
fn core_sweep_persists_its_changes_into_the_clean_inbox() {
    // erp_sweep owns persistence now: the report's changes land in
    // the namespace inbox as ErpInboxChange records, unseen, and a
    // repeat sweep over the same payload adds nothing.
    let clock = crate::runtime::ManualClock::default();
    clock.advance(10 * 86_400_000);
    let (core, _erp) = crate::test_erp::signed_in("sweep-inbox-persist", &clock);
    let mut transport = MockTransport::default();
    let report = core
        .erp_sweep(CacheNamespace::Real, &mut transport, &request(NOW))
        .unwrap();
    assert!(report.changes.is_empty(), "first fetch primes");
    assert!(core.changes("t".into()).is_empty());

    let moved = fixture("attendance")
        .replace(
            "data-mock-summary-percent=\"81.11\"",
            "data-mock-summary-percent=\"82.0\"",
        )
        .replace("data-percent=\"85.0\"", "data-percent=\"90.0\"");
    transport.script("attendance", Ok(moved));
    let report = core
        .erp_sweep(
            CacheNamespace::Real,
            &mut transport,
            &request(NOW + 7 * HOUR),
        )
        .unwrap();
    assert_eq!(report.changes.len(), 2);
    let inbox = core.changes("t".into());
    assert_eq!(inbox.len(), 2, "{inbox:?}");
    assert_eq!(core.unseen_changes("t".into()), 2);
    assert!(
        inbox
            .iter()
            .all(|change| change.kind() == mmate_domain::erp_pages::ErpInboxKind::Attendance)
    );
}

#[test]
fn session_expired_aborts_the_sweep_without_replaying() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    run_sweep(&cache, &mut transport, &request(NOW));
    transport.calls.clear();
    transport.script("dashboard", Err(ErpError::SessionExpired));

    let report = run_sweep(&cache, &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(report.aborted, Some(FailureKind::SessionExpired));
    assert_eq!(transport.calls.len(), 1, "no fetch after the dead session");
    assert_eq!(report.outcomes.len(), 26);
    assert_eq!(
        report
            .outcomes
            .iter()
            .filter(|outcome| outcome.status == StepStatus::Aborted)
            .count(),
        25
    );
    // Caches stay exactly as primed.
    let term = term();
    let envelope = cache
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
        .unwrap()
        .unwrap();
    assert_eq!(envelope.stamp.generation, SyncGeneration(1));
}

#[test]
fn sweep_without_term_stores_every_page_under_current() {
    // Termless is not globals-only: every page fetches, term-scoped
    // pages and popups file under `~current` (stamp term `None`),
    // and a second termless sweep reads those stamps back fresh.
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    let mut req = request(NOW);
    req.term = None;
    let report = run_sweep(&cache, &mut transport, &req);
    assert_eq!(report.stored_count(), 26, "{:?}", report.outcomes);
    assert_eq!(transport.calls.len(), 26);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    assert!(report.deferred_popups.is_empty());
    let attendance = cache
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::NONE)
        .unwrap()
        .expect("termless attendance filed under ~current");
    assert_eq!(attendance.stamp.term, None);
    let history = cache
        .cache
        .read(
            CacheNamespace::Real,
            &ATTENDANCE_HISTORY,
            &Query {
                term: None,
                args: &[("course_code", "MOCK301")],
                discovered_href: None,
            },
        )
        .unwrap()
        .expect("termless popup filed under ~current");
    assert_eq!(history.stamp.term, None);

    transport.calls.clear();
    let mut again = request(NOW + HOUR);
    again.term = None;
    let report = run_sweep(&cache, &mut transport, &again);
    assert!(transport.calls.is_empty(), "all pages inside their TTL");
    assert_eq!(report.skipped.len(), 26);
    assert!(
        report
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, SkipReason::Fresh { .. }))
    );
}

#[test]
fn stale_generation_sweep_cannot_roll_the_cache_back() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    let mut prime = request(NOW);
    prime.generation = Some(SyncGeneration(5));
    run_sweep(&cache, &mut transport, &prime);

    let mut stale = request(NOW + DAY);
    stale.generation = Some(SyncGeneration(3));
    stale.mode = SweepMode::ForceAll;
    let report = run_sweep(&cache, &mut transport, &stale);
    assert_eq!(report.stored_count(), 0);
    assert!(
        report
            .outcomes
            .iter()
            .all(|outcome| matches!(outcome.status, StepStatus::CacheFailed { .. })),
        "cache layer refuses the older generation per page: {:?}",
        report.outcomes
    );
    let term = term();
    let envelope = cache
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
        .unwrap()
        .unwrap();
    assert_eq!(envelope.stamp.generation, SyncGeneration(5));
    assert_eq!(envelope.stamp.fetched_at_unix, NOW);
}

/// A `SweepStore` with an in-memory generation counter cell: the
/// cell outlives the store wrapper, so building a fresh wrapper over
/// the same cell + filesystem simulates an app restart, and reserve/
/// observe/floor failures are injectable. The real counter file is
/// exercised separately over `NamespacedCache` below.
struct CounterStore<'a> {
    inner: NamespacedCache<'a>,
    counter: Arc<Mutex<Option<u64>>>,
    fail_floor: bool,
    fail_reserve: bool,
}

impl CounterStore<'_> {
    fn counter_value(&self) -> Option<u64> {
        *self.counter.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SweepStore for CounterStore<'_> {
    fn op(
        &self,
        key: &PageKey,
        term: Option<&TermKey>,
        generation: SyncGeneration,
        now_unix: u64,
        op: CacheOp<'_>,
    ) -> CacheOpResult {
        self.inner.op(key, term, generation, now_unix, op)
    }

    fn generation_floor(&self) -> Result<Option<SyncGeneration>, CacheIoError> {
        if self.fail_floor {
            return Err(CacheIoError::Io {
                page: None,
                error: std::io::Error::new(std::io::ErrorKind::PermissionDenied, "counter"),
            });
        }
        Ok(self.counter_value().map(SyncGeneration))
    }

    fn reserve_generation(&self, floor: SyncGeneration) -> Result<SyncGeneration, CacheIoError> {
        if self.fail_reserve {
            return Err(CacheIoError::Io {
                page: None,
                error: std::io::Error::new(std::io::ErrorKind::StorageFull, "counter"),
            });
        }
        let mut counter = self.counter.lock().unwrap_or_else(PoisonError::into_inner);
        let next = counter.unwrap_or(0).max(floor.0).saturating_add(1).max(1);
        *counter = Some(next);
        Ok(SyncGeneration(next))
    }

    fn observe_generation(&self, generation: SyncGeneration) -> Result<(), CacheIoError> {
        let mut counter = self.counter.lock().unwrap_or_else(PoisonError::into_inner);
        *counter = Some(counter.unwrap_or(0).max(generation.0));
        Ok(())
    }
}

fn counter_store<'a>(fs: &'a InMemoryFs, counter: &Arc<Mutex<Option<u64>>>) -> CounterStore<'a> {
    CounterStore {
        inner: cache(fs),
        counter: Arc::clone(counter),
        fail_floor: false,
        fail_reserve: false,
    }
}

#[test]
fn generation_counter_burns_on_abort_and_survives_restart() {
    let fs = InMemoryFs::new();
    let counter = Arc::new(Mutex::new(None));
    let store = counter_store(&fs, &counter);
    let mut transport = MockTransport::default();

    let prime = run_sweep(&store, &mut transport, &request(NOW));
    assert_eq!(prime.generation, SyncGeneration(1));
    assert_eq!(store.counter_value(), Some(1));

    // No-op sweep: nothing due, no number burned, vintage reported.
    let noop = run_sweep(&store, &mut transport, &request(NOW + HOUR));
    assert!(noop.outcomes.is_empty());
    assert_eq!(noop.generation, SyncGeneration(1));
    assert_eq!(store.counter_value(), Some(1));

    // A sweep that stores nothing (auth abort on the first page)
    // still burns its reserved number.
    transport.script("dashboard", Err(ErpError::SessionExpired));
    let aborted = run_sweep(&store, &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(aborted.generation, SyncGeneration(2));
    assert_eq!(aborted.stored_count(), 0);
    assert_eq!(store.counter_value(), Some(2));

    // Restart: fresh store wrapper, same counter cell + filesystem.
    // The next sweep derives past the burned 2 even though every
    // stored stamp still says 1 — no reuse.
    let restarted = counter_store(&fs, &counter);
    transport.scripted.clear();
    let report = run_sweep(&restarted, &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(report.generation, SyncGeneration(3));
    assert_eq!(report.stored_count(), 26);
    let term = term();
    let envelope = restarted
        .inner
        .cache
        .read(CacheNamespace::Real, &ATTENDANCE, &Query::for_term(&term))
        .unwrap()
        .unwrap();
    assert_eq!(envelope.stamp.generation, SyncGeneration(3));
}

#[test]
fn supplied_generation_is_observed_and_never_lowers_the_counter() {
    let fs = InMemoryFs::new();
    let counter = Arc::new(Mutex::new(None));
    let store = counter_store(&fs, &counter);
    let mut transport = MockTransport::default();

    let mut prime = request(NOW);
    prime.generation = Some(SyncGeneration(5));
    run_sweep(&store, &mut transport, &prime);
    assert_eq!(store.counter_value(), Some(5));

    // Derived generation stays ahead of the supplied one.
    let report = run_sweep(&store, &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(report.generation, SyncGeneration(6));

    // A stale supplied generation does not lower the counter, and
    // the cache layer still refuses it per page.
    let mut stale = request(NOW + 16 * DAY);
    stale.generation = Some(SyncGeneration(3));
    stale.mode = SweepMode::ForceAll;
    let report = run_sweep(&store, &mut transport, &stale);
    assert_eq!(report.stored_count(), 0);
    assert_eq!(store.counter_value(), Some(6));
}

#[test]
fn generation_counter_failure_fails_closed_before_any_fetch() {
    for fail_floor in [true, false] {
        let fs = InMemoryFs::new();
        let counter = Arc::new(Mutex::new(None));
        let mut store = counter_store(&fs, &counter);
        store.fail_floor = fail_floor;
        store.fail_reserve = !fail_floor;
        let mut transport = MockTransport::default();

        let report = run_sweep(&store, &mut transport, &request(NOW));
        assert!(
            transport.calls.is_empty(),
            "counter failure (fail_floor={fail_floor}): nothing fetched"
        );
        assert_eq!(report.stored_count(), 0);
        assert!(
            report
                .outcomes
                .iter()
                .all(|outcome| matches!(outcome.status, StepStatus::CacheFailed { .. })),
            "every planned step fails closed: {:?}",
            report.outcomes
        );
        assert!(
            store
                .inner
                .cache
                .read(CacheNamespace::Real, &FEES, &Query::NONE)
                .unwrap()
                .is_none(),
            "nothing stored under an unreserved generation"
        );
    }
}

#[test]
fn fresh_parent_still_refreshes_stale_popups() {
    let fs = InMemoryFs::new();
    let cache = cache(&fs);
    let mut transport = MockTransport::default();
    run_sweep(&cache, &mut transport, &request(NOW));
    transport.calls.clear();

    // Re-stamp only the parent as just-fetched (same generation, so
    // the cache guard allows it); popups keep their old stamps.
    let term = term();
    let payload = (ATTENDANCE.parse)(fixture("attendance"), NOW + 7 * HOUR).unwrap();
    cache
        .cache
        .store(
            CacheNamespace::Real,
            &ATTENDANCE,
            &Query::for_term(&term),
            SyncGeneration(1),
            NOW + 7 * HOUR,
            &payload,
        )
        .unwrap();

    let report = run_sweep(&cache, &mut transport, &request(NOW + 7 * HOUR));
    assert!(
        report
            .skipped
            .iter()
            .any(|skipped| skipped.key.page == "attendance"
                && matches!(skipped.reason, SkipReason::Fresh { .. }))
    );
    let histories: Vec<&StepOutcome> = report
        .outcomes
        .iter()
        .filter(|outcome| outcome.key.page == "attendance_history")
        .collect();
    assert_eq!(histories.len(), 3);
    assert!(histories.iter().all(
        |outcome| matches!(outcome.status, StepStatus::Stored { .. })
            && matches!(outcome.due, DueReason::Expired { .. })
    ));
}

#[test]
fn core_sweep_is_identity_gated_before_any_fetch() {
    let fs = Arc::new(InMemoryFs::new());
    let dir = PathBuf::from("/sim/erp-sweep-signed-out");
    let core = Core::open_simulated(
        &dir,
        fs.clone(),
        Arc::new(crate::runtime::ManualClock::default()),
    )
    .unwrap();
    let mut transport = MockTransport::default();
    for namespace in [CacheNamespace::Real, CacheNamespace::Demo] {
        assert!(matches!(
            core.erp_sweep(namespace, &mut transport, &request(NOW)),
            Err(CacheIoError::WrongNamespace { .. })
        ));
    }
    assert!(transport.calls.is_empty(), "signed out: nothing fetched");
    assert!(
        fs.read_raw("/sim/erp-sweep-signed-out/erp-pages/real/fees.json")
            .is_none(),
        "signed out: nothing written"
    );
}

#[test]
fn keep_existing_auth_kinds_all_abort_the_sweep() {
    // The guard folds auth failures over a good cache into
    // KeepExisting: SessionExpired by name, the rest as Failed(kind).
    // Every auth kind aborts; drift/empty/network/server do not.
    assert_eq!(
        keep_reason_abort(KeepReason::SessionExpired),
        Some(FailureKind::SessionExpired)
    );
    for kind in [
        FailureKind::CaptchaRequired,
        FailureKind::CaptchaWrong,
        FailureKind::LockedOut,
        FailureKind::InvalidCredentials,
        FailureKind::PasswordExpired,
    ] {
        assert_eq!(keep_reason_abort(KeepReason::Failed(kind)), Some(kind));
    }
    for reason in [
        KeepReason::Drift,
        KeepReason::EmptyOverNonEmpty,
        KeepReason::Failed(FailureKind::Network),
        KeepReason::Failed(FailureKind::Server),
        KeepReason::Failed(FailureKind::Drift),
        KeepReason::Failed(FailureKind::Other),
    ] {
        assert_eq!(keep_reason_abort(reason), None, "{reason:?}");
    }
}

#[test]
fn real_counter_file_burns_on_abort_and_survives_restart() {
    // The landed cache_io counter, through NamespacedCache (no fake
    // cell): prime, abort (burns 2, stores nothing), restart with a
    // fresh wrapper over the same filesystem, and the next sweep
    // must derive 3 — never reuse the burned 2.
    let fs = InMemoryFs::new();
    let mut transport = MockTransport::default();
    let prime = run_sweep(&cache(&fs), &mut transport, &request(NOW));
    assert_eq!(prime.generation, SyncGeneration(1));
    assert!(
        fs.read_raw("/data/erp-pages/real/sweep-generation.json")
            .is_some(),
        "counter persisted inside the namespace root"
    );

    transport.script("dashboard", Err(ErpError::SessionExpired));
    let aborted = run_sweep(&cache(&fs), &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(aborted.generation, SyncGeneration(2));
    assert_eq!(aborted.stored_count(), 0);

    transport.scripted.clear();
    let restarted = run_sweep(&cache(&fs), &mut transport, &request(NOW + 8 * DAY));
    assert_eq!(restarted.generation, SyncGeneration(3));
    assert_eq!(restarted.stored_count(), 26);

    // A supplied generation is observed into the same file.
    let mut supplied = request(NOW + 16 * DAY);
    supplied.generation = Some(SyncGeneration(40));
    supplied.mode = SweepMode::ForceAll;
    run_sweep(&cache(&fs), &mut transport, &supplied);
    let derived = run_sweep(&cache(&fs), &mut transport, &request(NOW + 24 * DAY));
    assert_eq!(derived.generation, SyncGeneration(41));
}

#[test]
fn course_codes_keep_blanks_for_the_refusal_record() {
    let payload: Value = serde_json::json!({
        "courses": [
            {"course_code": "MOCK301"},
            {"course_code": ""},
            {"course_code": "  "},
            {"course_name": "No code"},
            {"course_code": 42}
        ]
    });
    assert_eq!(course_codes(&payload), ["MOCK301", "", "  "]);
}

#[test]
fn inbox_diff_duplicate_course_is_one_change() {
    let old: Value = serde_json::json!({
        "summary": {"percent": 80.0},
        "courses": [{"course_code": "MOCK301", "erp_percent": 80.0}]
    });
    let new: Value = serde_json::json!({
        "summary": {"percent": 80.0},
        "courses": [
            {"course_code": "MOCK301", "erp_percent": 90.0},
            {"course_code": "MOCK301", "erp_percent": 90.0}
        ]
    });
    assert_eq!(diff_inbox("attendance", Some(&old), &new).len(), 1);
}

#[test]
fn inbox_diff_duplicates_and_titleless_notices_do_not_suppress_changes() {
    // Duplicated old course rows: the first row is the percent the
    // change is measured from (matching the new side), not the last.
    let old: Value = serde_json::json!({
        "summary": {"percent": 80.0},
        "courses": [
            {"course_code": "MOCK301", "erp_percent": 80.0},
            {"course_code": "MOCK301", "erp_percent": 90.0}
        ]
    });
    let new: Value = serde_json::json!({
        "summary": {"percent": 80.0},
        "courses": [{"course_code": "MOCK301", "erp_percent": 90.0}]
    });
    assert_eq!(
        diff_inbox("attendance", Some(&old), &new),
        [InboxChange::AttendancePercentChanged {
            course_code: "MOCK301".to_string(),
            course_name: None,
            old_percent: Some(80.0),
            new_percent: Some(90.0),
        }]
    );
    // A title-less notice row carrying an id must not consume the
    // identity of the titled row with the same id behind it.
    let old: Value = serde_json::json!({"notices": []});
    let new: Value = serde_json::json!({
        "notices": [
            {"id": "n1", "date": "2026-12-20"},
            {"id": "n1", "title": "Fresh", "date": "2026-12-20"}
        ]
    });
    assert_eq!(
        diff_inbox("notices", Some(&old), &new),
        [InboxChange::NewNotice {
            id: Some("n1".to_string()),
            title: "Fresh".to_string(),
            date: Some("2026-12-20".to_string()),
        }]
    );
}
