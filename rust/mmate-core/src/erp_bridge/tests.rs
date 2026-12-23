//! Bridge tests: mock fixture → `erp-proto` parse → stamped cache
//! envelope round-trip → domain record, with no ERP session anywhere.
//! Fixtures are the invented MOCK pages from `erp-proto/fixtures/`
//! (recon-verified columns, invented values).

use super::*;
use erp_proto::cache_guard::KeepReason;
use erp_proto::pagespec::{
    ATTENDANCE, COURSE_REGISTERED, EXAM_SCHEDULE, FEES, HOLIDAYS, INTERNAL_MARKS,
    INTERNAL_MARKS_DETAIL, NOTICES, PLACEMENT, PROFILE, RESULTS, TIMETABLE,
};

const ATTENDANCE_HTML: &str = include_str!("../../../erp-proto/fixtures/attendance.html");
const TIMETABLE_HTML: &str = include_str!("../../../erp-proto/fixtures/timetable.html");
const FEES_HTML: &str = include_str!("../../../erp-proto/fixtures/fees.html");
const NOTICES_HTML: &str = include_str!("../../../erp-proto/fixtures/notices.html");
const INTERNAL_MARKS_HTML: &str = include_str!("../../../erp-proto/fixtures/internal_marks.html");
const INTERNAL_MARKS_DETAIL_HTML: &str =
    include_str!("../../../erp-proto/fixtures/internal_marks_detail.html");
const RESULTS_HTML: &str = include_str!("../../../erp-proto/fixtures/results.html");
const EXAM_SCHEDULE_HTML: &str = include_str!("../../../erp-proto/fixtures/exam_schedule.html");
const HOLIDAYS_HTML: &str = include_str!("../../../erp-proto/fixtures/holidays.html");
const PLACEMENT_HTML: &str = include_str!("../../../erp-proto/fixtures/placement.html");
const COURSE_REGISTERED_HTML: &str =
    include_str!("../../../erp-proto/fixtures/course_registered.html");
const PROFILE_HTML: &str = include_str!("../../../erp-proto/fixtures/profile.html");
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
    let domain = attendance_record(&decoded.payload);
    assert_eq!(domain, attendance_record(&payload));
    assert_eq!(domain.courses.len(), 3);
    assert_eq!(domain.summary_total, 90);
    assert!(domain.summary_matches_courses);
    let first = &domain.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.course_type, "Theory");
    // ERP-printed percent is the primary figure, kept apart from the
    // app-derived one (34/40 present-only is also 85 here).
    assert_eq!(first.erp_percent, Some(85.0));
    assert_eq!(first.computed_percent, Some(85.0));
    assert!(first.counts_add_up);
    // OD rule unmeasured: planner verdicts withheld, never guessed.
    assert_eq!(first.skippable, None);
    assert_eq!(first.classes_needed, None);
    // No ERP percent on the lab row: the printed figure stays absent
    // and only the labelled-extra computed figure exists.
    assert_eq!(domain.courses[2].erp_percent, None);
    assert_eq!(domain.courses[2].computed_percent, Some(100.0));
}

#[test]
fn attendance_summary_is_the_erp_boxes_never_the_row_sum() {
    // Real ERP structure (22 Dec 2026 check): Sem III summary boxes
    // 130/116/14/0 at 89.23%, codes digits+T/L, and the ERP's own
    // 'ENVORONMENTAL SCIENCE' spelling verbatim. The rows here
    // deliberately do not sum to the boxes: the summary must still
    // read exactly as the ERP printed it, with the mismatch only
    // flagged, and a printed percent that disagrees with the
    // present-only computation stays the primary figure.
    use erp_proto::types::{AttendanceCourse, AttendanceSummary, CourseType};
    let data = AttendanceData {
        semester: Some("Sem III".into()),
        session: None,
        summary: AttendanceSummary {
            total: 130,
            present: 116,
            absent: 14,
            od: 0,
            percent: Some(89.23),
        },
        courses: vec![AttendanceCourse {
            course_code: "2301286T".into(),
            course_name: "ENVORONMENTAL SCIENCE".into(),
            course_type: CourseType::Theory,
            component: Some("Mock Component".into()),
            faculty_name: Some("Mock Faculty".into()),
            classes_total: 40,
            classes_present: 34,
            classes_absent: 5,
            classes_od: Some(1),
            // ERP counts the OD as attended here (35/40); the
            // present-only computation reads 85.0.
            erp_percent: Some(87.5),
            history: Vec::new(),
        }],
        fetched_at_unix: FETCHED_AT,
    };
    let domain = attendance_record(&data);
    assert_eq!(
        (
            domain.summary_total,
            domain.summary_present,
            domain.summary_absent,
            domain.summary_od,
            domain.summary_percent,
        ),
        (130, 116, 14, 0, Some(89.23))
    );
    assert!(!domain.summary_matches_courses);
    let course = &domain.courses[0];
    assert_eq!(course.course_code, "2301286T");
    assert_eq!(course.course_name, "ENVORONMENTAL SCIENCE");
    assert_eq!(course.erp_percent, Some(87.5));
    assert_eq!(course.computed_percent, Some(85.0));
    // Shape A columns pass through verbatim; OD stays optional.
    assert_eq!(course.component.as_deref(), Some("Mock Component"));
    assert_eq!(course.faculty_name.as_deref(), Some("Mock Faculty"));
    assert_eq!(course.classes_od, Some(1));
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

    let domain = timetable_record(&decoded.payload);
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

    let domain = fees_record(&decoded.payload);
    assert_eq!(domain.kind, "Academic");
    // Real columns Applied/Paid/Excess/Outstanding; the record's
    // outstanding is the derived sum of the printed column.
    assert_eq!(domain.rows[0].applied_paise, 11_000_000);
    assert_eq!(domain.rows[0].paid_paise, 5_500_000);
    assert_eq!(domain.rows[0].excess_paise, 0);
    assert_eq!(domain.rows[0].outstanding_paise, 5_500_000);
    assert_eq!(domain.outstanding_paise, 6_000_000);
    // Mock fixture prints no receipt columns: absent stays absent.
    assert_eq!(domain.rows[0].receipt_date, None);
    assert_eq!(domain.rows[0].receipt_no, None);
    assert_eq!(domain.rows[0].cancelled, None);
    assert!(!domain.rows[0].is_cancelled());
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

    let domain = notices_record(&decoded.payload);
    assert_eq!(domain.notices.len(), 2);
    assert!(domain.notices[0].has_attachment);
    assert_eq!(
        domain.notices[0].attachment_label.as_deref(),
        Some("View Attachment")
    );
    // Attachment URLs are never stored or surfaced, label only.
    assert_eq!(domain.notices[0].attachment_url, None);
    assert!(!domain.notices[1].has_attachment);
    assert_eq!(domain.notices[1].attachment_url, None);
}

#[test]
fn domain_records_serialise_round_trip() {
    // The FFI increment will hand these records to Kotlin; their serde
    // shape is pinned now so that step is a binding change, not a
    // data-shape change.
    let attendance = attendance_record(&(ATTENDANCE.parse)(ATTENDANCE_HTML, FETCHED_AT).unwrap());
    let fees = fees_record(&(FEES.parse)(FEES_HTML, FETCHED_AT).unwrap());
    let notices = notices_record(&(NOTICES.parse)(NOTICES_HTML, FETCHED_AT).unwrap());
    let timetable = timetable_record(&(TIMETABLE.parse)(TIMETABLE_HTML, FETCHED_AT).unwrap());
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
fn ingest_term_scoped_page_without_term_files_termless() {
    // The semester never gates: no discovered term ingests under
    // the reserved `~current` bucket, stamp term `None`.
    let outcome = ingest(
        &ATTENDANCE,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        ATTENDANCE_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path, json, ..
    } = outcome
    else {
        panic!("termless first fetch must store");
    };
    assert_eq!(cache_path, "pages/~current/attendance.json");
    let envelope = decode_cache(&ATTENDANCE, None, &json).unwrap();
    assert_eq!(envelope.stamp.term, None);
}

// ---------------------------------------------------------------------------
// Bridge increment 2: same fixture → ingest → envelope round-trip →
// domain path for the next high-value pages. The generic ingest seam
// needed no extension for any of them.
// ---------------------------------------------------------------------------

#[test]
fn internal_marks_fixture_round_trips_cache_into_domain() {
    let term = term();
    let outcome = ingest(
        &INTERNAL_MARKS,
        &Query::for_term(&term),
        SyncGeneration(1),
        FETCHED_AT,
        None,
        INTERNAL_MARKS_HTML,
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
    assert_eq!(cache_path, "pages/2026-27/Sem%205/internal_marks.json");

    let decoded = decode_cache(&INTERNAL_MARKS, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = internal_marks_record(&decoded.payload);
    assert_eq!(domain, internal_marks_record(&payload));
    assert_eq!(domain.courses.len(), 3);
    assert_eq!(domain.courses[0].course_code, "2301301T");
    assert_eq!(
        domain.courses[0].course_name.as_deref(),
        Some("Mock Data Structures")
    );
    // Tab prints obtained with no maximum: obtained/total carry the
    // printed figure, percent stays None (no invented max), and an
    // absent obtained stays absent, never a fake 0.
    assert_eq!(domain.courses[0].obtained, Some(22.0));
    assert_eq!(domain.courses[0].obtained_total, Some(22.0));
    assert_eq!(domain.courses[2].obtained, None);
    assert_eq!(domain.courses[2].obtained_total, None);
    assert!(domain.courses.iter().all(|course| {
        course.components.is_empty()
            && course.declared_count == 0
            && course.percent_of_declared_max.is_none()
    }));
}

#[test]
fn internal_marks_detail_derives_totals_over_declared_only() {
    let term = term();
    let query = Query {
        term: Some(&term),
        args: &[("course_code", "2301301T")],
        discovered_href: None,
    };
    let outcome = ingest(
        &INTERNAL_MARKS_DETAIL,
        &query,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        INTERNAL_MARKS_DETAIL_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        payload,
        ..
    } = outcome
    else {
        panic!("detail fixture must store");
    };
    assert_eq!(
        cache_path,
        "pages/2026-27/Sem%205/internal_marks_detail/2301301T.json"
    );

    let decoded = decode_cache(&INTERNAL_MARKS_DETAIL, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = ErpInternalMarksDetail::from(&decoded.payload);
    assert_eq!(domain.course_code, "2301301T");
    assert_eq!(domain.component_count, 3);
    assert_eq!(domain.declared_count, 2);
    // 8 + 15.5 declared; the undeclared component is None, not 0.
    assert_eq!(domain.obtained_total, Some(23.5));
    assert_eq!(domain.components[1].obtained, None);
    assert!(!domain.components[1].is_declared);
    // Percent over declared maxima only (10 + 20), undiluted by the
    // undeclared component's max.
    let percent = domain.percent_of_declared_max.unwrap();
    assert!((percent - 23.5 / 30.0 * 100.0).abs() < 0.001);
}

#[test]
fn results_empty_state_stores_and_stays_honest() {
    let term = term();
    let outcome = ingest(
        &RESULTS,
        &Query::for_term(&term),
        SyncGeneration(1),
        FETCHED_AT,
        None,
        RESULTS_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        suspect_empty,
        payload,
    } = outcome
    else {
        panic!("legitimately-empty results must store");
    };
    // LegitimatelyEmpty page: an unpublished result is confirmed-empty,
    // not suspect.
    assert!(!suspect_empty);
    assert_eq!(cache_path, "pages/2026-27/Sem%205/results.json");

    let decoded = decode_cache(&RESULTS, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = results_record(&decoded.payload);
    assert!(domain.courses.is_empty());
    assert!(!domain.is_published);
    // Nothing published: no SGPA/CGPA/credit total is invented as 0.
    assert_eq!(domain.sgpa, None);
    assert_eq!(domain.cgpa, None);
    assert_eq!(domain.total_credits, None);
    assert!(domain.summaries.is_empty());
    // Real Result Details shape verified 22 Dec 2026.
    assert!(domain.schema_verified);
}

#[test]
fn exam_schedule_orders_sittings_and_flags_backlog() {
    let term = term();
    let outcome = ingest(
        &EXAM_SCHEDULE,
        &Query::for_term(&term),
        SyncGeneration(1),
        FETCHED_AT,
        None,
        EXAM_SCHEDULE_HTML,
    )
    .unwrap();
    let IngestOutcome::Store { json, payload, .. } = outcome else {
        panic!("exam fixture must store");
    };
    let decoded = decode_cache(&EXAM_SCHEDULE, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = exam_schedule_record(&decoded.payload);
    let order: Vec<(&str, &str, bool)> = domain
        .exams
        .iter()
        .map(|exam| {
            (
                exam.date.as_str(),
                exam.course_code.as_str(),
                exam.is_backlog,
            )
        })
        .collect();
    assert_eq!(
        order,
        [
            ("2027-05-03", "MOCK301", false),
            ("2027-05-05", "MOCK201", true)
        ]
    );
    assert_eq!(domain.regular_count, 1);
    assert_eq!(domain.backlog_count, 1);
    assert_eq!(domain.exams[0].registration_kind, "Regular");
    assert_eq!(domain.exams[0].start_min, Some(10 * 60));
    // A non-time slot label derives no start/end, never a guessed time.
    assert_eq!(domain.exams[1].slot_label, "Slot 2");
    assert_eq!(domain.exams[1].start_min, None);
    assert_eq!(domain.exams[1].end_min, None);
}

#[test]
fn holidays_round_trip_ordered_by_date() {
    let outcome = ingest(
        &HOLIDAYS,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        HOLIDAYS_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        payload,
        ..
    } = outcome
    else {
        panic!("holidays fixture must store");
    };
    assert_eq!(cache_path, "pages/holidays.json");
    let decoded = decode_cache(&HOLIDAYS, None, &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = holidays_record(&decoded.payload);
    let dates: Vec<&str> = domain
        .holidays
        .iter()
        .map(|holiday| holiday.date.as_str())
        .collect();
    assert_eq!(dates, ["2026-12-25", "2027-01-01"]);
    assert_eq!(domain.holidays[0].day.as_deref(), Some("Friday"));

    // Ordering is derived at read: a reversed payload re-sorts.
    let mut reversed = payload.clone();
    reversed.holidays.reverse();
    assert_eq!(holidays_record(&reversed), domain);
}

#[test]
fn placements_keep_salary_verbatim_and_order_by_date() {
    let outcome = ingest(
        &PLACEMENT,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        PLACEMENT_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        payload,
        ..
    } = outcome
    else {
        panic!("placement fixture must store");
    };
    assert_eq!(cache_path, "pages/placement.json");
    let decoded = decode_cache(&PLACEMENT, None, &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = placements_record(&decoded.payload);
    assert_eq!(domain.drives.len(), 2);
    assert_eq!(domain.drives[0].company, "MockSoft Systems");
    // Salary is printed text, never coerced to a number.
    assert_eq!(domain.drives[0].salary.as_deref(), Some("Mock 6 LPA"));
    assert_eq!(domain.drives[1].salary.as_deref(), Some("Mock 8-10 LPA"));

    // An undated drive sorts last and keeps its absent date absent.
    let mut with_undated = payload.clone();
    with_undated.drives[0].date = None;
    let domain = placements_record(&with_undated);
    assert_eq!(domain.drives[0].company, "Example Analytics");
    assert_eq!(domain.drives[1].date, None);
}

#[test]
fn course_registered_totals_counts_and_timetable_name_join() {
    let term = term();
    let outcome = ingest(
        &COURSE_REGISTERED,
        &Query::for_term(&term),
        SyncGeneration(1),
        FETCHED_AT,
        None,
        COURSE_REGISTERED_HTML,
    )
    .unwrap();
    let IngestOutcome::Store { json, payload, .. } = outcome else {
        panic!("course-registered fixture must store");
    };
    let decoded = decode_cache(&COURSE_REGISTERED, Some(&term), &json).unwrap();
    assert_eq!(decoded.payload, payload);

    let domain = course_registered_record(&decoded.payload);
    assert_eq!(domain.courses.len(), 5);
    assert!(domain.registration_slip_available);
    // 4 + 1 + 3 + 4 + 0 (the audit course's printed 0 stays 0).
    assert_eq!(domain.total_credits, Some(12.0));
    assert_eq!(domain.audit_count, 1);
    assert_eq!(domain.honor_count, 1);
    assert_eq!(domain.backlog_count, 1);
    assert_eq!(domain.courses[1].course_type.as_deref(), Some("Lab"));

    // The join fills timetable names by code; unmatched codes stay None.
    let timetable_payload = (TIMETABLE.parse)(TIMETABLE_HTML, FETCHED_AT).unwrap();
    let mut timetable = timetable_record(&timetable_payload);
    assert!(
        timetable
            .slots
            .iter()
            .all(|slot| slot.course_name.is_none())
    );
    fill_timetable_course_names(&mut timetable, &domain);
    let names: Vec<(&str, Option<&str>)> = timetable
        .slots
        .iter()
        .map(|slot| (slot.course_code.as_str(), slot.course_name.as_deref()))
        .collect();
    assert_eq!(
        names,
        [
            ("MOCK301", Some("Mock Data Structures")),
            ("MOCK302", None),
            ("MOCK303", Some("Mock DS Lab")),
            ("MOCK304", None)
        ]
    );
}

#[test]
fn profile_domain_is_a_redacted_subset() {
    let outcome = ingest(
        &PROFILE,
        &Query::NONE,
        SyncGeneration(1),
        FETCHED_AT,
        None,
        PROFILE_HTML,
    )
    .unwrap();
    let IngestOutcome::Store {
        cache_path,
        json,
        payload,
        ..
    } = outcome
    else {
        panic!("profile fixture must store");
    };
    assert_eq!(cache_path, "pages/profile.json");
    let decoded = decode_cache(&PROFILE, None, &json).unwrap();
    assert_eq!(decoded.payload, payload);
    // The payload really does carry contact/extra fields to drop.
    assert!(payload.email.is_some());
    assert!(!payload.extra.is_empty());

    let domain = profile_record(&decoded.payload);
    assert_eq!(domain.name, "Mock Student");
    assert_eq!(domain.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(
        domain.display_subtitle.as_deref(),
        Some("B.Tech · Mock Computer Engineering")
    );

    // No email/phone/extra value and no credential-shaped key can
    // appear in the domain record a screen (or MCP) would receive.
    let domain_json = serde_json::to_string(&domain).unwrap();
    for forbidden in [
        "mock.student@example.invalid",
        "Admission Year",
        "Category",
        "email",
        "phone",
        "extra",
        "password",
        "token",
        "cookie",
        "session_href",
    ] {
        assert!(
            !domain_json.to_lowercase().contains(forbidden),
            "profile domain leaked: {forbidden}"
        );
    }
    // Debug is presence-only: name/PRN never reach a log line.
    let debug = format!("{domain:?}");
    assert!(!debug.contains("Mock Student"));
    assert!(!debug.contains("MOCK0000001"));
}

#[test]
fn increment2_absent_optionals_stay_none_never_zero() {
    // A published-looking result with a corrupt SGPA and one course
    // missing credits: figures become absent, totals withheld.
    let results = results_record(&ResultData {
        semester: None,
        session: None,
        courses: vec![
            erp_proto::types::ResultCourse {
                course_code: "MOCK301".to_string(),
                course_name: None,
                credits: Some(4.0),
                grade: None,
                grade_points: Some(f32::NAN),
                total_marks: Some(-1.0),
            },
            erp_proto::types::ResultCourse {
                course_code: "MOCK302".to_string(),
                course_name: None,
                credits: None,
                grade: Some("A".to_string()),
                grade_points: None,
                total_marks: None,
            },
        ],
        sgpa: Some(f32::INFINITY),
        cgpa: None,
        summaries: vec![
            erp_proto::types::ResultSummary {
                session: Some("2025-26".to_string()),
                section: Some("A".to_string()),
                registered_courses: Some(6),
                failed_courses: Some(0),
                registered_credits: Some(22.0),
                earned_credits: Some(22.0),
                sgpa: Some(8.5),
                cgpa: Some(8.5),
                result_date: Some("2026-01-15".to_string()),
            },
            erp_proto::types::ResultSummary {
                session: Some("2026-27".to_string()),
                section: None,
                registered_courses: Some(6),
                failed_courses: Some(1),
                registered_credits: Some(22.0),
                earned_credits: Some(20.0),
                sgpa: Some(f32::NAN),
                cgpa: None,
                result_date: None,
            },
        ],
        fetched_at_unix: FETCHED_AT,
    });
    assert!(results.is_published);
    assert_eq!(results.sgpa, None);
    assert_eq!(results.cgpa, None);
    assert!(results.schema_verified);
    // Summaries surface verbatim (corrupt figures absent, never 0)
    // and drive the credit total: 22 + 20 earned, not the legacy
    // course rows (one of which printed no credits at all).
    assert_eq!(results.summaries.len(), 2);
    assert_eq!(results.summaries[0].earned_credits, Some(22.0));
    assert_eq!(results.summaries[0].sgpa, Some(8.5));
    assert_eq!(results.summaries[1].failed_courses, Some(1));
    assert_eq!(results.summaries[1].sgpa, None);
    assert_eq!(results.total_credits, Some(42.0));
    assert_eq!(results.courses[0].grade_points, None);
    assert_eq!(results.courses[0].total_marks, None);
    assert_eq!(results.courses[0].grade, None);

    // A declared mark with no printed maximum: total stands, percent
    // is withheld rather than computed against an invented maximum.
    let detail = ErpInternalMarksDetail::from(&InternalMarksDetailData {
        course_code: "MOCK301".to_string(),
        course_name: None,
        components: vec![InternalMarkComponent {
            assessment_type: "Mock Assessment".to_string(),
            obtained: Some(8.0),
            max: None,
        }],
        fetched_at_unix: FETCHED_AT,
    });
    assert_eq!(detail.obtained_total, Some(8.0));
    assert_eq!(detail.percent_of_declared_max, None);
}

#[test]
fn increment2_domain_records_serialise_round_trip() {
    let term = term();
    let internal_marks =
        internal_marks_record(&(INTERNAL_MARKS.parse)(INTERNAL_MARKS_HTML, FETCHED_AT).unwrap());
    let detail = ErpInternalMarksDetail::from(
        &(INTERNAL_MARKS_DETAIL.parse)(INTERNAL_MARKS_DETAIL_HTML, FETCHED_AT).unwrap(),
    );
    let results = results_record(&(RESULTS.parse)(RESULTS_HTML, FETCHED_AT).unwrap());
    let exams =
        exam_schedule_record(&(EXAM_SCHEDULE.parse)(EXAM_SCHEDULE_HTML, FETCHED_AT).unwrap());
    let holidays = holidays_record(&(HOLIDAYS.parse)(HOLIDAYS_HTML, FETCHED_AT).unwrap());
    let placements = placements_record(&(PLACEMENT.parse)(PLACEMENT_HTML, FETCHED_AT).unwrap());
    let registered = course_registered_record(
        &(COURSE_REGISTERED.parse)(COURSE_REGISTERED_HTML, FETCHED_AT).unwrap(),
    );
    let profile = profile_record(&(PROFILE.parse)(PROFILE_HTML, FETCHED_AT).unwrap());
    // Term-scoped new pages refuse another term's envelope, like the
    // increment-1 pages.
    let results_payload = (RESULTS.parse)(RESULTS_HTML, FETCHED_AT).unwrap();
    let results_json = encode_cache(
        &RESULTS,
        Some(&term),
        SyncGeneration(1),
        FETCHED_AT,
        &results_payload,
    )
    .unwrap();
    let other = TermKey::new("2026-27", "Sem 6").unwrap();
    assert_eq!(
        decode_cache(&RESULTS, Some(&other), &results_json),
        Err(BridgeError::WrongTerm { page: "results" })
    );

    macro_rules! round_trip {
        ($record:expr, $type:ty) => {
            assert_eq!(
                serde_json::from_str::<$type>(&serde_json::to_string(&$record).unwrap()).unwrap(),
                $record
            )
        };
    }
    round_trip!(internal_marks, ErpInternalMarks);
    round_trip!(detail, ErpInternalMarksDetail);
    round_trip!(results, ErpResults);
    round_trip!(exams, ErpExamSchedule);
    round_trip!(holidays, ErpHolidays);
    round_trip!(placements, ErpPlacements);
    round_trip!(registered, ErpCourseRegistered);
    round_trip!(profile, ErpProfile);
}

#[test]
fn attendance_fees_notices_timetable_exams_marks_grades_and_profile_records_ride_page_content_unchanged()
 {
    // FFI increment: the records the bridge derives are exactly what
    // PageContent hands Kotlin — no second shape, no field dropped in
    // between. Fees stay read-only in the carried record too.
    use mmate_domain::policy::page_state::PageContent;

    let attendance = attendance_record(&(ATTENDANCE.parse)(ATTENDANCE_HTML, FETCHED_AT).unwrap());
    let PageContent::Attendance { data } = (PageContent::Attendance {
        data: attendance.clone(),
    }) else {
        panic!("attendance content variant");
    };
    assert_eq!(data, attendance);
    // Unknown threshold/OD rule: no planner verdict rides along.
    assert!(
        data.courses
            .iter()
            .all(|c| c.skippable.is_none() && c.classes_needed.is_none())
    );

    let fees = fees_record(&(FEES.parse)(FEES_HTML, FETCHED_AT).unwrap());
    let PageContent::Fees { data } = (PageContent::Fees { data: fees.clone() }) else {
        panic!("fees content variant");
    };
    assert_eq!(data, fees);
    let json = serde_json::to_string(&data).unwrap();
    for banned in ["pay_url", "gateway", "checkout", "hand_off", "handoff"] {
        assert!(!json.contains(banned), "fees record carries {banned}");
    }

    let notices = notices_record(&(NOTICES.parse)(NOTICES_HTML, FETCHED_AT).unwrap());
    let PageContent::Notices { data } = (PageContent::Notices {
        data: notices.clone(),
    }) else {
        panic!("notices content variant");
    };
    assert_eq!(data, notices);

    let timetable = timetable_record(&(TIMETABLE.parse)(TIMETABLE_HTML, FETCHED_AT).unwrap());
    let PageContent::Timetable { data } = (PageContent::Timetable {
        data: timetable.clone(),
    }) else {
        panic!("timetable content variant");
    };
    assert_eq!(data, timetable);

    let exams =
        exam_schedule_record(&(EXAM_SCHEDULE.parse)(EXAM_SCHEDULE_HTML, FETCHED_AT).unwrap());
    let PageContent::Exams { data } = (PageContent::Exams {
        data: exams.clone(),
    }) else {
        panic!("exams content variant");
    };
    assert_eq!(data, exams);

    let marks =
        internal_marks_record(&(INTERNAL_MARKS.parse)(INTERNAL_MARKS_HTML, FETCHED_AT).unwrap());
    let PageContent::Marks { data } = (PageContent::Marks {
        data: marks.clone(),
    }) else {
        panic!("marks content variant");
    };
    assert_eq!(data, marks);

    let results = results_record(&(RESULTS.parse)(RESULTS_HTML, FETCHED_AT).unwrap());
    let PageContent::Grades { data } = (PageContent::Grades {
        data: results.clone(),
    }) else {
        panic!("grades content variant");
    };
    assert_eq!(data, results);
    // Display-only printed figures: no planner field rides along
    // while MITAOE's GPA rules are unverified.
    let json = serde_json::to_string(&data).unwrap();
    for banned in ["planner", "needed", "target_cgpa"] {
        assert!(!json.contains(banned), "results record carries {banned}");
    }

    let profile = profile_record(&(PROFILE.parse)(PROFILE_HTML, FETCHED_AT).unwrap());
    let PageContent::Profile { data } = (PageContent::Profile {
        data: profile.clone(),
    }) else {
        panic!("profile content variant");
    };
    assert_eq!(data, profile);
}
