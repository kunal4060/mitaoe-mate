//! Dashboard parser contract tests (mock extraction; recon-verified
//! widgets per docs/ERP-DATA-LAYER.md): every widget in one payload,
//! absent optional = `None` (never invented), empty-but-recognised
//! page distinct from unrecognised layout, Sunday row = drift,
//! notice-widget session hrefs never retained for caching.

use erp_proto::parsers::dashboard::parse_dashboard;
use erp_proto::types::Weekday;

const NOW: u64 = 1_767_225_600;
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(body: &str) -> String {
    format!("{MARKER}{body}")
}

#[test]
fn empty_recognised_page_is_empty_not_failure() {
    // Marker present, no widget data: a valid empty parse the cache
    // guard can judge, NOT a layout error.
    let data = parse_dashboard(&page("<body></body>"), NOW).expect("empty dashboard parses");
    assert!(data.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
    // Absent optional widgets are None / empty, never invented zeros.
    assert_eq!(data.attendance_overall_percent, None);
    assert_eq!(data.assignments_count, None);
    assert!(data.institute.is_empty());
    assert!(data.announcements.is_empty());
    assert!(data.notifications.is_empty());
    assert!(data.today_timetable.is_empty());
    assert!(data.class_timetable.is_empty());
    assert!(data.attendance_by_subject.is_empty());
    assert!(data.exam_timetable.is_empty());
    assert!(data.placement.is_empty());
    assert!(data.holidays.is_empty());
    assert!(data.notices.is_empty());
}

#[test]
fn unrecognised_layout_is_failure_not_empty() {
    // No mock marker = drifted/real layout: loud error, never an
    // empty DashboardData that could overwrite a good cache.
    assert!(parse_dashboard("<body>dashboard</body>", NOW).is_err());
    assert!(parse_dashboard("", NOW).is_err());
}

#[test]
fn absent_and_blank_optionals_are_none_present_zero_is_zero() {
    // Blank page attributes read as absent.
    let html = page(
        "<body data-mock-attendance-overall-percent=\"  \" \
         data-mock-assignments-count=\"\"></body>",
    );
    let data = parse_dashboard(&html, NOW).expect("blank optionals parse");
    assert_eq!(data.attendance_overall_percent, None);
    assert_eq!(data.assignments_count, None);

    // A printed 0 is data, distinct from absent.
    let html = page(
        "<body data-mock-attendance-overall-percent=\"0\" \
         data-mock-assignments-count=\"0\"></body>",
    );
    let data = parse_dashboard(&html, NOW).expect("zero widgets parse");
    assert_eq!(data.attendance_overall_percent, Some(0.0));
    assert_eq!(data.assignments_count, Some(0));
    assert!(!data.is_empty());
}

#[test]
fn malformed_page_widgets_are_drift() {
    for body in [
        "<body data-mock-attendance-overall-percent=\"-1\">",
        "<body data-mock-attendance-overall-percent=\"NaN\">",
        "<body data-mock-attendance-overall-percent=\"inf\">",
        "<body data-mock-attendance-overall-percent=\"1e2\">",
        "<body data-mock-attendance-overall-percent=\"eighty\">",
        "<body data-mock-assignments-count=\"-3\">",
        "<body data-mock-assignments-count=\"3.5\">",
        "<body data-mock-assignments-count=\"+3\">",
    ] {
        assert!(parse_dashboard(&page(body), NOW).is_err(), "{body}");
    }
}

#[test]
fn today_timetable_requires_slot_and_code_and_trims() {
    let html = page(
        "<tr data-mock-row=\"today-timetable\" data-slot=\" 09:00-10:00 \" \
         data-code=\" MOCK301 \">",
    );
    let data = parse_dashboard(&html, NOW).expect("today row parses");
    assert_eq!(data.today_timetable.len(), 1);
    assert_eq!(data.today_timetable[0].slot_label, "09:00-10:00");
    assert_eq!(data.today_timetable[0].course_code, "MOCK301");

    for row in [
        "<tr data-mock-row=\"today-timetable\" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"today-timetable\" data-slot=\"09:00-10:00\">",
        "<tr data-mock-row=\"today-timetable\" data-slot=\" \" data-code=\"MOCK301\">",
        "<tr data-mock-row=\"today-timetable\" data-slot=\"09:00-10:00\" data-code=\" \">",
    ] {
        assert!(parse_dashboard(&page(row), NOW).is_err(), "{row}");
    }
}

#[test]
fn class_timetable_mon_sat_only_and_nothing_invented() {
    // Saturday is the grid's last day; a named slot keeps its label
    // verbatim with no derived minutes, and name/faculty/room stay
    // None (recon: slot + code only, no faculty/room in the ERP).
    let html = page(
        "<tr data-mock-row=\"class-timetable\" data-day=\"Saturday\" \
         data-slot=\"Slot 1\" data-code=\"MOCK304\">\
         <tr data-mock-row=\"class-timetable\" data-day=\"Mon\" \
         data-slot=\"09:00-10:00\" data-code=\"MOCK301\">",
    );
    let data = parse_dashboard(&html, NOW).expect("class grid parses");
    assert_eq!(data.class_timetable.len(), 2);
    let sat = &data.class_timetable[0];
    assert_eq!(sat.weekday, Weekday::Sat);
    assert_eq!(sat.slot_label, "Slot 1");
    assert_eq!(sat.start_min, None);
    assert_eq!(sat.end_min, None);
    assert_eq!(sat.course_name, None);
    assert_eq!(sat.faculty, None);
    assert_eq!(sat.room, None);
    let mon = &data.class_timetable[1];
    assert_eq!(mon.weekday, Weekday::Mon);
    assert_eq!(mon.start_min, Some(9 * 60));
    assert_eq!(mon.end_min, Some(10 * 60));

    // Every Sunday spelling is drift in the Mon–Sat grid, as is an
    // unknown day; neither may silently drop or remap the row.
    for day in ["Sun", "Sunday", "SUNDAY", "Funday", "MonXYZ"] {
        let html = page(&format!(
            "<tr data-mock-row=\"class-timetable\" data-day=\"{day}\" \
             data-slot=\"09:00-10:00\" data-code=\"MOCK301\">"
        ));
        assert!(parse_dashboard(&html, NOW).is_err(), "{day}");
    }
}

#[test]
fn attendance_by_subject_counts_and_optional_percent() {
    // Percent absent/blank = None (not computed, not zero); counts
    // are required, never defaulted.
    let html = page(
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"Mock DS\" \
         data-present=\"34\" data-total=\"40\">\
         <tr data-mock-row=\"dashboard-attendance\" data-subject=\"Mock OS\" \
         data-present=\"0\" data-total=\"0\" data-percent=\" \">",
    );
    let data = parse_dashboard(&html, NOW).expect("attendance rows parse");
    assert_eq!(data.attendance_by_subject.len(), 2);
    assert_eq!(data.attendance_by_subject[0].lectures_present, 34);
    assert_eq!(data.attendance_by_subject[0].lectures_total, 40);
    assert_eq!(data.attendance_by_subject[0].percent, None);
    assert_eq!(data.attendance_by_subject[1].percent, None);

    for row in [
        "<tr data-mock-row=\"dashboard-attendance\" data-present=\"1\" data-total=\"2\">",
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" data-total=\"2\">",
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" data-present=\"1\">",
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" \
         data-present=\"x\" data-total=\"2\">",
    ] {
        assert!(parse_dashboard(&page(row), NOW).is_err(), "{row}");
    }
}

#[test]
fn attendance_present_above_total_is_drift() {
    // Present is a subset of total; 41/40 would render >100% /
    // negative absent downstream, whatever the printed percent says.
    for row in [
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" \
         data-present=\"41\" data-total=\"40\" data-percent=\"85\">",
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" \
         data-present=\"1\" data-total=\"0\">",
    ] {
        assert!(parse_dashboard(&page(row), NOW).is_err(), "{row}");
    }
    // Boundary present == total still parses.
    let html = page(
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" \
         data-present=\"40\" data-total=\"40\" data-percent=\"100\">",
    );
    assert!(parse_dashboard(&html, NOW).is_ok());
}

#[test]
fn printed_percent_is_not_cross_checked_against_counts() {
    // Whether ERP % counts OD is unverified, so a percent above
    // present/total (e.g. OD counted) is kept verbatim, not drift.
    let html = page(
        "<tr data-mock-row=\"dashboard-attendance\" data-subject=\"M\" \
         data-present=\"30\" data-total=\"40\" data-percent=\"85\">",
    );
    let data = parse_dashboard(&html, NOW).expect("OD-counted percent parses");
    assert_eq!(data.attendance_by_subject[0].percent, Some(85.0));
}

#[test]
fn notice_widgets_never_retain_session_hrefs() {
    // Announcement, Notifications and Notice/News all reuse the
    // notice row shape: relative and absolute session-encrypted
    // hrefs drop, the View Attachment label survives, and a plain
    // public https attachment is retained.
    let html = page(
        "<li data-mock-row=\"announcement\" data-title=\"A\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"/enc-session-mock/a\">\
         <li data-mock-row=\"notification\" data-title=\"N\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://mitaoe.mastersofterp.in/enc-session-mock\">\
         <li data-mock-row=\"notice\" data-title=\"News\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://example.invalid/mock-attachment\">",
    );
    let data = parse_dashboard(&html, NOW).expect("notice widgets parse");
    for notice in data.announcements.iter().chain(&data.notifications) {
        let attachment = notice.attachment.as_ref().expect("label kept");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
        assert_eq!(attachment.url, None, "session href must not persist");
    }
    let attachment = data.notices[0]
        .attachment
        .as_ref()
        .expect("attachment kept");
    assert_eq!(
        attachment.url.as_deref(),
        Some("https://example.invalid/mock-attachment")
    );

    // No attachment attributes at all = None, not an empty shell;
    // absent optional notice fields stay None.
    let html = page("<li data-mock-row=\"notice\" data-title=\"Plain\">");
    let data = parse_dashboard(&html, NOW).expect("plain notice parses");
    let notice = &data.notices[0];
    assert_eq!(notice.attachment, None);
    assert_eq!(notice.id, None);
    assert_eq!(notice.date, None);
    assert_eq!(notice.body, None);
}

#[test]
fn institute_rows_extend_and_missing_fields_are_drift() {
    let html = page(
        "<div data-mock-row=\"institute-details\" \
         data-fields=\"Institute=Mock Institute;City=Mock City\"></div>\
         <div data-mock-row=\"institute-details\" data-fields=\"State=Mock State\"></div>",
    );
    let data = parse_dashboard(&html, NOW).expect("institute rows parse");
    assert_eq!(data.institute.len(), 3);
    assert_eq!(data.institute[0].label, "Institute");
    assert_eq!(data.institute[2].value, "Mock State");

    // A row with no fields attribute carries no data: drift, even
    // alongside a healthy widget.
    let html = page(
        "<body data-mock-assignments-count=\"3\">\
         <div data-mock-row=\"institute-details\"></div></body>",
    );
    assert!(parse_dashboard(&html, NOW).is_err());
}

#[test]
fn one_drifted_widget_fails_the_whole_page() {
    // No partial dashboard: a broken widget must not let the rest
    // overwrite the cache as if the page were healthy.
    let html = page(
        "<body data-mock-assignments-count=\"3\">\
         <tr data-mock-row=\"class-timetable\" data-day=\"Sunday\" \
         data-slot=\"09:00-10:00\" data-code=\"MOCK301\"></body>",
    );
    assert!(parse_dashboard(&html, NOW).is_err());
}
