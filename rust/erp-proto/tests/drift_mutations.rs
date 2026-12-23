//! Mutation / drift tests (RED-TEAM-2 P0-4/5/6).
//!
//! Fixtures are MOCK (invented values, recon-verified columns). These
//! tests mutate them the way ERP drift would — renamed columns,
//! corrupted numbers, vanished rows, login-page bodies — and pin the
//! contract: a mutated fixture fails loudly as
//! [`ErpError::UnrecognisedLayout`], or parses empty in a way the
//! cache guard refuses to store over good data. Nothing may silently
//! become empty/wrong data.

use std::fmt::Debug;

use erp_proto::auth::{
    AttemptGate, FailureKind, GateRefusal, IdentifierCheck, NextStep, check_identifier,
};
use erp_proto::cache_guard::{
    CacheDecision, EmptyPolicy, ExistingCache, KeepReason, decide_for_spec,
};
use erp_proto::error::{ErpError, ErpResult};
use erp_proto::pagespec::{self, Query};
use erp_proto::parsers::{
    admit_card, assignments, attendance, attendance_history, course_registered, dashboard,
    disciplinary, exam_registration, exam_schedule, feedback, fees, grievance_history, holidays,
    hostel_fees, internal_marks, internal_marks_detail, marks_details, mentor, notices, od_records,
    placement, profile, results, revaluation_details, student_detail, timetable,
};
use erp_proto::term::{TermDisposition, TermKey, TermRecord, apply_rollover};
use erp_proto::types::{OdRule, PercentConsistency};
use serde::Serialize;
use serde::de::DeserializeOwned;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

fn mutate(fixture: &str, from: &str, to: &str) -> String {
    assert!(fixture.contains(from), "mutation target missing: {from}");
    let mutated = fixture.replace(from, to);
    assert_ne!(mutated, fixture, "mutation must change the fixture");
    mutated
}

fn assert_layout<T: Debug>(result: ErpResult<T>, page: &str) {
    match result {
        Err(ErpError::UnrecognisedLayout { page: got, detail }) => {
            assert_eq!(got, page, "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for {page}, got {other:?}"),
    }
}

type ParseEmpty = fn(&str) -> ErpResult<bool>;
type ParseRoundTrip = fn(&str) -> Result<(), String>;

fn round_trip<T>(data: &T) -> Result<(), String>
where
    T: Serialize + DeserializeOwned + PartialEq + Debug,
{
    let json = serde_json::to_string(data).map_err(|e| e.to_string())?;
    let back: T = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    if &back == data {
        Ok(())
    } else {
        Err(format!("round-trip mismatch: {back:?} vs {data:?}"))
    }
}

/// Every page: name, fixture, parse-to-is_empty, parse-to-round-trip,
/// and whether the fixture is a legitimate empty state.
fn all_pages() -> Vec<(&'static str, &'static str, ParseEmpty, ParseRoundTrip, bool)> {
    vec![
        (
            "dashboard",
            include_str!("../fixtures/dashboard.html"),
            |h| dashboard::parse_dashboard(h, NOW).map(|d| pagespec::DASHBOARD.is_empty(&d)),
            |h| round_trip(&dashboard::parse_dashboard(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "attendance",
            include_str!("../fixtures/attendance.html"),
            |h| attendance::parse_attendance(h, NOW).map(|d| pagespec::ATTENDANCE.is_empty(&d)),
            |h| round_trip(&attendance::parse_attendance(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "attendance_history",
            include_str!("../fixtures/attendance_history.html"),
            |h| {
                attendance_history::parse_attendance_history(h, NOW)
                    .map(|d| pagespec::ATTENDANCE_HISTORY.is_empty(&d))
            },
            |h| {
                round_trip(
                    &attendance_history::parse_attendance_history(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "timetable",
            include_str!("../fixtures/timetable.html"),
            |h| timetable::parse_timetable(h, NOW).map(|d| pagespec::TIMETABLE.is_empty(&d)),
            |h| round_trip(&timetable::parse_timetable(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "internal_marks",
            include_str!("../fixtures/internal_marks.html"),
            |h| {
                internal_marks::parse_internal_marks(h, NOW)
                    .map(|d| pagespec::INTERNAL_MARKS.is_empty(&d))
            },
            |h| {
                round_trip(
                    &internal_marks::parse_internal_marks(h, NOW).map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "internal_marks_detail",
            include_str!("../fixtures/internal_marks_detail.html"),
            |h| {
                internal_marks_detail::parse_internal_marks_detail(h, NOW)
                    .map(|d| pagespec::INTERNAL_MARKS_DETAIL.is_empty(&d))
            },
            |h| {
                round_trip(
                    &internal_marks_detail::parse_internal_marks_detail(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "marks_details",
            include_str!("../fixtures/marks_details.html"),
            |h| {
                marks_details::parse_marks_details(h, NOW)
                    .map(|d| pagespec::MARKS_DETAILS.is_empty(&d))
            },
            |h| round_trip(&marks_details::parse_marks_details(h, NOW).map_err(|e| e.to_string())?),
            true,
        ),
        (
            "results",
            include_str!("../fixtures/results.html"),
            |h| results::parse_results(h, NOW).map(|d| pagespec::RESULTS.is_empty(&d)),
            |h| round_trip(&results::parse_results(h, NOW).map_err(|e| e.to_string())?),
            true,
        ),
        (
            "fees",
            include_str!("../fixtures/fees.html"),
            |h| fees::parse_fees(h, NOW).map(|d| pagespec::FEES.is_empty(&d)),
            |h| round_trip(&fees::parse_fees(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "hostel_fees",
            include_str!("../fixtures/hostel_fees.html"),
            |h| hostel_fees::parse_hostel_fees(h, NOW).map(|d| pagespec::HOSTEL_FEES.is_empty(&d)),
            |h| round_trip(&hostel_fees::parse_hostel_fees(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "notices",
            include_str!("../fixtures/notices.html"),
            |h| notices::parse_notices(h, NOW).map(|d| pagespec::NOTICES.is_empty(&d)),
            |h| round_trip(&notices::parse_notices(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "exam_schedule",
            include_str!("../fixtures/exam_schedule.html"),
            |h| {
                exam_schedule::parse_exam_schedule(h, NOW)
                    .map(|d| pagespec::EXAM_SCHEDULE.is_empty(&d))
            },
            |h| round_trip(&exam_schedule::parse_exam_schedule(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "exam_registration",
            include_str!("../fixtures/exam_registration.html"),
            |h| {
                exam_registration::parse_exam_registration(h, NOW)
                    .map(|d| pagespec::EXAM_REGISTRATION.is_empty(&d))
            },
            |h| {
                round_trip(
                    &exam_registration::parse_exam_registration(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "admit_card",
            include_str!("../fixtures/admit_card.html"),
            |h| admit_card::parse_admit_card(h, NOW).map(|d| pagespec::ADMIT_CARD.is_empty(&d)),
            |h| round_trip(&admit_card::parse_admit_card(h, NOW).map_err(|e| e.to_string())?),
            true,
        ),
        (
            "profile",
            include_str!("../fixtures/profile.html"),
            |h| profile::parse_profile(h, NOW).map(|d| pagespec::PROFILE.is_empty(&d)),
            |h| round_trip(&profile::parse_profile(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "student_detail",
            include_str!("../fixtures/student_detail.html"),
            |h| {
                student_detail::parse_student_detail(h, NOW)
                    .map(|d| pagespec::STUDENT_DETAIL.is_empty(&d))
            },
            |h| {
                round_trip(
                    &student_detail::parse_student_detail(h, NOW).map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "course_registered",
            include_str!("../fixtures/course_registered.html"),
            |h| {
                course_registered::parse_course_registered(h, NOW)
                    .map(|d| pagespec::COURSE_REGISTERED.is_empty(&d))
            },
            |h| {
                round_trip(
                    &course_registered::parse_course_registered(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "od_records",
            include_str!("../fixtures/od_records.html"),
            |h| od_records::parse_od_records(h, NOW).map(|d| pagespec::OD_RECORDS.is_empty(&d)),
            |h| round_trip(&od_records::parse_od_records(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "placement",
            include_str!("../fixtures/placement.html"),
            |h| placement::parse_placement(h, NOW).map(|d| pagespec::PLACEMENT.is_empty(&d)),
            |h| round_trip(&placement::parse_placement(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "holidays",
            include_str!("../fixtures/holidays.html"),
            |h| holidays::parse_holidays(h, NOW).map(|d| pagespec::HOLIDAYS.is_empty(&d)),
            |h| round_trip(&holidays::parse_holidays(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "assignments",
            include_str!("../fixtures/assignments.html"),
            |h| assignments::parse_assignments(h, NOW).map(|d| pagespec::ASSIGNMENTS.is_empty(&d)),
            |h| round_trip(&assignments::parse_assignments(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "mentor",
            include_str!("../fixtures/mentor.html"),
            |h| mentor::parse_mentor(h, NOW).map(|d| pagespec::MENTOR.is_empty(&d)),
            |h| round_trip(&mentor::parse_mentor(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "feedback",
            include_str!("../fixtures/feedback.html"),
            |h| feedback::parse_feedback(h, NOW).map(|d| pagespec::FEEDBACK.is_empty(&d)),
            |h| round_trip(&feedback::parse_feedback(h, NOW).map_err(|e| e.to_string())?),
            false,
        ),
        (
            "grievance_history",
            include_str!("../fixtures/grievance_history.html"),
            |h| {
                grievance_history::parse_grievance_history(h, NOW)
                    .map(|d| pagespec::GRIEVANCE_HISTORY.is_empty(&d))
            },
            |h| {
                round_trip(
                    &grievance_history::parse_grievance_history(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
        (
            "disciplinary",
            include_str!("../fixtures/disciplinary.html"),
            |h| {
                disciplinary::parse_disciplinary(h, NOW)
                    .map(|d| pagespec::DISCIPLINARY.is_empty(&d))
            },
            |h| round_trip(&disciplinary::parse_disciplinary(h, NOW).map_err(|e| e.to_string())?),
            true,
        ),
        (
            "revaluation_details",
            include_str!("../fixtures/revaluation_details.html"),
            |h| {
                revaluation_details::parse_revaluation_details(h, NOW)
                    .map(|d| pagespec::REVALUATION_DETAILS.is_empty(&d))
            },
            |h| {
                round_trip(
                    &revaluation_details::parse_revaluation_details(h, NOW)
                        .map_err(|e| e.to_string())?,
                )
            },
            false,
        ),
    ]
}

#[test]
fn every_fixture_parses_with_expected_emptiness_and_round_trips() {
    let pages = all_pages();
    assert_eq!(pages.len(), 26, "25 registry pages + disabled hostel_fees");
    for (page, fixture, parse_empty, parse_round_trip, expected_empty) in pages {
        assert_eq!(
            parse_empty(fixture).unwrap_or_else(|e| panic!("{page} fixture parses: {e:?}")),
            expected_empty,
            "{page} emptiness"
        );
        parse_round_trip(fixture).unwrap_or_else(|e| panic!("{page} cache JSON round-trips: {e}"));
    }
}

#[test]
fn removing_the_layout_marker_fails_loudly_on_every_page() {
    // Simulates any real/drifted ERP body: no recognised layout, so a
    // typed drift error naming the page — never a silent empty parse,
    // including on legitimately-empty pages.
    for (page, fixture, parse_empty, _, _) in all_pages() {
        let mutated = mutate(fixture, "MOCK FIXTURE", "DRIFTED PAGE");
        assert_layout(parse_empty(&mutated), page);
    }
}

#[test]
fn login_bounce_and_maintenance_bodies_are_drift_not_empty() {
    // Session expiry mid-sync often returns HTTP 200 with the login
    // page; maintenance returns a notice page. Neither may parse as
    // empty data on any page shape.
    let bodies = [
        "",
        "<html><body><form>Username Password Captcha Login</form></body></html>",
        "<html><body>ERP under maintenance. Please try later.</body></html>",
        "<html><body>Session expired. Please login again.</body></html>",
    ];
    for body in bodies {
        assert_layout(attendance::parse_attendance(body, NOW), "attendance");
        assert_layout(results::parse_results(body, NOW), "results");
        assert_layout(dashboard::parse_dashboard(body, NOW), "dashboard");
        assert_layout(fees::parse_fees(body, NOW), "fees");
    }
}

#[test]
fn renamed_or_corrupted_columns_fail_loudly() {
    let attendance_fixture = include_str!("../fixtures/attendance.html");
    // Renamed OD column: required field vanishes.
    assert_layout(
        attendance::parse_attendance(
            &mutate(attendance_fixture, "data-od=\"1\"", "data-odd=\"1\""),
            NOW,
        ),
        "attendance",
    );
    // Corrupted counts / percent: strict number parsing, no coercion.
    assert_layout(
        attendance::parse_attendance(
            &mutate(
                attendance_fixture,
                "data-total=\"40\"",
                "data-total=\"forty\"",
            ),
            NOW,
        ),
        "attendance",
    );
    assert_layout(
        attendance::parse_attendance(
            &mutate(
                attendance_fixture,
                "data-present=\"34\"",
                "data-present=\"-1\"",
            ),
            NOW,
        ),
        "attendance",
    );
    assert_layout(
        attendance::parse_attendance(
            &mutate(
                attendance_fixture,
                "data-percent=\"85.0\"",
                "data-percent=\"85%\"",
            ),
            NOW,
        ),
        "attendance",
    );

    let fees_fixture = include_str!("../fixtures/fees.html");
    // Indian-format commas must not silently parse as a smaller amount.
    assert_layout(
        fees::parse_fees(
            &mutate(
                fees_fixture,
                "data-outstanding-paise=\"5500000\"",
                "data-outstanding-paise=\"55,00,000\"",
            ),
            NOW,
        ),
        "fees",
    );
    assert_layout(
        fees::parse_fees(&mutate(fees_fixture, "data-category=", "data-head="), NOW),
        "fees",
    );

    // Unknown weekday, malformed boolean, non-numeric credits/count.
    assert_layout(
        timetable::parse_timetable(
            &mutate(
                include_str!("../fixtures/timetable.html"),
                "data-day=\"Mon\"",
                "data-day=\"Funday\"",
            ),
            NOW,
        ),
        "timetable",
    );
    assert_layout(
        course_registered::parse_course_registered(
            &mutate(
                include_str!("../fixtures/course_registered.html"),
                "data-honor=\"true\"",
                "data-honor=\"maybe\"",
            ),
            NOW,
        ),
        "course_registered",
    );
    assert_layout(
        assignments::parse_assignments(
            &mutate(
                include_str!("../fixtures/assignments.html"),
                "data-mock-assignments-count=\"3\"",
                "data-mock-assignments-count=\"three\"",
            ),
            NOW,
        ),
        "assignments",
    );
    assert_layout(
        profile::parse_profile(
            &mutate(
                include_str!("../fixtures/profile.html"),
                "data-mock-name=",
                "data-mock-fullname=",
            ),
            NOW,
        ),
        "profile",
    );
    assert_layout(
        admit_card::parse_admit_card(
            &mutate(
                include_str!("../fixtures/admit_card.html"),
                "data-mock-download-available=\"false\"",
                "data-mock-download-available=\"perhaps\"",
            ),
            NOW,
        ),
        "admit_card",
    );
    assert_layout(
        internal_marks_detail::parse_internal_marks_detail(
            &mutate(
                include_str!("../fixtures/internal_marks_detail.html"),
                "data-obtained=\"8\"",
                "data-obtained=\"eight\"",
            ),
            NOW,
        ),
        "internal_marks_detail",
    );
    assert_layout(
        notices::parse_notices(
            &mutate(
                include_str!("../fixtures/notices.html"),
                "data-title=",
                "data-headline=",
            ),
            NOW,
        ),
        "notices",
    );
}

#[test]
fn vanished_rows_parse_empty_and_guard_keeps_good_cache() {
    // Row-kind drift: layout marker survives, rows vanish. The parse
    // is empty, and the guard must refuse to store it over good data.
    let drifted = mutate(
        include_str!("../fixtures/attendance.html"),
        "data-mock-row=\"attendance\"",
        "data-mock-row=\"attendence\"",
    );
    let parsed = attendance::parse_attendance(&drifted, NOW).expect("marker still recognised");
    assert!(pagespec::ATTENDANCE.is_empty(&parsed));
    let decision = decide_for_spec(&pagespec::ATTENDANCE, ExistingCache::NonEmpty, Ok(parsed));
    assert_eq!(
        decision,
        CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty)
    );

    // Same for fees rows vanishing. Instalments are data too (see the
    // FEES spec), so they must vanish as well for the parse to be empty.
    let drifted = mutate(
        include_str!("../fixtures/fees.html"),
        "data-mock-row=\"fee-row\"",
        "data-mock-row=\"fee-rows\"",
    );
    let drifted = mutate(
        &drifted,
        "data-mock-row=\"fee-installment\"",
        "data-mock-row=\"fee-installments\"",
    );
    let parsed = fees::parse_fees(&drifted, NOW).expect("marker still recognised");
    assert!(pagespec::FEES.is_empty(&parsed));
    assert_eq!(
        decide_for_spec(&pagespec::FEES, ExistingCache::NonEmpty, Ok(parsed)),
        CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty)
    );

    // Dashboard: all widgets vanish (rows renamed + page attrs renamed).
    let mut drifted = mutate(
        include_str!("../fixtures/dashboard.html"),
        "data-mock-row=",
        "data-mock-rows=",
    );
    drifted = mutate(
        &drifted,
        "data-mock-attendance-overall-percent=",
        "data-mock-attendance=",
    );
    drifted = mutate(
        &drifted,
        "data-mock-assignments-count=",
        "data-mock-assignments=",
    );
    let parsed = dashboard::parse_dashboard(&drifted, NOW).expect("marker still recognised");
    assert!(parsed.is_empty());
    assert_eq!(
        decide_for_spec(&pagespec::DASHBOARD, ExistingCache::NonEmpty, Ok(parsed)),
        CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty)
    );
}

#[test]
fn truncated_body_never_yields_partial_truth() {
    // First 200 chars keep the marker comment but cut the summary
    // boxes and every row: missing required summary is layout drift
    // (never zeroed summary boxes), and the guard keeps good cache.
    let fixture = include_str!("../fixtures/attendance.html");
    let truncated: String = fixture.chars().take(200).collect();
    let outcome = attendance::parse_attendance(&truncated, NOW);
    assert!(
        matches!(outcome, Err(ErpError::UnrecognisedLayout { .. })),
        "truncated summary must fail loudly: {outcome:?}"
    );
    assert_eq!(
        decide_for_spec(&pagespec::ATTENDANCE, ExistingCache::NonEmpty, outcome),
        CacheDecision::KeepExisting(KeepReason::Drift)
    );
}

#[test]
fn every_truncation_and_hostile_body_is_typed_never_a_panic() {
    // A cut-off ERP response can end at any byte: every char-boundary
    // prefix of every fixture must come back as data or a typed
    // layout error, never a panic and never partial truth. A prefix
    // that has not even reached the layout marker is unrecognised
    // layout on every page, including legitimately-empty ones.
    for (page, fixture, parse_empty, _, _) in all_pages() {
        for (index, _) in fixture.char_indices() {
            let prefix = &fixture[..index];
            let outcome = parse_empty(prefix);
            if !prefix.contains("MOCK FIXTURE") {
                assert!(
                    matches!(outcome, Err(ErpError::UnrecognisedLayout { .. })),
                    "{page} prefix of {index} bytes without the marker must fail: {outcome:?}"
                );
            }
        }
        // Hostile shapes no fixture carries: NULs, an unterminated
        // tag/quote, a row hidden in a script, bidi/unicode text.
        for body in [
            "",
            "\0\0\0",
            "<!-- MOCK FIXTURE --><tr data-mock-row=",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"notice\" data-title=\"unterminated",
            "<!-- MOCK FIXTURE --><script><tr data-mock-row=\"notice\" data-title=\"x\"></script>",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"notice\" data-title=\"\u{202e}\u{1f600}\">",
            "<!-- MOCK FIXTURE --><tr data-mock-row=\"fee-row\" data-year=\"2026-27\">",
        ] {
            let outcome = parse_empty(body);
            if !body.contains("MOCK FIXTURE") {
                assert!(
                    matches!(outcome, Err(ErpError::UnrecognisedLayout { .. })),
                    "{page} hostile body without the marker must fail: {outcome:?}"
                );
            }
        }
    }
}

#[test]
fn guard_first_fetch_and_session_expiry_paths() {
    // Legitimately-empty first fetch stores (results unpublished).
    let empty_results =
        results::parse_results(include_str!("../fixtures/results.html"), NOW).expect("parses");
    assert!(matches!(
        decide_for_spec(&pagespec::RESULTS, ExistingCache::Absent, Ok(empty_results)),
        CacheDecision::Store(_)
    ));

    // Once results exist, an empty parse cannot erase them.
    let published = mutate(
        include_str!("../fixtures/results.html"),
        "</table>",
        "<tr data-mock-row=\"results\" data-code=\"MOCK301\" data-grade=\"A\"></tr></table>",
    );
    let published = results::parse_results(&published, NOW).expect("published results parse");
    assert!(!pagespec::RESULTS.is_empty(&published));
    assert!(matches!(
        decide_for_spec(&pagespec::RESULTS, ExistingCache::Empty, Ok(published)),
        CacheDecision::Store(_)
    ));
    let empty_again =
        results::parse_results(include_str!("../fixtures/results.html"), NOW).expect("parses");
    assert_eq!(
        decide_for_spec(&pagespec::RESULTS, ExistingCache::NonEmpty, Ok(empty_again)),
        CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty)
    );

    // Expected-non-empty first fetch empty: stored suspect, not truth.
    let drifted = mutate(
        include_str!("../fixtures/attendance.html"),
        "data-mock-row=\"attendance\"",
        "data-mock-row=\"attendence\"",
    );
    let parsed = attendance::parse_attendance(&drifted, NOW).expect("parses empty");
    assert!(matches!(
        decide_for_spec(&pagespec::ATTENDANCE, ExistingCache::Absent, Ok(parsed)),
        CacheDecision::StoreSuspectEmpty(_)
    ));

    // Session expiry mid-sync keeps cache with its own reason; with no
    // cache it surfaces as the error itself.
    let decision = decide_for_spec::<erp_proto::types::AttendanceData>(
        &pagespec::ATTENDANCE,
        ExistingCache::NonEmpty,
        Err(ErpError::SessionExpired),
    );
    assert_eq!(
        decision,
        CacheDecision::KeepExisting(KeepReason::SessionExpired)
    );
    let decision = decide_for_spec::<erp_proto::types::AttendanceData>(
        &pagespec::ATTENDANCE,
        ExistingCache::Absent,
        Err(ErpError::SessionExpired),
    );
    assert_eq!(decision, CacheDecision::Reject(ErpError::SessionExpired));

    // Drift error over good cache keeps it, reasoned as drift.
    let decision = decide_for_spec::<erp_proto::types::AttendanceData>(
        &pagespec::ATTENDANCE,
        ExistingCache::NonEmpty,
        Err(ErpError::layout("attendance", "changed")),
    );
    assert_eq!(decision, CacheDecision::KeepExisting(KeepReason::Drift));
}

#[test]
fn registry_declares_schema_term_scope_and_empty_policy() {
    struct Collect(Vec<(&'static str, bool, EmptyPolicy, u32)>);
    impl pagespec::Visit for Collect {
        fn page<T: Serialize + DeserializeOwned + Send + 'static>(
            &mut self,
            spec: &'static pagespec::PageSpec<T>,
        ) {
            self.0.push((
                spec.name,
                spec.term_scoped,
                spec.empty_policy,
                spec.schema_version,
            ));
        }
    }
    let mut collect = Collect(Vec::new());
    pagespec::each(&mut collect);
    // 22 active pages: hostel_fees/marks_details/disciplinary/
    // revaluation_details are disabled and never visited.
    assert_eq!(collect.0.len(), 22);
    for (name, _, _, schema) in &collect.0 {
        // Fees/internal-marks payloads changed at the 22 Dec 2026 real
        // check (Applied/Paid/Excess/Outstanding; course obtained), so
        // those pages bump one version and old caches refetch.
        let expected = if matches!(*name, "fees" | "internal_marks") {
            pagespec::SCHEMA_VERSION + 1
        } else {
            pagespec::SCHEMA_VERSION
        };
        assert_eq!(*schema, expected, "{name} schema version");
    }
    let lookup = |name: &str| {
        collect
            .0
            .iter()
            .find(|(n, _, _, _)| *n == name)
            .map(|(_, term, policy, _)| (*term, *policy))
            .unwrap_or_else(|| panic!("{name} in registry"))
    };
    // Recon-empty pages are legitimately empty; core pages are not.
    // NOTE: timetable sits in the legitimate-empty set, but the 22 Dec
    // 2026 real check saw a filled Class Time Table widget (7 rows) and
    // a "My Time Table" menu item — only Today's Time Table was
    // headers-only. This pins current pagespec policy; whether the
    // timetable page may legitimately be empty needs a product call,
    // because LegitimatelyEmpty lets an empty parse replace good cache.
    for name in ["results", "admit_card", "timetable"] {
        assert_eq!(lookup(name).1, EmptyPolicy::LegitimatelyEmpty, "{name}");
    }
    for name in ["attendance", "profile", "course_registered"] {
        assert_eq!(lookup(name).1, EmptyPolicy::ExpectedNonEmpty, "{name}");
    }
    // Term-scoped vs global split (module docs in pagespec).
    for name in ["attendance", "results", "course_registered", "od_records"] {
        assert!(lookup(name).0, "{name} term-scoped");
    }
    for name in ["profile", "notices", "fees", "holidays", "placement"] {
        assert!(!lookup(name).0, "{name} global");
    }
}

#[test]
fn cache_paths_are_term_and_arg_keyed() {
    let sem5 = TermKey::new("2026-27", "Sem 5").expect("term");
    let repeat_sem5 = TermKey::new("2027-28", "Sem 5").expect("term");

    let path = pagespec::ATTENDANCE
        .cache_path(&Query::for_term(&sem5))
        .expect("term-scoped path");
    assert_eq!(path, "pages/2026-27/Sem%205/attendance.json");
    // Same semester label, next session: different directory, so the
    // repeat term can never overwrite the archived one.
    let repeat_path = pagespec::ATTENDANCE
        .cache_path(&Query::for_term(&repeat_sem5))
        .expect("repeat term path");
    assert_eq!(repeat_path, "pages/2027-28/Sem%205/attendance.json");
    assert_ne!(path, repeat_path);

    // Term-scoped without a term files under the reserved
    // termless bucket: the semester is a filing label only and
    // never gates real data. A real `~current` label escapes, so
    // it can never collide with the bucket.
    assert_eq!(
        pagespec::ATTENDANCE
            .cache_path(&Query::NONE)
            .expect("termless path"),
        "pages/~current/attendance.json"
    );
    let tilde = TermKey::new("~current", "Sem 5").expect("term");
    assert_eq!(
        pagespec::ATTENDANCE
            .cache_path(&Query::for_term(&tilde))
            .expect("tilde term path"),
        "pages/%7Ecurrent/Sem%205/attendance.json"
    );

    // Global pages need no term and ignore one if supplied.
    assert_eq!(
        pagespec::PROFILE.cache_path(&Query::NONE).expect("global"),
        "pages/profile.json"
    );
    assert_eq!(
        pagespec::PROFILE
            .cache_path(&Query::for_term(&sem5))
            .expect("global with term"),
        "pages/profile.json"
    );

    // Popup pages key by course code: course B cannot overwrite A.
    // Each Query borrows a named arg array, so no temporary is built
    // inside a closure and returned by reference.
    let course_a_args = [("course_code", "MOCK301")];
    let course_b_args = [("course_code", "MOCK302")];
    let popup_a = Query {
        term: Some(&sem5),
        args: &course_a_args,
        discovered_href: None,
    };
    let popup_b = Query {
        term: Some(&sem5),
        args: &course_b_args,
        discovered_href: None,
    };
    assert_eq!(
        pagespec::ATTENDANCE_HISTORY
            .cache_path(&popup_a)
            .expect("popup path"),
        "pages/2026-27/Sem%205/attendance_history/MOCK301.json"
    );
    assert_ne!(
        pagespec::ATTENDANCE_HISTORY.cache_path(&popup_a),
        pagespec::ATTENDANCE_HISTORY.cache_path(&popup_b)
    );
    assert!(matches!(
        pagespec::ATTENDANCE_HISTORY.cache_path(&Query::for_term(&sem5)),
        Err(ErpError::InvalidArgument(_))
    ));
}

#[test]
fn rollover_keeps_archived_term_cache_identity() {
    let sem5 = TermKey::new("2026-27", "Sem 5").expect("term");
    let sem6 = TermKey::new("2026-27", "Sem 6").expect("term");
    let mut records = vec![TermRecord::active(sem5.clone())];
    let plan = apply_rollover(&mut records, &sem6, NOW);
    assert_eq!(plan.archive, vec![sem5.clone()]);
    assert_eq!(records.len(), 2, "archive-not-delete");
    assert!(matches!(
        records[0].disposition,
        TermDisposition::Archived { .. }
    ));
    // Archived term's path is unchanged and distinct from the new one.
    assert_ne!(
        pagespec::ATTENDANCE.cache_path(&Query::for_term(&sem5)),
        pagespec::ATTENDANCE.cache_path(&Query::for_term(&sem6))
    );
}

#[test]
fn auth_taxonomy_next_steps_and_gate_integration() {
    // Every auth failure has a distinct, non-replay next step.
    assert_eq!(
        FailureKind::CaptchaRequired.next_step(),
        NextStep::ShowCaptcha
    );
    assert_eq!(
        FailureKind::CaptchaWrong.next_step(),
        NextStep::ReenterCaptcha
    );
    assert_eq!(FailureKind::LockedOut.next_step(), NextStep::WaitForUnlock);
    assert_eq!(
        FailureKind::SessionExpired.next_step(),
        NextStep::SignInAgain
    );
    assert_eq!(
        FailureKind::InvalidCredentials.next_step(),
        NextStep::FixCredentials
    );
    assert_eq!(
        FailureKind::Drift.next_step(),
        NextStep::KeepCacheReportDrift
    );
    assert!(matches!(
        FailureKind::Network.next_step(),
        NextStep::RetryLater { .. }
    ));

    // Wrong-format identifier is caught before it burns budget.
    assert_eq!(
        check_identifier("mock.student@example.invalid"),
        IdentifierCheck::LooksLikeEmail
    );

    // One attempt, captcha wrong: cooldown, then a fresh user attempt.
    let mut gate = AttemptGate::new();
    let permit = gate.begin(true, NOW).expect("attempt");
    gate.record_failure(permit, FailureKind::CaptchaWrong, None, NOW);
    assert_eq!(
        gate.begin(true, NOW).err(),
        Some(GateRefusal::CoolingDown {
            until_unix: NOW + 30
        })
    );
    let permit = gate.begin(true, NOW + 30).expect("after cooldown");
    gate.record_success(permit);
    assert_eq!(gate.consecutive_credential_failures(), 0);
}

#[test]
fn od_maths_consistent_with_fixture_percents() {
    // Fixture-internal consistency (invented values): the printed %
    // values match present-only, so display and planner agree under
    // that rule, and no verdict is offered under an unknown rule.
    let data = attendance::parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
        .expect("attendance parses");
    assert!(data.summary_matches_courses());
    assert!(data.courses.iter().all(|c| c.counts_add_up()));
    assert_eq!(
        data.summary.percent_consistency(),
        PercentConsistency::ConsistentWith(OdRule::PresentOnly)
    );
    let with_od = &data.courses[0];
    assert_eq!(with_od.classes_od, Some(1));
    assert_eq!(
        with_od.percent_consistency(),
        PercentConsistency::ConsistentWith(OdRule::PresentOnly)
    );
    assert_eq!(with_od.percent(), Some(85.0));
    assert_eq!(
        with_od.skippable_with_rule(75.0, OdRule::PresentOnly),
        Some(with_od.skippable(75.0))
    );
    assert_eq!(with_od.skippable_with_rule(75.0, OdRule::Unknown), None);
    assert_eq!(
        with_od.classes_needed_with_rule(75.0, OdRule::Unknown),
        None
    );
    // OD = 0 course cannot distinguish the rules.
    assert_eq!(
        data.courses[1].percent_consistency(),
        PercentConsistency::Ambiguous
    );
}

#[test]
fn cross_page_fixture_consistency() {
    let attendance_data =
        attendance::parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
            .expect("attendance");
    let dashboard_data =
        dashboard::parse_dashboard(include_str!("../fixtures/dashboard.html"), NOW)
            .expect("dashboard");
    // Dashboard overall % equals the attendance summary %.
    assert_eq!(
        dashboard_data.attendance_overall_percent,
        attendance_data.summary.percent
    );
    // Mock dashboard per-subject rows match the first mock attendance
    // courses. (Real dashboard prints ONE combined "All Subjects" row;
    // see parser_dashboard.rs.)
    // Lengths first: a bare zip silently truncates, so an empty
    // dashboard widget would pass this loop without checking a row.
    assert_eq!(dashboard_data.attendance_by_subject.len(), 2);
    assert_eq!(attendance_data.courses.len(), 3);
    for (row, course) in dashboard_data
        .attendance_by_subject
        .iter()
        .zip(attendance_data.courses.iter())
    {
        assert_eq!(row.lectures_present, course.classes_present);
        assert_eq!(row.lectures_total, course.classes_total);
        assert_eq!(row.percent, course.erp_percent);
    }
    // Assignments count agrees between widget page and dashboard.
    let assignments_data =
        assignments::parse_assignments(include_str!("../fixtures/assignments.html"), NOW)
            .expect("assignments");
    assert_eq!(assignments_data.count, dashboard_data.assignments_count);
    // Internal marks does NOT cover the same courses as attendance
    // (real check 22 Dec 2026: extra theory subjects there, lab
    // subjects here) — the join is per full digit+T/L code, and a
    // theory/lab twin pair stays two distinct courses.
    let marks =
        internal_marks::parse_internal_marks(include_str!("../fixtures/internal_marks.html"), NOW)
            .expect("internal marks");
    let mark_codes: Vec<&str> = marks
        .courses
        .iter()
        .map(|c| c.course_code.as_str())
        .collect();
    assert_eq!(mark_codes, ["2301301T", "2301302T", "2301301L"]);
    assert!(
        mark_codes.iter().all(|code| {
            code.len() > 1
                && code[..code.len() - 1].chars().all(|c| c.is_ascii_digit())
                && matches!(code.chars().last(), Some('T' | 'L'))
        }),
        "digit+T/L code shape: {mark_codes:?}"
    );
    // Backlog exam course is flagged backlog in Course Registered.
    let registered = course_registered::parse_course_registered(
        include_str!("../fixtures/course_registered.html"),
        NOW,
    )
    .expect("course registered");
    let exams =
        exam_schedule::parse_exam_schedule(include_str!("../fixtures/exam_schedule.html"), NOW)
            .expect("exam schedule");
    assert_eq!(
        exams
            .exams
            .iter()
            .filter(|e| e.registration_kind == erp_proto::types::ExamRegistrationKind::Backlog)
            .count(),
        1,
        "exactly one backlog exam"
    );
    let backlog_exam = exams
        .exams
        .iter()
        .find(|e| e.registration_kind == erp_proto::types::ExamRegistrationKind::Backlog)
        .expect("one backlog exam");
    assert!(
        registered
            .courses
            .iter()
            .any(|c| c.course_code == backlog_exam.course_code && c.is_backlog)
    );
    // Dashboard holiday/placement rows appear on their own pages.
    let holidays_data =
        holidays::parse_holidays(include_str!("../fixtures/holidays.html"), NOW).expect("holidays");
    assert_eq!(dashboard_data.holidays.len(), 1);
    assert!(holidays_data.holidays.iter().any(|h| {
        h.title == dashboard_data.holidays[0].title && h.date == dashboard_data.holidays[0].date
    }));
    let placement_data =
        placement::parse_placement(include_str!("../fixtures/placement.html"), NOW)
            .expect("placement");
    assert_eq!(dashboard_data.placement.len(), 1);
    assert_eq!(
        placement_data.drives[0].company,
        dashboard_data.placement[0].company
    );
}
