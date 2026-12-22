//! Bridge tests: mock fixture → `erp-proto` parse → stamped cache
//! envelope round-trip → domain record, with no ERP session anywhere.
//! Fixtures are the invented MOCK pages from `erp-proto/fixtures/`
//! (recon-verified columns, invented values).

use super::*;
use erp_proto::cache_guard::KeepReason;
use erp_proto::pagespec::{ATTENDANCE, FEES, NOTICES, TIMETABLE};

const ATTENDANCE_HTML: &str = include_str!("../../../erp-proto/fixtures/attendance.html");
const TIMETABLE_HTML: &str = include_str!("../../../erp-proto/fixtures/timetable.html");
const FEES_HTML: &str = include_str!("../../../erp-proto/fixtures/fees.html");
const NOTICES_HTML: &str = include_str!("../../../erp-proto/fixtures/notices.html");
const FETCHED_AT: u64 = 1_800_000_000;

fn term() -> TermKey {
    TermKey::new("2026-27", "Sem 5").unwrap()
}

#[test]
fn attendance_fixture_round_trips_cache_into_domain() {
    let term = term();
    let outcome = ingest(
        &ATTENDANCE,
        &Query::for_term(&term),
        SyncGeneration(1),
        FETCHED_AT,
        None,
        ATTENDANCE_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        suspect_empty,
        payload,
    } = outcome
    else {
        panic!("first fetch of a non-empty fixture must store");
    };
    assert!(!suspect_empty);
    assert_eq!(cache_path, "pages/2026-27/Sem%205/attendance.json");

    // Cache round-trip: the stored envelope decodes to the same payload.
    let decoded = decode_cache(&ATTENDANCE, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);
    assert_eq!(decoded.stamp.fetched_at_unix, FETCHED_AT);
    assert_eq!(decoded.stamp.term, Some(term.clone()));

    // Domain record derived from the re-read cache equals the fresh one.
    let domain = ErpAttendance::from(&decoded.payload);
    assert_eq!(domain, ErpAttendance::from(&payload));
    assert_eq!(domain.courses.len(), 3);
    assert_eq!(domain.summary_total, 90);
    assert!(domain.summary_matches_courses);
    let first = &domain.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.course_type, "Theory");
    // ERP-printed percent wins for display.
    assert_eq!(first.display_percent, Some(85.0));
    assert!(first.counts_add_up);
    // OD rule unmeasured: planner verdicts withheld, never guessed.
    assert_eq!(first.skippable, None);
    assert_eq!(first.classes_needed, None);
    // No ERP percent on the lab row: computed present-only fallback.
    assert_eq!(domain.courses[2].display_percent, Some(100.0));
}

#[test]
fn timetable_domain_orders_slots_and_invents_nothing() {
    let term = term();
    let payload = (TIMETABLE.parse)(TIMETABLE_HTML, FETCHED_AT).unwrap();
    let json = encode_cache(
        &TIMETABLE,
        Some(&term),
        SyncGeneration(1),
        FETCHED_AT,
        &payload,
    )
    .unwrap();
    let decoded = decode_cache(&TIMETABLE, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = ErpTimetable::from(&decoded.payload);
    let order: Vec<(&str, &str)> = domain
        .slots
        .iter()
        .map(|slot| (slot.weekday.as_str(), slot.course_code.as_str()))
        .collect();
    assert_eq!(
        order,
        [
            ("Mon", "MOCK301"),
            ("Mon", "MOCK302"),
            ("Wed", "MOCK303"),
            ("Sat", "MOCK304")
        ]
    );
    assert_eq!(domain.slots[0].start_min, Some(9 * 60));
    // ERP has no course name/faculty/room: name stays absent, and the
    // record has no faculty/room field to fill.
    assert!(domain.slots.iter().all(|slot| slot.course_name.is_none()));
}

#[test]
fn fees_domain_is_read_only_with_derived_verdicts() {
    let payload = (FEES.parse)(FEES_HTML, FETCHED_AT).unwrap();
    let json = encode_cache(&FEES, None, SyncGeneration(1), FETCHED_AT, &payload).unwrap();
    let decoded = decode_cache(&FEES, None, &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = ErpFees::from(&decoded.payload);
    assert_eq!(domain.kind, "Academic");
    assert_eq!(domain.balance_paise, 6_000_000);
    assert_eq!(domain.total_due_paise, 5_900_000);
    assert!(!domain.is_cleared);
    assert_eq!(domain.next_due_date.as_deref(), Some("2027-01-15"));

    // Payment is permanently out: neither the cached envelope nor the
    // domain record carries a pay/gateway/hand-off field.
    let domain_json = serde_json::to_string(&domain).unwrap();
    for forbidden in ["pay_now", "gateway", "hdfc", "checkout", "payment_url"] {
        assert!(
            !json.to_lowercase().contains(forbidden),
            "cache: {forbidden}"
        );
        assert!(
            !domain_json.to_lowercase().contains(forbidden),
            "domain: {forbidden}"
        );
    }
}

#[test]
fn notices_domain_keeps_attachment_affordance() {
    let payload = (NOTICES.parse)(NOTICES_HTML, FETCHED_AT).unwrap();
    let json = encode_cache(&NOTICES, None, SyncGeneration(1), FETCHED_AT, &payload).unwrap();
    let decoded = decode_cache(&NOTICES, None, &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = ErpNotices::from(&decoded.payload);
    assert_eq!(domain.notices.len(), 2);
    assert!(domain.notices[0].has_attachment);
    assert_eq!(
        domain.notices[0].attachment_label.as_deref(),
        Some("View Attachment")
    );
    assert!(!domain.notices[1].has_attachment);
    assert_eq!(domain.notices[1].attachment_url, None);
}

#[test]
fn domain_records_serialise_round_trip() {
    // The FFI increment will hand these records to Kotlin; their serde
    // shape is pinned now so that step is a binding change, not a
    // data-shape change.
    let attendance = ErpAttendance::from(&(ATTENDANCE.parse)(ATTENDANCE_HTML, FETCHED_AT).unwrap());
    let fees = ErpFees::from(&(FEES.parse)(FEES_HTML, FETCHED_AT).unwrap());
    let notices = ErpNotices::from(&(NOTICES.parse)(NOTICES_HTML, FETCHED_AT).unwrap());
    let timetable = ErpTimetable::from(&(TIMETABLE.parse)(TIMETABLE_HTML, FETCHED_AT).unwrap());
    assert_eq!(
        serde_json::from_str::<ErpAttendance>(&serde_json::to_string(&attendance).unwrap())
            .unwrap(),
        attendance
    );
    assert_eq!(
        serde_json::from_str::<ErpFees>(&serde_json::to_string(&fees).unwrap()).unwrap(),
        fees
    );
    assert_eq!(
        serde_json::from_str::<ErpNotices>(&serde_json::to_string(&notices).unwrap()).unwrap(),
        notices
    );
    assert_eq!(
        serde_json::from_str::<ErpTimetable>(&serde_json::to_string(&timetable).unwrap()).unwrap(),
        timetable
    );
}

#[test]
fn decode_refuses_corrupt_wrong_page_schema_and_term() {
    let term = term();
    let payload = (ATTENDANCE.parse)(ATTENDANCE_HTML, FETCHED_AT).unwrap();
    let json = encode_cache(
        &ATTENDANCE,
        Some(&term),
        SyncGeneration(1),
        FETCHED_AT,
        &payload,
    )
    .unwrap();

    assert_eq!(
        decode_cache(&ATTENDANCE, Some(&term), "not json"),
        Err(BridgeError::Corrupt { page: "attendance" })
    );
    // A fees envelope read as attendance is refused by page name.
    let fees = (FEES.parse)(FEES_HTML, FETCHED_AT).unwrap();
    let fees_json = encode_cache(&FEES, None, SyncGeneration(1), FETCHED_AT, &fees).unwrap();
    assert!(matches!(
        decode_cache(&ATTENDANCE, Some(&term), &fees_json),
        Err(BridgeError::Corrupt { .. } | BridgeError::WrongPage { .. })
    ));
    // Another term's payload is never served for this term.
    let other = TermKey::new("2026-27", "Sem 6").unwrap();
    assert_eq!(
        decode_cache(&ATTENDANCE, Some(&other), &json),
        Err(BridgeError::WrongTerm { page: "attendance" })
    );
    // Term-scoped page read with no term is refused, not guessed.
    assert_eq!(
        decode_cache(&ATTENDANCE, None, &json),
        Err(BridgeError::WrongTerm { page: "attendance" })
    );
    // A stale parser schema is refetched, not trusted.
    let stale = json.replace(
        &format!("\"schema_version\":{}", ATTENDANCE.schema_version),
        "\"schema_version\":999",
    );
    assert!(matches!(
        decode_cache(&ATTENDANCE, Some(&term), &stale),
        Err(BridgeError::SchemaMismatch { stamped: 999, .. })
    ));
}

#[test]
fn ingest_guard_keeps_good_cache_over_drift_and_empty() {
    let term = term();
    let query = Query::for_term(&term);
    let stored = ingest(
        &ATTENDANCE,
        &query,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        ATTENDANCE_HTML,
    )
    .unwrap();
    let IngestOutcome::Store { json, .. } = stored else {
        panic!("fixture must store");
    };

    // Layout drift (a body the parser does not recognise) keeps the cache.
    let drift = ingest(
        &ATTENDANCE,
        &query,
        SyncGeneration(2),
        FETCHED_AT + 60,
        Some(&json),
        "<html><body>login page bounce</body></html>",
    )
    .unwrap();
    assert_eq!(
        drift,
        IngestOutcome::KeepExisting {
            reason: KeepReason::Drift
        }
    );

    // With no cache to protect, the same drift surfaces as an error.
    let rejected = ingest(
        &ATTENDANCE,
        &query,
        SyncGeneration(2),
        FETCHED_AT + 60,
        None,
        "<html><body>login page bounce</body></html>",
    )
    .unwrap();
    assert!(matches!(rejected, IngestOutcome::Reject { .. }));
}

#[test]
fn ingest_term_scoped_page_without_term_is_refused_before_parse() {
    let outcome = ingest(
        &ATTENDANCE,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        ATTENDANCE_HTML,
    );
    assert!(matches!(outcome, Err(BridgeError::Query(_))));
}
