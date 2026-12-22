//! Fixture parse tests. Fixtures are MOCK (invented values, labelled in
//! each file) in an invented `data-*` extraction format — NOT the real
//! ERP HTML. Where the 22 Dec 2026 real check
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) contradicts a mock shape
//! (results, admit card, mentor, fees), the mock test pins only the
//! fallback contract; the real shape is pinned in the parser_* tests.

use erp_proto::error::ErpError;
use erp_proto::pagespec::{
    self, DASHBOARD_WIDGETS, MENU_SECTIONS, Query, REAL_MENU_STRUCTURE,
    STUDENT_COMPLETE_DETAIL_TABS,
};
use erp_proto::parsers::{
    admit_card, assignments, attendance, attendance_history, course_registered, dashboard,
    disciplinary, exam_registration, exam_schedule, feedback, fees, grievance_history, holidays,
    hostel_fees, internal_marks, internal_marks_detail, marks_details, mentor, notices, od_records,
    placement, profile, results, revaluation_details, student_detail, timetable,
};
use erp_proto::types::{
    ATTENDANCE_THRESHOLD_PERCENT, AttendanceStatus, CourseType, ExamRegistrationKind, FeeKind,
    Weekday,
};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock

#[test]
fn dashboard_fixture_parses_every_widget() {
    let data = dashboard::parse_dashboard(include_str!("../fixtures/dashboard.html"), NOW)
        .expect("mock dashboard parses");
    assert_eq!(data.institute.len(), 2);
    assert_eq!(data.attendance_overall_percent, Some(81.11));
    assert_eq!(data.assignments_count, Some(3));
    assert_eq!(data.announcements.len(), 1);
    assert_eq!(data.notifications.len(), 1);
    assert_eq!(data.today_timetable.len(), 2);
    assert_eq!(data.today_timetable[0].course_code, "MOCK301");
    assert_eq!(data.class_timetable.len(), 2);
    assert_eq!(data.class_timetable[1].weekday, Weekday::Sat);
    assert_eq!(data.class_timetable[1].start_min, None); // named slot
    assert_eq!(data.attendance_by_subject.len(), 2);
    assert_eq!(data.attendance_by_subject[0].lectures_present, 34);
    assert_eq!(data.attendance_by_subject[0].lectures_total, 40);
    assert_eq!(data.exam_timetable.len(), 1);
    assert_eq!(data.placement.len(), 1);
    assert_eq!(
        data.placement[0].degree_branch.as_deref(),
        Some("B.Tech & Mock Branch")
    );
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.notices.len(), 1);
    assert_eq!(
        data.notices[0]
            .attachment
            .as_ref()
            .and_then(|a| a.label.as_deref()),
        Some("View Attachment")
    );
    assert!(!data.is_empty());
    assert!(!pagespec::DASHBOARD.is_empty(&data));
}

#[test]
fn attendance_fixture_parses_verified_columns() {
    let data = attendance::parse_attendance(include_str!("../fixtures/attendance.html"), NOW)
        .expect("mock attendance parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.summary.total, 90);
    assert_eq!(data.summary.present, 73);
    assert_eq!(data.summary.absent, 16);
    assert_eq!(data.summary.od, 1);
    assert_eq!(data.summary.percent, Some(81.11));
    assert_eq!(data.courses.len(), 3);
    let first = &data.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.course_type, CourseType::Theory);
    assert_eq!(first.classes_total, 40);
    assert_eq!(first.classes_absent, 5);
    assert_eq!(first.classes_od, Some(1));
    assert_eq!(first.percent(), Some(85.0)); // ERP-printed value wins
    assert_eq!(first.skippable(ATTENDANCE_THRESHOLD_PERCENT), 5);
    assert!(first.history.is_empty()); // popup grain, not this table
    let lab = &data.courses[2];
    assert_eq!(lab.course_type, CourseType::Lab);
    assert_eq!(lab.erp_percent, None);
    assert_eq!(lab.percent(), Some(100.0)); // computed fallback
    assert!(!pagespec::ATTENDANCE.is_empty(&data));
}

#[test]
fn attendance_history_popup_parses_present_absent_od() {
    let data = attendance_history::parse_attendance_history(
        include_str!("../fixtures/attendance_history.html"),
        NOW,
    )
    .expect("mock attendance history parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.entries.len(), 3);
    assert_eq!(data.entries[0].status, AttendanceStatus::Present);
    assert_eq!(data.entries[1].status, AttendanceStatus::Absent);
    assert_eq!(data.entries[2].status, AttendanceStatus::Od);
    assert_eq!(data.entries[2].label.as_deref(), Some("OD"));
    assert_eq!(data.entries[0].slot.as_deref(), Some("09:00-10:00"));
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Theory"));
}

#[test]
fn timetable_is_slot_and_code_only() {
    let data = timetable::parse_timetable(include_str!("../fixtures/timetable.html"), NOW)
        .expect("mock timetable parses");
    assert_eq!(data.slots.len(), 4);
    assert_eq!(data.slots[0].weekday, Weekday::Mon);
    assert_eq!(data.slots[0].slot_label, "09:00-10:00");
    assert_eq!(data.slots[0].start_min, Some(9 * 60));
    assert_eq!(data.slots[0].end_min, Some(10 * 60));
    assert_eq!(data.slots[1].weekday, Weekday::Mon); // "Monday" also parses
    // Recon-verified absent from the ERP grid: always None, never guessed.
    for slot in &data.slots {
        assert_eq!(slot.course_name, None);
        assert_eq!(slot.faculty, None);
        assert_eq!(slot.room, None);
    }
    assert_eq!(data.slots[3].weekday, Weekday::Sat);
    assert_eq!(data.slots[3].start_min, None); // named slot "Slot 1"
}

#[test]
fn internal_marks_course_table_and_component_popup() {
    let data =
        internal_marks::parse_internal_marks(include_str!("../fixtures/internal_marks.html"), NOW)
            .expect("mock internal marks parse");
    assert_eq!(data.courses.len(), 3);
    assert!(data.courses[0].components.is_empty()); // popup grain

    let detail = internal_marks_detail::parse_internal_marks_detail(
        include_str!("../fixtures/internal_marks_detail.html"),
        NOW,
    )
    .expect("mock internal marks detail parses");
    assert_eq!(detail.course_code, "2301301T");
    assert_eq!(detail.components.len(), 3);
    assert_eq!(detail.components[0].assessment_type, "Mock Assessment 1");
    assert_eq!(detail.components[0].obtained, Some(8.0));
    assert_eq!(detail.components[0].max, Some(10.0));
    // Not posted yet: obtained stays None, never 0; printed Max only.
    assert_eq!(detail.components[1].obtained, None);
    assert_eq!(detail.components[1].max, Some(10.0));
    assert_eq!(detail.components[2].obtained, Some(15.5));
}

#[test]
fn marks_details_and_results_empty_states_parse() {
    // Mock empty states only. Real Result Details (22 Dec 2026) prints
    // one row per semester with SGPA/CGPA columns (values personal, not
    // recorded); this mock fixture asserts no invented values.
    let marks =
        marks_details::parse_marks_details(include_str!("../fixtures/marks_details.html"), NOW)
            .expect("empty marks details parse");
    assert!(marks.rows.is_empty());
    assert!(pagespec::MARKS_DETAILS.is_empty(&marks));

    let result = results::parse_results(include_str!("../fixtures/results.html"), NOW)
        .expect("empty results parse");
    assert!(result.courses.is_empty());
    assert_eq!(result.sgpa, None);
    assert_eq!(result.cgpa, None);
    assert!(pagespec::RESULTS.is_empty(&result));
}

#[test]
fn fees_fixture_parses_exact_columns_in_paise() {
    let data =
        fees::parse_fees(include_str!("../fixtures/fees.html"), NOW).expect("mock fees parse");
    assert_eq!(data.kind, FeeKind::Academic);
    assert_eq!(data.rows.len(), 2);
    let row = &data.rows[0];
    assert_eq!(row.year, "2026-27");
    assert_eq!(row.semester.as_deref(), Some("Sem 5"));
    assert_eq!(row.category, "Mock Tuition Fee");
    assert_eq!(row.applied_paise, 11_000_000);
    assert_eq!(row.paid_paise, 5_500_000);
    assert_eq!(row.excess_paise, 0);
    assert_eq!(row.outstanding_paise, 5_500_000);
    assert_eq!(data.rows[1].excess_paise, 0);
    assert_eq!(data.rows[1].outstanding_paise, 500_000);
    // Derived sum of the printed Outstanding column (no ERP summary).
    assert_eq!(data.outstanding_paise(), 6_000_000);
    assert!(!data.is_cleared());
    assert_eq!(data.installments.len(), 2);
    assert_eq!(data.installments[0].due_date.as_deref(), Some("2027-01-15"));
    assert_eq!(data.installments[0].fine_paise, Some(0));
    assert_eq!(data.installments[0].payable_paise, Some(3_000_000));
    assert_eq!(data.installments[1].fine_paise, Some(50_000));
    assert_eq!(data.next_due_date(), Some("2027-01-15"));
}

#[test]
fn hostel_fees_are_a_separate_ledger() {
    let data = hostel_fees::parse_hostel_fees(include_str!("../fixtures/hostel_fees.html"), NOW)
        .expect("mock hostel fees parse");
    assert_eq!(data.kind, FeeKind::Hostel);
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].category, "Mock Hostel Fee");
    assert!(data.is_cleared());
}

#[test]
fn notices_carry_view_attachment() {
    let data = notices::parse_notices(include_str!("../fixtures/notices.html"), NOW)
        .expect("mock notices parse");
    assert_eq!(data.notices.len(), 2);
    assert_eq!(data.notices[0].id.as_deref(), Some("mock-n1"));
    let attachment = data.notices[0].attachment.as_ref().expect("attachment");
    assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
    // Attachment URLs are never stored, public-looking or not: only
    // the label survives, the host re-discovers the target live.
    assert_eq!(attachment.url, None);
    assert_eq!(data.notices[1].attachment, None);
    assert_eq!(data.notices[1].id, None);
}

#[test]
fn exam_schedule_parses_verified_columns() {
    let data =
        exam_schedule::parse_exam_schedule(include_str!("../fixtures/exam_schedule.html"), NOW)
            .expect("mock exam schedule parses");
    assert_eq!(data.exams.len(), 2);
    assert_eq!(data.exams[0].date, "2027-05-03");
    assert_eq!(data.exams[0].slot_label, "10:00-13:00");
    assert_eq!(data.exams[0].start_min, Some(10 * 60));
    assert_eq!(
        data.exams[0].course_name.as_deref(),
        Some("Mock Data Structures")
    );
    assert_eq!(
        data.exams[0].registration_kind,
        ExamRegistrationKind::Regular
    );
    assert_eq!(
        data.exams[1].registration_kind,
        ExamRegistrationKind::Backlog
    );
    assert_eq!(data.exams[1].start_min, None); // named slot
}

#[test]
fn exam_registration_grid_status() {
    let data = exam_registration::parse_exam_registration(
        include_str!("../fixtures/exam_registration.html"),
        NOW,
    )
    .expect("mock exam registration parses");
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].status.as_deref(), Some("REGISTERED"));
    assert!(data.rows[0].is_registered());
    assert!(data.rows.iter().all(|r| r.is_registered()));
    assert_eq!(data.rows[0].extra.len(), 1);
}

#[test]
fn admit_card_empty_now_and_seat_no_when_issued() {
    // Mock empty state only. The real ADMIT CARD page (22 Dec 2026) has
    // no Seat No column and two downloadable rows; see
    // parser_admit_card.rs for the real shape.
    let data = admit_card::parse_admit_card(include_str!("../fixtures/admit_card.html"), NOW)
        .expect("empty admit card parses");
    assert!(data.rows.is_empty());
    assert!(!data.download_available);
    assert!(pagespec::ADMIT_CARD.is_empty(&data));

    // Invented issued-card row: Seat No is typed, the rest generic.
    let issued = admit_card::parse_admit_card(
        "<!-- MOCK FIXTURE --><html><body data-mock-download-available=\"true\">\
         <tr data-mock-row=\"admit-card-row\" data-code=\"MOCK301\" \
         data-course=\"Mock Data Structures\" data-seat-no=\"M-42\"></tr></body></html>",
        NOW,
    )
    .expect("issued admit card parses");
    assert!(issued.download_available);
    assert_eq!(issued.rows[0].seat_no.as_deref(), Some("M-42"));
    assert!(!pagespec::ADMIT_CARD.is_empty(&issued));
}

#[test]
fn profile_and_student_detail_parse() {
    let data = profile::parse_profile(include_str!("../fixtures/profile.html"), NOW)
        .expect("mock profile parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.phone, None);
    assert_eq!(data.extra.len(), 2);

    let detail =
        student_detail::parse_student_detail(include_str!("../fixtures/student_detail.html"), NOW)
            .expect("mock student detail parses");
    assert_eq!(detail.sections.len(), 4);
    let titles: Vec<&str> = detail.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education",
        ]
    );
    assert_eq!(detail.sections[0].get("PRN"), Some("MOCK0000001"));
}

#[test]
fn course_registered_flags_and_slip() {
    let data = course_registered::parse_course_registered(
        include_str!("../fixtures/course_registered.html"),
        NOW,
    )
    .expect("mock course registered parses");
    assert_eq!(data.courses.len(), 5);
    assert!(data.registration_slip_available);
    assert_eq!(data.courses[0].credits, Some(4.0));
    assert_eq!(data.courses[0].course_type, Some(CourseType::Theory));
    assert_eq!(data.courses[1].course_type, Some(CourseType::Lab));
    assert!(data.courses[2].is_honor);
    assert!(data.courses[3].is_backlog);
    assert!(data.courses[4].is_audit);
    assert!(!data.courses[0].is_backlog);
}

#[test]
fn od_records_carry_status() {
    let data = od_records::parse_od_records(include_str!("../fixtures/od_records.html"), NOW)
        .expect("mock OD records parse");
    assert_eq!(data.records.len(), 2);
    assert_eq!(data.records[0].status.as_deref(), Some("Approved"));
    assert_eq!(data.records[1].status.as_deref(), Some("Pending"));
    assert_eq!(data.records[0].from_date.as_deref(), Some("2026-12-05"));
    assert_eq!(data.records[0].extra.len(), 1);
}

#[test]
fn placement_holidays_assignments_parse() {
    let placement = placement::parse_placement(include_str!("../fixtures/placement.html"), NOW)
        .expect("mock placement parses");
    assert_eq!(placement.drives.len(), 2);
    assert_eq!(placement.drives[0].company, "MockSoft Systems");
    assert_eq!(placement.drives[0].salary.as_deref(), Some("Mock 6 LPA"));
    assert_eq!(
        placement.drives[0].eligibility.as_deref(),
        Some("Mock 7.0 CGPA")
    );
    assert_eq!(
        placement.drives[0].degree_branch.as_deref(),
        Some("B.Tech & Mock Branch")
    );

    let holidays = holidays::parse_holidays(include_str!("../fixtures/holidays.html"), NOW)
        .expect("mock holidays parse");
    assert_eq!(holidays.holidays.len(), 2);
    assert_eq!(holidays.holidays[0].date, "2026-12-25");
    assert_eq!(holidays.holidays[0].day.as_deref(), Some("Friday"));

    let assignments =
        assignments::parse_assignments(include_str!("../fixtures/assignments.html"), NOW)
            .expect("mock assignments parse");
    assert_eq!(assignments.count, Some(3)); // count only; detail unverified
    assert!(!pagespec::ASSIGNMENTS.is_empty(&assignments));
}

#[test]
fn generic_tabs_parse_without_invented_columns() {
    // Mock only: the real Mentor-Mentee tab (22 Dec 2026) is empty with
    // no data table and no mentor name printed.
    let mentor = mentor::parse_mentor(include_str!("../fixtures/mentor.html"), NOW)
        .expect("mock mentor parses");
    assert_eq!(mentor.mentor_name.as_deref(), Some("Prof. Mock Mentor"));
    assert_eq!(mentor.sections.len(), 1);

    let feedback = feedback::parse_feedback(include_str!("../fixtures/feedback.html"), NOW)
        .expect("mock feedback parses");
    assert_eq!(feedback.rows.len(), 2);
    assert_eq!(feedback.rows[0].status.as_deref(), Some("Submitted"));
    assert_eq!(feedback.rows[1].status.as_deref(), Some("Pending"));

    let grievance = grievance_history::parse_grievance_history(
        include_str!("../fixtures/grievance_history.html"),
        NOW,
    )
    .expect("mock grievance history parses");
    assert_eq!(grievance.history.len(), 1);
    assert_eq!(grievance.history[0].status.as_deref(), Some("Resolved"));

    let disciplinary =
        disciplinary::parse_disciplinary(include_str!("../fixtures/disciplinary.html"), NOW)
            .expect("empty disciplinary parses");
    assert!(disciplinary.rows.is_empty());

    let revaluation = revaluation_details::parse_revaluation_details(
        include_str!("../fixtures/revaluation_details.html"),
        NOW,
    )
    .expect("mock revaluation details parse");
    assert_eq!(revaluation.rows.len(), 1);
    assert_eq!(revaluation.rows[0].status.as_deref(), Some("In Process"));
}

#[test]
fn unrecognised_layout_is_a_typed_error_never_empty() {
    // Anything without the mock marker — e.g. a real ERP page today — must
    // fail loudly instead of parsing as empty data, even on pages that are
    // legitimately empty in the ERP right now.
    let err = attendance::parse_attendance("<html><body>real page?</body></html>", NOW)
        .expect_err("unknown layout must error");
    assert!(matches!(
        err,
        ErpError::UnrecognisedLayout { ref page, .. } if page == "attendance"
    ));
    let err = results::parse_results("<html><body>real page?</body></html>", NOW)
        .expect_err("unknown layout must error even when results are empty");
    assert!(matches!(
        err,
        ErpError::UnrecognisedLayout { ref page, .. } if page == "results"
    ));
}

#[test]
fn registry_has_22_unique_pages() {
    let names = pagespec::names();
    assert_eq!(
        names,
        vec![
            "dashboard",
            "attendance",
            "attendance_history",
            "timetable",
            "internal_marks",
            "internal_marks_detail",
            "results",
            "fees",
            "notices",
            "exam_schedule",
            "exam_registration",
            "admit_card",
            "profile",
            "student_detail",
            "course_registered",
            "od_records",
            "placement",
            "holidays",
            "assignments",
            "mentor",
            "feedback",
            "grievance_history",
        ]
    );
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len(), "page names must be unique");
}

#[test]
fn menu_and_tab_labels_are_the_real_vocabulary() {
    // Exact labels/order are the navigation contract (label ->
    // encrypted href discovery); a typo here breaks discovery, so
    // pin the real check (22 Dec 2026) verbatim.
    let paths: Vec<(&str, &str)> = REAL_MENU_STRUCTURE
        .iter()
        .map(|(section, subsection, _)| (*section, *subsection))
        .collect();
    assert_eq!(
        paths,
        vec![
            ("Academic", "Student Related"),
            ("Academic", "FeedBack"),
            ("Academic", "Attendance Management"),
            ("Examination", "Student Related"),
            ("Administration", "Grievance Redressal"),
        ]
    );
    // Academic > Student Related: all 20 items, exact order,
    // payment items in their real positions.
    assert_eq!(
        REAL_MENU_STRUCTURE[0].2,
        [
            "Online Payment",
            "Payment History",
            "My Time Table",
            "Student Complete Detail",
            "Apply for Bonafide Certificate",
            "Apply for Exam Fees",
            "Assignment Upload",
            "Student Elective Registration",
            "Student Attendance Details",
            "Document Upload",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Student Course Registration",
            "Student Course Feedback",
            "Apply for Branch Change",
            "Assignment Marks",
            "Course Pre-Requisite",
            "Exam Time Table",
            "Syllabus Coverage Status",
            "Hostel Leave Apply",
        ]
        .as_slice()
    );
    assert_eq!(REAL_MENU_STRUCTURE[0].2.len(), 20);
    assert_eq!(REAL_MENU_STRUCTURE[1].2, ["Feedback Submission"].as_slice());
    assert_eq!(REAL_MENU_STRUCTURE[2].2, ["OD Apply by Student"].as_slice());
    assert_eq!(
        REAL_MENU_STRUCTURE[3].2,
        [
            "EXAM REGISTRATION",
            "ADMIT CARD",
            "Download Grade Card",
            "Improvement Exam Registration",
            "Student Exam TimeTable",
        ]
        .as_slice()
    );
    assert_eq!(REAL_MENU_STRUCTURE[4].2, ["Transaction"].as_slice());
    // Navigable vocabulary = real structure minus the excluded
    // payment items, order preserved (17 of the 20 Student Related
    // items; every other subsection unchanged).
    assert_eq!(MENU_SECTIONS.len(), REAL_MENU_STRUCTURE.len());
    for ((section, subsection, items), (real_section, real_subsection, real_items)) in
        MENU_SECTIONS.iter().zip(REAL_MENU_STRUCTURE.iter())
    {
        assert_eq!((section, subsection), (real_section, real_subsection));
        let expected: Vec<&str> = real_items
            .iter()
            .copied()
            .filter(|item| !pagespec::is_excluded_menu_label(section, item))
            .collect();
        assert_eq!(*items, expected.as_slice(), "{section} > {subsection}");
    }
    assert_eq!(MENU_SECTIONS[0].2.len(), 17);
    // Explicit navigable list, not derived from the exclusion predicate
    // under test: the 20 real items minus the 3 payment items, in order.
    assert_eq!(
        MENU_SECTIONS[0].2,
        [
            "My Time Table",
            "Student Complete Detail",
            "Apply for Bonafide Certificate",
            "Assignment Upload",
            "Student Elective Registration",
            "Student Attendance Details",
            "Document Upload",
            "Apply for Scholarship",
            "Scholarship Registration",
            "Student Course Registration",
            "Student Course Feedback",
            "Apply for Branch Change",
            "Assignment Marks",
            "Course Pre-Requisite",
            "Exam Time Table",
            "Syllabus Coverage Status",
            "Hostel Leave Apply",
        ]
        .as_slice()
    );
    // Payment items: known-but-excluded (Kunal: no payment in the
    // app), exact real labels in menu order, never navigable.
    assert_eq!(
        pagespec::EXCLUDED_MENU_LABELS,
        [
            ("Academic", "Student Related", "Online Payment"),
            ("Academic", "Student Related", "Payment History"),
            ("Academic", "Student Related", "Apply for Exam Fees"),
        ]
        .as_slice()
    );
    for &(section, subsection, label) in pagespec::EXCLUDED_MENU_LABELS {
        assert!(pagespec::is_excluded_menu_label(section, label));
        let items = MENU_SECTIONS
            .iter()
            .find(|(s, sub, _)| *s == section && *sub == subsection)
            .map(|(_, _, items)| *items)
            .expect("excluded label's path is known");
        assert!(
            !items.contains(&label),
            "excluded label must not be navigable: {label}"
        );
    }
    assert!(!pagespec::is_excluded_menu_label(
        "Academic",
        "Student Complete Detail"
    ));
    // Student Complete Detail tabs: the real 11, exact order.
    assert_eq!(
        STUDENT_COMPLETE_DETAIL_TABS,
        [
            "Personal Details",
            "Parents Details",
            "Fees Details",
            "Course Registered",
            "Attendance Details",
            "Address Details",
            "Result Details",
            "Previous Education",
            "Educational Gap",
            "Internal Marks",
            "Mentor-Mentee",
        ]
        .as_slice()
    );
    // Dashboard widgets in real order (Attendance twice: summary
    // card + subject table). Notices are a widget/modal, no menu.
    assert_eq!(
        DASHBOARD_WIDGETS,
        [
            "Institute Details",
            "Attendance",
            "Assignments",
            "Announcement",
            "Notifications",
            "Today's Time Table",
            "Class Time Table",
            "Attendance",
            "Exam Time Table",
            "Placement Details",
            "Holiday Details",
            "Notice/News",
        ]
        .as_slice()
    );
    // No library/mess/transport/notices menu exists in this ERP.
    for (_, _, items) in MENU_SECTIONS {
        for item in *items {
            let lower = item.to_ascii_lowercase();
            assert!(
                !lower.contains("library")
                    && !lower.contains("mess")
                    && !lower.contains("transport")
                    && !lower.contains("notice"),
                "unexpected menu item: {item}"
            );
        }
    }
}

#[test]
fn nav_specs_point_at_real_labels() {
    // Every menu path / tab / widget a NavSpec names must exist in
    // the real vocabulary, so discovery can never chase a label the
    // ERP lacks (the invented Student Information / Student Info /
    // Marks Details routes are gone or flagged disabled).
    struct Check;
    impl pagespec::Visit for Check {
        fn page<T: serde::Serialize + serde::de::DeserializeOwned + Send + 'static>(
            &mut self,
            spec: &'static pagespec::PageSpec<T>,
        ) {
            if let Some(label) = spec.nav.menu_label {
                let section = spec.nav.menu_section.expect("menu label has section");
                let subsection = spec
                    .nav
                    .menu_subsection
                    .expect("menu label has subsection (full real path)");
                assert!(
                    !pagespec::is_excluded_menu_label(section, label),
                    "{}: must never navigate to excluded label {label}",
                    spec.name
                );
                let items = MENU_SECTIONS
                    .iter()
                    .find(|(s, sub, _)| *s == section && *sub == subsection)
                    .map(|(_, _, items)| *items)
                    .unwrap_or_else(|| {
                        panic!("{}: unknown menu path {section} > {subsection}", spec.name)
                    });
                assert!(
                    items.contains(&label),
                    "{}: unknown menu label {section} > {subsection} > {label}",
                    spec.name
                );
            }
            if let Some(tab) = spec.nav.tab_label {
                assert!(
                    STUDENT_COMPLETE_DETAIL_TABS.contains(&tab),
                    "{}: unknown tab {tab}",
                    spec.name
                );
                // Tab pages ride the Student Complete Detail menu item.
                assert_eq!(spec.nav.menu_section, Some("Academic"), "{}", spec.name);
                assert_eq!(
                    spec.nav.menu_subsection,
                    Some("Student Related"),
                    "{}",
                    spec.name
                );
                assert_eq!(
                    spec.nav.menu_label,
                    Some("Student Complete Detail"),
                    "{}",
                    spec.name
                );
            }
            if let Some(widget) = spec.nav.dashboard_widget {
                assert!(
                    widget == "Dashboard" || DASHBOARD_WIDGETS.contains(&widget),
                    "{}: unknown dashboard widget {widget}",
                    spec.name
                );
            }
            // Exactly one primary route per active page.
            let routes = [
                spec.nav.menu_label.is_some() && spec.nav.tab_label.is_none(),
                spec.nav.tab_label.is_some(),
                spec.nav.dashboard_widget.is_some(),
                spec.nav.popup_of.is_some(),
            ]
            .iter()
            .filter(|r| **r)
            .count();
            assert_eq!(routes, 1, "{}: exactly one nav route", spec.name);
        }
    }
    pagespec::each(&mut Check);
    // Flagged disabled specs: read-only type/parser stay, no route,
    // not in the visited registry, builder refuses — the real
    // menu/tabs have no such page, so nothing is invented.
    for (name, nav) in [
        ("hostel_fees", pagespec::HOSTEL_FEES.nav),
        ("marks_details", pagespec::MARKS_DETAILS.nav),
        ("disciplinary", pagespec::DISCIPLINARY.nav),
        ("revaluation_details", pagespec::REVALUATION_DETAILS.nav),
    ] {
        assert_eq!(nav.menu_section, None, "{name}");
        assert_eq!(nav.menu_subsection, None, "{name}");
        assert_eq!(nav.menu_label, None, "{name}");
        assert_eq!(nav.tab_label, None, "{name}");
        assert_eq!(nav.dashboard_widget, None, "{name}");
        assert_eq!(nav.popup_of, None, "{name}");
        assert!(!pagespec::names().contains(&name), "{name} not visited");
    }
    for build in [
        pagespec::MARKS_DETAILS.build_request,
        pagespec::DISCIPLINARY.build_request,
        pagespec::REVALUATION_DETAILS.build_request,
    ] {
        assert!(matches!(
            build(&Query::NONE),
            Err(ErpError::ConfigurationError(_))
        ));
    }
    // Academic fees route via the read-only Fees Details tab only.
    assert_eq!(pagespec::FEES.nav.tab_label, Some("Fees Details"));
    // Exact real paths for the menu-routed pages.
    assert_eq!(
        (
            pagespec::OD_RECORDS.nav.menu_section,
            pagespec::OD_RECORDS.nav.menu_subsection,
            pagespec::OD_RECORDS.nav.menu_label,
        ),
        (
            Some("Academic"),
            Some("Attendance Management"),
            Some("OD Apply by Student"),
        )
    );
    assert_eq!(
        (
            pagespec::FEEDBACK.nav.menu_section,
            pagespec::FEEDBACK.nav.menu_subsection,
            pagespec::FEEDBACK.nav.menu_label,
        ),
        (
            Some("Academic"),
            Some("FeedBack"),
            Some("Feedback Submission")
        )
    );
    assert_eq!(
        (
            pagespec::ADMIT_CARD.nav.menu_section,
            pagespec::ADMIT_CARD.nav.menu_subsection,
            pagespec::ADMIT_CARD.nav.menu_label,
        ),
        (
            Some("Examination"),
            Some("Student Related"),
            Some("ADMIT CARD"),
        )
    );
    assert_eq!(
        (
            pagespec::GRIEVANCE_HISTORY.nav.menu_section,
            pagespec::GRIEVANCE_HISTORY.nav.menu_subsection,
            pagespec::GRIEVANCE_HISTORY.nav.menu_label,
        ),
        (
            Some("Administration"),
            Some("Grievance Redressal"),
            Some("Transaction"),
        )
    );
    // Notices: dashboard widget only, no menu route.
    assert_eq!(pagespec::NOTICES.nav.menu_label, None);
    assert_eq!(pagespec::NOTICES.nav.dashboard_widget, Some("Notice/News"));
}

#[test]
fn request_builders_refuse_until_mechanics_captured() {
    // No guessed URLs: builders stay ReconPending even though structure
    // and labels are verified — paths are session-encrypted and request
    // mechanics are not captured yet.
    assert_eq!(
        (pagespec::ATTENDANCE.build_request)(&Query::NONE),
        Err(ErpError::ReconPending("attendance".to_string()))
    );
    assert_eq!(
        (pagespec::DASHBOARD.build_request)(&Query::NONE),
        Err(ErpError::ReconPending("dashboard".to_string()))
    );
    // A discovered href alone does not unlock a builder.
    let with_href = Query {
        term: None,
        args: &[],
        discovered_href: Some("/mock-session-encrypted-path"),
    };
    assert_eq!(
        (pagespec::OD_RECORDS.build_request)(&with_href),
        Err(ErpError::ReconPending("od_records".to_string()))
    );
    // Argument validation still runs before the stub (popup pages).
    assert!(matches!(
        (pagespec::ATTENDANCE_HISTORY.build_request)(&Query::NONE),
        Err(ErpError::InvalidArgument(_))
    ));
    let popup_query = Query {
        term: None,
        args: &[("course_code", "MOCK301")],
        discovered_href: None,
    };
    assert_eq!(
        (pagespec::ATTENDANCE_HISTORY.build_request)(&popup_query),
        Err(ErpError::ReconPending("attendance_history".to_string()))
    );
    assert!(matches!(
        (pagespec::INTERNAL_MARKS_DETAIL.build_request)(&Query::NONE),
        Err(ErpError::InvalidArgument(_))
    ));
}

#[test]
fn cache_json_round_trips() {
    // The cache stores parsed JSON; it must read back identically.
    let data = dashboard::parse_dashboard(include_str!("../fixtures/dashboard.html"), NOW)
        .expect("mock dashboard parses");
    let json = serde_json::to_string(&data).expect("serializes");
    let back: erp_proto::types::DashboardData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);

    let fees =
        fees::parse_fees(include_str!("../fixtures/fees.html"), NOW).expect("mock fees parse");
    let json = serde_json::to_string(&fees).expect("serializes");
    let back: erp_proto::types::FeeStatus = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, fees);
}
