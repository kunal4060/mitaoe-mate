//! Phase G data-layer hardening contracts for the recon-verified
//! parsers: attendance (overall/per-subject/date-wise), timetable
//! (Mon–Sat, course-code only), internal marks
//! (Assessment/Obtained/Max), fees (read-only display columns only —
//! payment is permanently out), notices, exam timetable and holidays.
//!
//! Fixtures are MOCK (invented values encoding the verified columns).
//! These tests pin what malformed, empty and drifted bodies do:
//! a typed [`ErpError::UnrecognisedLayout`] naming the page, or a
//! legitimately empty payload the cache guard can refuse to store
//! over good data — never a panic, never silent wrong data, and
//! never a parsed payment field or action.

use erp_proto::error::ErpError;
use erp_proto::parsers::{
    attendance, attendance_history, exam_schedule, fees, holidays, internal_marks,
    internal_marks_detail, notices, timetable,
};
use erp_proto::types::{AttendanceStatus, ExamRegistrationKind};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>, page: &str) {
    match result {
        Err(ErpError::UnrecognisedLayout { page: got, detail }) => {
            assert_eq!(got, page, "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout for {page}, got {other:?}"),
    }
}

#[test]
fn marker_only_body_is_empty_or_typed_error_per_page() {
    // Pages whose identity/summary the layout must carry fail loudly
    // on a recognised-but-empty body: zeroed summary boxes or a
    // popup filed under no course are exactly the silent failures
    // the drift guard exists to prevent.
    assert_layout(attendance::parse_attendance(MARKER, NOW), "attendance");
    assert_layout(
        attendance_history::parse_attendance_history(MARKER, NOW),
        "attendance_history",
    );
    assert_layout(
        internal_marks_detail::parse_internal_marks_detail(MARKER, NOW),
        "internal_marks_detail",
    );

    // List pages parse legitimately empty; the cache guard, not the
    // parser, decides whether empty may replace good data.
    assert!(
        timetable::parse_timetable(MARKER, NOW)
            .expect("empty")
            .slots
            .is_empty()
    );
    assert!(
        internal_marks::parse_internal_marks(MARKER, NOW)
            .expect("empty")
            .courses
            .is_empty()
    );
    let fees = fees::parse_fees(MARKER, NOW).expect("empty");
    assert!(fees.rows.is_empty() && fees.installments.is_empty());
    assert!(!fees.is_cleared(), "no rows is unknown, never cleared");
    assert!(
        notices::parse_notices(MARKER, NOW)
            .expect("empty")
            .notices
            .is_empty()
    );
    assert!(
        exam_schedule::parse_exam_schedule(MARKER, NOW)
            .expect("empty")
            .exams
            .is_empty()
    );
    assert!(
        holidays::parse_holidays(MARKER, NOW)
            .expect("empty")
            .holidays
            .is_empty()
    );
}

#[test]
fn non_plain_number_shapes_are_drift_not_values() {
    // Rust's number parsers accept `+40`, `1e2` (= 100) and friends;
    // no ERP column prints those shapes, so they are a drifted
    // column (an id, a signed delta), never a count/percent/mark to
    // store at face value.
    let attendance_page = |total: &str, percent: &str| {
        format!(
            "{MARKER}<body data-mock-summary-total=\"40\" data-mock-summary-present=\"40\" \
             data-mock-summary-absent=\"0\" data-mock-summary-od=\"0\">\
             <tr data-mock-row=\"attendance\" data-code=\"MOCK301\" data-name=\"Mock\" \
             data-type=\"Theory\" data-total=\"{total}\" data-present=\"40\" data-absent=\"0\" \
             data-od=\"0\" data-percent=\"{percent}\"></tr></body>"
        )
    };
    assert!(attendance::parse_attendance(&attendance_page("40", "85.0"), NOW).is_ok());
    assert!(attendance::parse_attendance(&attendance_page("40", ".5"), NOW).is_ok());
    for (total, percent) in [("+40", "85"), ("40", "1e2"), ("40", "+85"), ("40", "NaN")] {
        assert_layout(
            attendance::parse_attendance(&attendance_page(total, percent), NOW),
            "attendance",
        );
    }

    let detail_page = |obtained: &str, max: &str| {
        format!(
            "{MARKER}<body data-mock-course-code=\"MOCK301\">\
             <tr data-mock-row=\"internal-mark-component\" \
             data-assessment-type=\"Mock Assessment 1\" data-obtained=\"{obtained}\" \
             data-max=\"{max}\"></tr></body>"
        )
    };
    assert!(
        internal_marks_detail::parse_internal_marks_detail(&detail_page("8", "10"), NOW).is_ok()
    );
    for (obtained, max) in [("8e0", "10"), ("8", "+10"), ("inf", "10"), ("-1", "10")] {
        assert_layout(
            internal_marks_detail::parse_internal_marks_detail(&detail_page(obtained, max), NOW),
            "internal_marks_detail",
        );
    }

    let fees_page = |total: &str, fine: &str| {
        format!(
            "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
             data-category=\"Mock Tuition Fee\" data-total-paise=\"{total}\" \
             data-paid-paise=\"0\" data-balance-paise=\"0\" data-concession-paise=\"0\" \
             data-refund-paise=\"0\" data-total-due-paise=\"0\"></tr>\
             <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 1\" \
             data-fine-paise=\"{fine}\" data-payable-paise=\"100\"></tr>"
        )
    };
    assert!(fees::parse_fees(&fees_page("11000000", "0"), NOW).is_ok());
    for (total, fine) in [("+11000000", "0"), ("11000000", "+500")] {
        assert_layout(fees::parse_fees(&fees_page(total, fine), NOW), "fees");
    }
}

#[test]
fn course_code_identity_refuses_control_characters() {
    // The course code keys the popup request and the cache path, and
    // the request layer already refuses controls there: a code
    // carrying one is drift, and the error must not echo it.
    let bad = "MOCK\u{7}301";
    let bodies: Vec<(&str, Result<(), ErpError>)> = vec![
        (
            "attendance",
            attendance::parse_attendance(
                &format!(
                    "{MARKER}<body data-mock-summary-total=\"1\" data-mock-summary-present=\"1\" \
                     data-mock-summary-absent=\"0\" data-mock-summary-od=\"0\">\
                     <tr data-mock-row=\"attendance\" data-code=\"{bad}\" data-name=\"Mock\" \
                     data-type=\"Theory\" data-total=\"1\" data-present=\"1\" data-absent=\"0\" \
                     data-od=\"0\"></tr></body>"
                ),
                NOW,
            )
            .map(|_| ()),
        ),
        (
            "attendance_history",
            attendance_history::parse_attendance_history(
                &format!("{MARKER}<body data-mock-course-code=\"{bad}\"></body>"),
                NOW,
            )
            .map(|_| ()),
        ),
        (
            "timetable",
            timetable::parse_timetable(
                &format!(
                    "{MARKER}<tr data-mock-row=\"timetable\" data-day=\"Mon\" \
                     data-slot=\"09:00-10:00\" data-code=\"{bad}\">"
                ),
                NOW,
            )
            .map(|_| ()),
        ),
        (
            "internal_marks",
            internal_marks::parse_internal_marks(
                &format!(
                    "{MARKER}<tr data-mock-row=\"internal-marks-course\" data-code=\"{bad}\">"
                ),
                NOW,
            )
            .map(|_| ()),
        ),
        (
            "internal_marks_detail",
            internal_marks_detail::parse_internal_marks_detail(
                &format!("{MARKER}<body data-mock-course-code=\"{bad}\"></body>"),
                NOW,
            )
            .map(|_| ()),
        ),
        (
            "exam_schedule",
            exam_schedule::parse_exam_schedule(
                &format!(
                    "{MARKER}<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" \
                     data-slot=\"10:00-13:00\" data-code=\"{bad}\" \
                     data-regular-backlog=\"Regular\">"
                ),
                NOW,
            )
            .map(|_| ()),
        ),
    ];
    for (page, outcome) in bodies {
        match outcome {
            Err(ErpError::UnrecognisedLayout { page: got, detail }) => {
                assert_eq!(got, page);
                assert!(
                    !detail.chars().any(char::is_control),
                    "error must not echo the control character: {detail:?}"
                );
            }
            other => panic!("expected UnrecognisedLayout for {page}, got {other:?}"),
        }
    }
}

#[test]
fn attendance_history_status_vocabulary_and_unknown_labels() {
    let page = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\"><table>\
         <tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" data-status=\"PRESENT\"></tr>\
         <tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-02\" data-status=\"absent\"></tr>\
         <tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-03\" data-status=\"OD\"></tr>\
         <tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-04\" data-status=\"On Duty\"></tr>\
         <tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-05\" data-status=\"HOLIDAY\"></tr>\
         </table></body>"
    );
    let data = attendance_history::parse_attendance_history(&page, NOW).expect("popup parses");
    let statuses: Vec<AttendanceStatus> = data.entries.iter().map(|entry| entry.status).collect();
    assert_eq!(
        statuses,
        [
            AttendanceStatus::Present,
            AttendanceStatus::Absent,
            AttendanceStatus::Od,
            AttendanceStatus::Od,
            // An unrecognised printed label is kept verbatim as
            // Other, never guessed into PRESENT/ABSENT/OD.
            AttendanceStatus::Other,
        ]
    );
    assert_eq!(data.entries[4].label.as_deref(), Some("HOLIDAY"));

    // Date and Status are the popup's verified columns: either one
    // vanishing is drift, not an entry with a blank half.
    for row in [
        "<tr data-mock-row=\"attendance-entry\" data-status=\"PRESENT\"></tr>",
        "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\"></tr>",
    ] {
        let page = format!("{MARKER}<body data-mock-course-code=\"MOCK301\">{row}</body>");
        assert_layout(
            attendance_history::parse_attendance_history(&page, NOW),
            "attendance_history",
        );
    }
}

#[test]
fn internal_marks_absent_obtained_is_not_zero() {
    let page = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\"><table>\
         <tr data-mock-row=\"internal-mark-component\" data-assessment-type=\"Mock A1\" \
         data-max=\"10\"></tr>\
         <tr data-mock-row=\"internal-mark-component\" data-assessment-type=\"Mock A2\" \
         data-obtained=\"0\" data-max=\"10\"></tr>\
         <tr data-mock-row=\"internal-mark-component\" data-assessment-type=\"Mock A3\" \
         data-obtained=\"7.5\"></tr>\
         </table></body>"
    );
    let data =
        internal_marks_detail::parse_internal_marks_detail(&page, NOW).expect("popup parses");
    assert_eq!(data.components[0].obtained, None, "not posted yet, never 0");
    assert_eq!(
        data.components[1].obtained,
        Some(0.0),
        "a posted 0 is a real 0"
    );
    assert_eq!(
        data.components[2].max, None,
        "no printed max is unknown, never invented"
    );

    // Assessment Type is the component's identity: missing is drift.
    let page = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">\
         <tr data-mock-row=\"internal-mark-component\" data-obtained=\"8\" data-max=\"10\"></tr></body>"
    );
    assert_layout(
        internal_marks_detail::parse_internal_marks_detail(&page, NOW),
        "internal_marks_detail",
    );
}

#[test]
fn fees_payment_fields_are_never_parsed_or_stored() {
    // Fees are read-only display (Kunal's decision): a drifted or
    // hostile page carrying payment affordances beside the verified
    // columns must not smuggle a gateway, pay URL or pay action into
    // the typed payload or its cached JSON. Display fields still parse.
    let page = format!(
        "{MARKER}<table>\
         <tr data-mock-row=\"fee-row\" data-year=\"2026-27\" data-semester=\"Sem 5\" \
         data-category=\"Mock Tuition Fee\" data-total-paise=\"11000000\" \
         data-paid-paise=\"5500000\" data-balance-paise=\"5500000\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" data-total-due-paise=\"5500000\" \
         data-pay-url=\"https://pay.example.invalid/checkout\" data-gateway=\"mockpay\" \
         data-pay-now=\"true\"></tr>\
         <tr data-mock-row=\"fee-installment\" data-label=\"Mock Installment 2\" \
         data-due-date=\"2027-01-15\" data-fine-paise=\"0\" data-payable-paise=\"3000000\" \
         data-pay-link=\"https://pay.example.invalid/installment\"></tr>\
         </table>"
    );
    let data = fees::parse_fees(&page, NOW).expect("display columns parse");
    assert_eq!(data.rows[0].balance_paise, 5_500_000);
    assert_eq!(data.installments[0].payable_paise, Some(3_000_000));
    let json = serde_json::to_string(&data).expect("cache JSON");
    for forbidden in [
        "pay.example",
        "checkout",
        "gateway",
        "mockpay",
        "pay-now",
        "pay-link",
    ] {
        assert!(
            !json.contains(forbidden),
            "payment field leaked into cache JSON: {forbidden}"
        );
    }

    // Year is a verified required column; Semester is optional.
    let page = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-category=\"Mock Tuition Fee\" \
         data-total-paise=\"100\" data-paid-paise=\"0\" data-balance-paise=\"100\" \
         data-concession-paise=\"0\" data-refund-paise=\"0\" data-total-due-paise=\"100\"></tr>"
    );
    assert_layout(fees::parse_fees(&page, NOW), "fees");
    let page = format!(
        "{MARKER}<tr data-mock-row=\"fee-row\" data-year=\"2026-27\" \
         data-category=\"Mock Tuition Fee\" data-total-paise=\"100\" data-paid-paise=\"0\" \
         data-balance-paise=\"100\" data-concession-paise=\"0\" data-refund-paise=\"0\" \
         data-total-due-paise=\"100\"></tr>"
    );
    let data = fees::parse_fees(&page, NOW).expect("semester is optional");
    assert_eq!(data.rows[0].semester, None);
}

#[test]
fn timetable_is_code_only_and_slot_minutes_are_derived_strictly() {
    // Faculty/room/name are absent from the ERP grid: even if a
    // drifted row carries lookalike attributes, the parser must not
    // invent them into the typed slot.
    let page = format!(
        "{MARKER}<tr data-mock-row=\"timetable\" data-day=\"Mon\" data-slot=\"9:00-10:00\" \
         data-code=\"MOCK301\" data-name=\"Mock Data Structures\" data-faculty=\"Mock Faculty\" \
         data-room=\"CB-101\">"
    );
    let data = timetable::parse_timetable(&page, NOW).expect("slot parses");
    assert_eq!(data.slots[0].course_code, "MOCK301");
    assert_eq!(data.slots[0].course_name, None);
    assert_eq!(data.slots[0].faculty, None);
    assert_eq!(data.slots[0].room, None);
    assert_eq!(
        (data.slots[0].start_min, data.slots[0].end_min),
        (Some(540), Some(600))
    );

    // A slot label that is not a plain time range keeps its verbatim
    // label and derives no minutes (`+9` is not a printed hour).
    let page = format!(
        "{MARKER}<tr data-mock-row=\"timetable\" data-day=\"Tue\" data-slot=\"+9:00-10:00\" \
         data-code=\"MOCK301\">"
    );
    let data = timetable::parse_timetable(&page, NOW).expect("label kept verbatim");
    assert_eq!(data.slots[0].slot_label, "+9:00-10:00");
    assert_eq!(
        (data.slots[0].start_min, data.slots[0].end_min),
        (None, None)
    );
}

#[test]
fn exam_and_holiday_required_columns_fail_loudly() {
    // Date/Slot/CCode/Regular-Backlog are the exam grid's verified
    // columns; Course and Semester ride along optionally.
    for row in [
        "<tr data-mock-row=\"exam\" data-slot=\"10:00-13:00\" data-code=\"MOCK301\" data-regular-backlog=\"Regular\">",
        "<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-code=\"MOCK301\" data-regular-backlog=\"Regular\">",
        "<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"10:00-13:00\" data-regular-backlog=\"Regular\">",
    ] {
        assert_layout(
            exam_schedule::parse_exam_schedule(&format!("{MARKER}{row}"), NOW),
            "exam_schedule",
        );
    }
    let page = format!(
        "{MARKER}<tr data-mock-row=\"exam\" data-date=\"2027-05-03\" data-slot=\"10:00-13:00\" \
         data-code=\"MOCK301\" data-regular-backlog=\"Backlog\">"
    );
    let data = exam_schedule::parse_exam_schedule(&page, NOW).expect("exam parses");
    assert_eq!(
        data.exams[0].registration_kind,
        ExamRegistrationKind::Backlog
    );
    assert_eq!(data.exams[0].course_name, None);
    assert_eq!(data.exams[0].semester, None);

    // Holiday title and date are required; the weekday label is not.
    for row in [
        "<li data-mock-row=\"holiday\" data-date=\"2026-12-25\">",
        "<li data-mock-row=\"holiday\" data-title=\"Mock Winter Holiday\">",
    ] {
        assert_layout(
            holidays::parse_holidays(&format!("{MARKER}{row}"), NOW),
            "holidays",
        );
    }
    let page = format!(
        "{MARKER}<li data-mock-row=\"holiday\" data-title=\"Mock Winter Holiday\" \
         data-date=\"2026-12-25\">"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holiday parses");
    assert_eq!(data.holidays[0].day, None);
}

#[test]
fn notice_optionals_stay_absent_and_attachment_label_survives() {
    let page = format!("{MARKER}<li data-mock-row=\"notice\" data-title=\"Mock: campus event\">");
    let data = notices::parse_notices(&page, NOW).expect("bare notice parses");
    let notice = &data.notices[0];
    assert_eq!(notice.id, None);
    assert_eq!(notice.date, None);
    assert_eq!(notice.body, None);
    assert!(notice.attachment.is_none());

    // A "View Attachment" label with no retainable URL keeps the
    // label (the host re-discovers the target through the session);
    // it never becomes a stored session href.
    let page = format!(
        "{MARKER}<li data-mock-row=\"notice\" data-title=\"Mock: exam form\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://mitaoe.mastersofterp.in/session-encrypted-path\">"
    );
    let data = notices::parse_notices(&page, NOW).expect("notice parses");
    let attachment = data.notices[0].attachment.as_ref().expect("label kept");
    assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
    assert_eq!(attachment.url, None, "session href must not persist");
}
