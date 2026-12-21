//! Fixture parse tests. Fixtures are MOCK (invented data, labelled in each
//! file); these tests pin the typed-output contract that real-layout
//! parsers must keep after ERP recon.

use erp_proto::error::ErpError;
use erp_proto::pagespec::{self, Query};
use erp_proto::parsers::{
    academic_calendar, admit_card, attendance, exam_schedule, fees, marks, notices, profile,
    results, timetable,
};
use erp_proto::types::{AssessmentKind, Weekday};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

#[test]
fn attendance_fixture_parses() {
    let data = attendance::parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
        .expect("mock attendance parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.courses.len(), 3);
    let first = &data.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.percent(), Some(85.0)); // ERP-printed value wins
    assert_eq!(first.skippable(75.0), 5);
    assert_eq!(first.history.len(), 3); // per-lecture grain when ERP posts it
    assert_eq!(data.courses[1].history.len(), 0); // totals-only degrades
    let lab = &data.courses[2];
    assert_eq!(lab.erp_percent, None);
    assert_eq!(lab.percent(), Some(100.0)); // computed fallback
    assert!(!pagespec::ATTENDANCE.is_empty(&data));
}

#[test]
fn timetable_fixture_parses() {
    let data = timetable::parse_timetable(include_str!("../fixtures/timetable.html"), NOW)
        .expect("mock timetable parses");
    assert_eq!(data.slots.len(), 3);
    assert_eq!(data.slots[0].weekday, Weekday::Mon);
    assert_eq!(data.slots[0].start_min, 9 * 60);
    assert_eq!(data.slots[1].weekday, Weekday::Mon); // "Monday" also parses
    assert_eq!(data.slots[2].end_min, 15 * 60);
    assert_eq!(data.slots[2].batch.as_deref(), Some("M1"));
}

#[test]
fn marks_fixture_parses_with_30_20_50_scheme() {
    let data = marks::parse_marks(include_str!("../fixtures/marks.html"), NOW)
        .expect("mock marks parse");
    assert_eq!(data.assessments.len(), 5);
    assert_eq!(data.assessments[0].kind, AssessmentKind::Ia);
    assert_eq!(data.assessments[0].effective_max(), Some(30.0));
    assert_eq!(data.assessments[0].sub_components.len(), 3); // IA sub-split
    assert_eq!(data.assessments[0].sub_components[1].obtained, Some(9.5));
    assert_eq!(data.assessments[1].kind, AssessmentKind::Mse);
    assert_eq!(data.assessments[1].effective_max(), Some(20.0));
    // ESE not yet declared: obtained stays None, never 0.
    assert_eq!(data.assessments[2].kind, AssessmentKind::Ese);
    assert_eq!(data.assessments[2].obtained, None);
    assert_eq!(data.assessments[2].effective_max(), Some(50.0));
    // Unknown label stays Other with its printed max.
    assert_eq!(data.assessments[4].kind, AssessmentKind::Other);
    assert_eq!(data.assessments[4].effective_max(), Some(50.0));
}

#[test]
fn results_fixture_parses() {
    let data = results::parse_results(include_str!("../fixtures/results.html"), NOW)
        .expect("mock results parse");
    assert_eq!(data.courses.len(), 2);
    assert_eq!(data.sgpa, Some(8.42));
    assert_eq!(data.cgpa, Some(8.15));
    assert_eq!(data.courses[0].grade.as_deref(), Some("A"));
}

#[test]
fn fees_fixture_parses_in_paise() {
    let data = fees::parse_fees(include_str!("../fixtures/fees.html"), NOW)
        .expect("mock fees parse");
    assert_eq!(data.components.len(), 2);
    assert_eq!(data.total_due_paise, 12_500_000);
    assert_eq!(data.balance_paise(), 6_000_000); // ERP-printed balance
    assert!(!data.is_cleared());
    assert_eq!(data.receipts.len(), 1);
    assert_eq!(data.receipts[0].amount_paise, 6_500_000);
    assert_eq!(data.components[0].paid_paise, Some(5_500_000));
    assert_eq!(data.due_date.as_deref(), Some("2027-01-15"));
}

#[test]
fn notices_fixture_parses() {
    let data = notices::parse_notices(include_str!("../fixtures/notices.html"), NOW)
        .expect("mock notices parse");
    assert_eq!(data.notices.len(), 2);
    assert_eq!(data.notices[0].id.as_deref(), Some("mock-n1"));
    assert_eq!(data.notices[1].id, None);
    assert_eq!(data.notices[0].source.as_deref(), Some("Mock Library"));
}

#[test]
fn exam_schedule_fixture_parses() {
    let data = exam_schedule::parse_exam_schedule(
        include_str!("../fixtures/exam_schedule.html"),
        NOW,
    )
    .expect("mock exam schedule parses");
    assert_eq!(data.exams.len(), 2);
    assert_eq!(data.exams[0].date, "2027-05-03");
    assert_eq!(data.exams[0].start_min, Some(10 * 60));
    assert_eq!(data.exams[1].venue, None);
}

#[test]
fn admit_card_fixture_parses() {
    let data = admit_card::parse_admit_card(include_str!("../fixtures/admit_card.html"), NOW)
        .expect("mock admit card parses");
    assert!(data.download_available);
    assert_eq!(data.seat_no.as_deref(), Some("M-42"));
    assert_eq!(data.reporting_min, Some(9 * 60 + 30));
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));
}

#[test]
fn profile_fixture_parses() {
    let data = profile::parse_profile(include_str!("../fixtures/profile.html"), NOW)
        .expect("mock profile parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.phone, None);
}

#[test]
fn academic_calendar_fixture_parses() {
    let data = academic_calendar::parse_academic_calendar(
        include_str!("../fixtures/academic_calendar.html"),
        NOW,
    )
    .expect("mock calendar parses");
    assert_eq!(data.academic_year.as_deref(), Some("2026-27"));
    assert_eq!(data.entries.len(), 2);
    assert_eq!(data.entries[0].end_date.as_deref(), Some("2027-01-02"));
}

#[test]
fn unrecognised_layout_is_a_typed_error_never_empty() {
    // Anything without the mock marker — e.g. a real ERP page today — must
    // fail loudly instead of parsing as empty data.
    let err = attendance::parse_attendance("<html><body>real page?</body></html>", NOW)
        .expect_err("unknown layout must error");
    assert!(matches!(
        err,
        ErpError::UnrecognisedLayout { ref page, .. } if page == "attendance"
    ));
}

#[test]
fn registry_has_ten_unique_pages() {
    let names = pagespec::names();
    assert_eq!(
        names,
        vec![
            "attendance",
            "timetable",
            "marks",
            "results",
            "fees",
            "notices",
            "exam_schedule",
            "admit_card",
            "profile",
            "academic_calendar",
        ]
    );
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "page names must be unique");
}

#[test]
fn request_builders_refuse_until_recon() {
    // No guessed URLs: every builder is a ReconPending stub for now.
    assert_eq!(
        (pagespec::ATTENDANCE.build_request)(&Query::NONE),
        Err(ErpError::ReconPending("attendance".to_string()))
    );
    // Argument validation still runs before the stub.
    assert!(matches!(
        (pagespec::FEES.build_request)(&Query::NONE),
        Err(ErpError::InvalidArgument(_))
    ));
    let fees_query = Query {
        semester: None,
        args: &[("academic_year", "2026-27")],
    };
    assert_eq!(
        (pagespec::FEES.build_request)(&fees_query),
        Err(ErpError::ReconPending("fees".to_string()))
    );
}

#[test]
fn cache_json_round_trips() {
    // The cache stores parsed JSON; it must read back identically.
    let data = attendance::parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
        .expect("mock attendance parses");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: erp_proto::types::AttendanceData =
        serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}
