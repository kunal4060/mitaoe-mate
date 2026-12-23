//! Strict mock-marker routing, every parser (wiring audit,
//! 23 Dec 2026): only a body that *opens* as a fixture (optional
//! doctype, then the `<!-- MOCK FIXTURE … -->` comment) may take
//! the mock extraction path. The phrase as page text — a notice
//! title, a remark cell, a script string on a real ERP page —
//! must never route a real page to mock rows, and mock-format
//! rows smuggled into a real-shaped body must never be served as
//! data. Previously ~15 parsers used a loose
//! `html.contains("MOCK FIXTURE")` check; this file pins the
//! strict `has_mock_marker` routing for all of them.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::{
    admit_card, assignments, attendance, attendance_history, course_registered, dashboard,
    disciplinary, exam_registration, exam_schedule, feedback, fees, grievance_history, holidays,
    hostel_fees, internal_marks, internal_marks_detail, marks_details, mentor, notices, od_records,
    placement, profile, results, revaluation_details, student_detail, timetable,
};

const NOW: u64 = 1_767_225_600;

/// The fixture with its opening marker comment stripped and the
/// phrase re-inserted as ordinary page text, mock rows intact:
/// exactly the body a loose `contains` check would misroute.
fn phrase_as_page_text(fixture: &str) -> String {
    let marker = fixture
        .find("MOCK FIXTURE")
        .expect("fixture carries the marker");
    let comment_end = fixture[marker..]
        .find("-->")
        .map(|end| marker + end + "-->".len())
        .expect("marker comment closes");
    format!(
        "<html><body><p>Notice: MOCK FIXTURE drill on Friday</p>{}</body></html>",
        &fixture[comment_end..]
    )
}

/// A parser must never serve the fixture's mock payload for a
/// body whose only marker is page text: either the real-layout
/// path rejects it, or it parses to a legitimately empty result.
fn assert_no_mock_payload<T: std::fmt::Debug>(
    page: &str,
    fixture: &str,
    parse: fn(&str, u64) -> Result<T, ErpError>,
    is_empty: fn(&T) -> bool,
) {
    // Sanity: the fixture itself still parses through the mock
    // path (strict routing did not break the fixture suite).
    parse(fixture, NOW).unwrap_or_else(|error| panic!("{page} fixture must parse: {error:?}"));
    let body = phrase_as_page_text(fixture);
    match parse(&body, NOW) {
        Err(_) => {}
        Ok(data) => assert!(
            is_empty(&data),
            "{page}: phrase as page text served mock payload: {data:?}"
        ),
    }
}

#[test]
fn phrase_as_page_text_never_routes_any_parser_to_mock() {
    assert_no_mock_payload(
        "dashboard",
        include_str!("../fixtures/dashboard.html"),
        dashboard::parse_dashboard,
        pagespec::DASHBOARD.is_empty,
    );
    assert_no_mock_payload(
        "attendance",
        include_str!("../fixtures/attendance.html"),
        attendance::parse_attendance,
        pagespec::ATTENDANCE.is_empty,
    );
    assert_no_mock_payload(
        "attendance_history",
        include_str!("../fixtures/attendance_history.html"),
        attendance_history::parse_attendance_history,
        pagespec::ATTENDANCE_HISTORY.is_empty,
    );
    assert_no_mock_payload(
        "timetable",
        include_str!("../fixtures/timetable.html"),
        timetable::parse_timetable,
        pagespec::TIMETABLE.is_empty,
    );
    assert_no_mock_payload(
        "internal_marks",
        include_str!("../fixtures/internal_marks.html"),
        internal_marks::parse_internal_marks,
        pagespec::INTERNAL_MARKS.is_empty,
    );
    assert_no_mock_payload(
        "internal_marks_detail",
        include_str!("../fixtures/internal_marks_detail.html"),
        internal_marks_detail::parse_internal_marks_detail,
        pagespec::INTERNAL_MARKS_DETAIL.is_empty,
    );
    assert_no_mock_payload(
        "marks_details",
        include_str!("../fixtures/marks_details.html"),
        marks_details::parse_marks_details,
        pagespec::MARKS_DETAILS.is_empty,
    );
    assert_no_mock_payload(
        "results",
        include_str!("../fixtures/results.html"),
        results::parse_results,
        pagespec::RESULTS.is_empty,
    );
    assert_no_mock_payload(
        "fees",
        include_str!("../fixtures/fees.html"),
        fees::parse_fees,
        pagespec::FEES.is_empty,
    );
    assert_no_mock_payload(
        "hostel_fees",
        include_str!("../fixtures/hostel_fees.html"),
        hostel_fees::parse_hostel_fees,
        pagespec::HOSTEL_FEES.is_empty,
    );
    assert_no_mock_payload(
        "notices",
        include_str!("../fixtures/notices.html"),
        notices::parse_notices,
        pagespec::NOTICES.is_empty,
    );
    assert_no_mock_payload(
        "exam_schedule",
        include_str!("../fixtures/exam_schedule.html"),
        exam_schedule::parse_exam_schedule,
        pagespec::EXAM_SCHEDULE.is_empty,
    );
    assert_no_mock_payload(
        "exam_registration",
        include_str!("../fixtures/exam_registration.html"),
        exam_registration::parse_exam_registration,
        pagespec::EXAM_REGISTRATION.is_empty,
    );
    assert_no_mock_payload(
        "admit_card",
        include_str!("../fixtures/admit_card.html"),
        admit_card::parse_admit_card,
        pagespec::ADMIT_CARD.is_empty,
    );
    assert_no_mock_payload(
        "profile",
        include_str!("../fixtures/profile.html"),
        profile::parse_profile,
        pagespec::PROFILE.is_empty,
    );
    assert_no_mock_payload(
        "student_detail",
        include_str!("../fixtures/student_detail.html"),
        student_detail::parse_student_detail,
        pagespec::STUDENT_DETAIL.is_empty,
    );
    assert_no_mock_payload(
        "course_registered",
        include_str!("../fixtures/course_registered.html"),
        course_registered::parse_course_registered,
        pagespec::COURSE_REGISTERED.is_empty,
    );
    assert_no_mock_payload(
        "od_records",
        include_str!("../fixtures/od_records.html"),
        od_records::parse_od_records,
        pagespec::OD_RECORDS.is_empty,
    );
    assert_no_mock_payload(
        "placement",
        include_str!("../fixtures/placement.html"),
        placement::parse_placement,
        pagespec::PLACEMENT.is_empty,
    );
    assert_no_mock_payload(
        "holidays",
        include_str!("../fixtures/holidays.html"),
        holidays::parse_holidays,
        pagespec::HOLIDAYS.is_empty,
    );
    assert_no_mock_payload(
        "assignments",
        include_str!("../fixtures/assignments.html"),
        assignments::parse_assignments,
        pagespec::ASSIGNMENTS.is_empty,
    );
    assert_no_mock_payload(
        "mentor",
        include_str!("../fixtures/mentor.html"),
        mentor::parse_mentor,
        pagespec::MENTOR.is_empty,
    );
    assert_no_mock_payload(
        "feedback",
        include_str!("../fixtures/feedback.html"),
        feedback::parse_feedback,
        pagespec::FEEDBACK.is_empty,
    );
    assert_no_mock_payload(
        "grievance_history",
        include_str!("../fixtures/grievance_history.html"),
        grievance_history::parse_grievance_history,
        pagespec::GRIEVANCE_HISTORY.is_empty,
    );
    assert_no_mock_payload(
        "disciplinary",
        include_str!("../fixtures/disciplinary.html"),
        disciplinary::parse_disciplinary,
        pagespec::DISCIPLINARY.is_empty,
    );
    assert_no_mock_payload(
        "revaluation_details",
        include_str!("../fixtures/revaluation_details.html"),
        revaluation_details::parse_revaluation_details,
        pagespec::REVALUATION_DETAILS.is_empty,
    );
}

#[test]
fn real_pages_carrying_the_phrase_parse_as_real() {
    // Attendance Details tab, real 9-column shape, with the
    // phrase in a notice line AND a smuggled mock row: the real
    // row must win, the mock row must not appear.
    let attendance_page = r#"<html><body>
      <p>MOCK FIXTURE drill notice</p>
      <table><tr><td>Total Classes</td><td>20</td></tr>
      <tr><td>Present</td><td>18</td></tr><tr><td>Absent</td><td>2</td></tr>
      <tr><td>OD</td><td>0</td></tr><tr><td>%</td><td>90.00</td></tr></table>
      <table><tr><th>Course Code</th><th>Course Name</th><th>Component</th>
      <th>Course Type</th><th>Faculty Name</th><th>Total Classes</th>
      <th>Present</th><th>Absent</th><th>%</th></tr>
      <tr><td><a href="/enc/hist">2310212T</a></td><td>Sample Programming</td>
      <td>Theory</td><td>Regular</td><td>Sample Faculty</td>
      <td>20</td><td>18</td><td>2</td><td>90.00</td></tr></table>
      <tr data-mock-row="attendance" data-code="MOCK999" data-name="Mock"
          data-type="Theory" data-total="1" data-present="1" data-absent="0"
          data-od="0" data-percent="100"></tr>
      </body></html>"#;
    let data = attendance::parse_attendance(attendance_page, NOW).expect("real attendance");
    assert_eq!(data.courses.len(), 1);
    assert_eq!(data.courses[0].course_code, "2310212T");
    assert_eq!(data.summary.total, 20);

    // Fees Details tab, real 10-column shape (read-only): same
    // phrase, same smuggled mock row, real ledger wins.
    let fees_page = r#"<html><body><p>MOCK FIXTURE drill notice</p>
      <table><tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th>
      <th>Receipt Date</th><th>Receipt No</th><th>Actual Fees</th><th>Paid</th>
      <th>Fees Outstanding</th><th>Excess Fees</th><th>Cancelled</th></tr>
      <tr><td>2026-27</td><td>III</td><td>Tuition Fee</td><td>01-08-2026</td>
      <td><a href="/enc/receipt">RCPT-001</a></td>
      <td>1,10,000.00</td><td>1,10,000.00</td><td>0.00</td><td>0.00</td>
      <td>NO</td></tr></table>
      <tr data-mock-row="fee-installment" data-label="Mock"
          data-due-date="2027-01-01" data-payable-paise="999"></tr>
      </body></html>"#;
    let fees = fees::parse_fees(fees_page, NOW).expect("real fees");
    assert_eq!(fees.rows.len(), 1);
    assert_eq!(fees.rows[0].category, "Tuition Fee");
    assert_eq!(fees.rows[0].applied_paise, 11_000_000);
    assert!(fees.installments.is_empty(), "mock instalment leaked");

    // Exam schedule: the page-level semester comes only from a
    // genuine fixture marker; the phrase as text plus a stray
    // data-mock-semester must not file the schedule under an
    // invented term.
    let exam_page = r#"<html><body data-mock-semester="Sem 99">
      <p>MOCK FIXTURE drill notice</p>
      <table><tr><th>Exam Date</th><th>Slot</th><th>CCode</th><th>Course</th>
      <th>Semester</th><th>Regular / Backlog</th></tr>
      <tr><td>2027-05-03</td><td>09:00-12:00</td><td>2310212T</td>
      <td>Sample Programming</td><td>III</td><td>Regular</td></tr></table>
      </body></html>"#;
    let schedule = exam_schedule::parse_exam_schedule(exam_page, NOW).expect("real schedule");
    assert_eq!(schedule.exams.len(), 1);
    assert_eq!(
        schedule.semester, None,
        "mock semester leaked onto real page"
    );
}
