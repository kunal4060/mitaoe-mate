//! Dashboard parser contract tests (exact real heading/header
//! anchors per docs/REAL-STRUCTURE-ANALYSIS-22DEC.md, with mock
//! fallback): every widget in one payload, absent optional = `None`
//! (never invented), the three real empty states distinct from
//! unrecognised layout, guessed synonyms pruned, notice attachment
//! URLs never retained for caching.

use erp_proto::error::ErpError;
use erp_proto::parsers::dashboard::parse_dashboard;
use erp_proto::types::{ExamRegistrationKind, Weekday};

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
    // Neither the mock marker nor any real widget heading: typed
    // drift naming the page, never an empty DashboardData that
    // could overwrite a good cache. (A real layout needs no marker;
    // see the real-shape tests below.)
    for html in ["<body>dashboard</body>", ""] {
        match parse_dashboard(html, NOW) {
            Err(ErpError::UnrecognisedLayout { page, detail }) => {
                assert_eq!(page, "dashboard");
                assert!(!detail.is_empty());
            }
            other => panic!("expected UnrecognisedLayout for dashboard, got {other:?}"),
        }
    }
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
    // notice row shape: the attachment URL is never stored — session
    // href or plain public https alike — only the label survives.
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
    for notice in data
        .announcements
        .iter()
        .chain(&data.notifications)
        .chain(&data.notices)
    {
        let attachment = notice.attachment.as_ref().expect("label kept");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
        assert_eq!(attachment.url, None, "attachment URL must not persist");
    }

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

#[test]
fn mock_counters_at_real_check_values_no_timetable_rows_in_mock() {
    // Mock counters at the real check's values (attendance 89.23%,
    // assignments 0, two notices). This mock body carries no timetable
    // rows — that is a mock simplification, NOT the real dashboard,
    // whose Class Time Table widget had 7 filled rows (Today's was
    // headers-only). A live dashboard, not an empty parse.
    let data = parse_dashboard(
        &page(
            "<body data-mock-attendance-overall-percent=\"89.23\" \
             data-mock-assignments-count=\"0\">\
             <li data-mock-row=\"notice\" data-title=\"Mock notice one\" \
             data-date=\"2026-12-20\"></li>\
             <li data-mock-row=\"notice\" data-title=\"Mock notice two\" \
             data-date=\"2026-12-21\"></li></body>",
        ),
        NOW,
    )
    .expect("real-shape dashboard parses");
    assert_eq!(data.attendance_overall_percent, Some(89.23));
    assert_eq!(data.assignments_count, Some(0));
    assert_eq!(data.notices.len(), 2);
    assert!(data.today_timetable.is_empty());
    assert!(data.class_timetable.is_empty());
    assert!(!data.is_empty());
}

// ---------------------------------------------------------------------------
// Real-layout shape (22 Dec 2026, docs/REAL-STRUCTURE-ANALYSIS-22DEC.md):
// widgets in real order with exact headings/headers; values, titles
// and course codes below are invented, the shape is the verified part.
// ---------------------------------------------------------------------------

fn real_dashboard() -> String {
    // Class Time Table: 7 time-slot rows, codes in every weekday cell.
    let times = [
        "09:00-10:00",
        "10:00-11:00",
        "11:15-12:15",
        "12:15-13:15",
        "14:00-15:00",
        "15:00-16:00",
        "16:00-17:00",
    ];
    let mut class_rows = String::new();
    for (row, time) in times.iter().enumerate() {
        class_rows.push_str(&format!("<tr><td>{time}</td><td></td>"));
        for day in 0..6 {
            class_rows.push_str(&format!("<td>INV{}{}T</td>", row + 1, day + 1));
        }
        class_rows.push_str("</tr>");
    }
    format!(
        r#"<!DOCTYPE html><html><head><title>Dashboard</title>
<script>var fake = "Attendance 1% Assignments 99";</script></head><body>
<div class="panel"><div class="panel-heading">Institute Details</div>
<table><tr><td>Institute</td><td>Example Institute</td></tr>
<tr><td>City</td><td>Example City</td></tr></table></div>
<div class="panel"><div class="panel-heading">Attendance</div>
<div class="panel-body"><h3>89.23%</h3></div></div>
<div class="panel"><div class="panel-heading">Assignments</div>
<div class="panel-body"><span>0</span></div></div>
<div class="panel"><div class="panel-heading">Announcement 0</div></div>
<div class="panel"><div class="panel-heading">Notifications</div>
<div class="panel-body">No records to display</div></div>
<div class="panel"><div class="panel-heading">Today's Time Table</div>
<table><thead><tr><th>Slot</th><th>CCode</th></tr></thead><tbody></tbody></table></div>
<div class="panel"><div class="panel-heading">Class Time Table</div>
<table><thead><tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>
<th>Wednesday</th><th>Thursday</th><th>Friday</th><th>Saturday</th></tr></thead>
<tbody>{class_rows}</tbody></table></div>
<div class="panel"><div class="panel-heading">Attendance</div>
<table><thead><tr><th>Subject</th><th>Lectures</th><th>%</th></tr></thead>
<tbody><tr><td>All Subjects</td><td>116/130</td><td>89.23</td></tr></tbody></table></div>
<div class="panel"><div class="panel-heading">Exam Time Table</div>
<table><thead><tr><th>Exam Date</th><th>Slot</th><th>CCode</th><th>Course</th>
<th>Semester</th><th>Regular / Backlog</th></tr></thead><tbody>
<tr><td>03-05-2027</td><td>10:00-13:00</td><td>INV201T</td><td>Example Course One</td><td>III</td><td>Regular</td></tr>
<tr><td>05-05-2027</td><td>10:00-13:00</td><td>INV202T</td><td>Example Course Two</td><td>III</td><td>Regular</td></tr>
<tr><td>07-05-2027</td><td>10:00-13:00</td><td>INV203T</td><td>Example Course Three</td><td>III</td><td>Regular</td></tr>
<tr><td>10-05-2027</td><td>10:00-13:00</td><td>INV204T</td><td>Example Course Four</td><td>III</td><td>Regular</td></tr>
</tbody></table></div>
<div class="panel"><div class="panel-heading">Placement Details</div>
<table><thead><tr><th>Company Name</th><th>Scheduled Date</th>
<th>Salary / Stipend</th><th>Eligibility</th><th>Degree &amp; Branch</th></tr></thead>
<tbody></tbody></table></div>
<div class="panel"><div class="panel-heading">Holiday Details</div>
<div class="panel-body">No records to display</div></div>
<div class="panel"><div class="panel-heading">Notice/News</div>
<div class="article"><div>20-12-2026</div>
<div><a href="/enc-session-example/n1">First example notice</a></div>
<div><a href="/enc-session-example/a1">View Attachment</a></div></div>
<div class="article"><div>21-12-2026</div>
<div><a href="/enc-session-example/n2">Second example notice</a></div>
<div><a href="/enc-session-example/a2">View Attachment</a></div></div></div>
<div class="modal"><table><tbody>
<tr><td>20-12-2026</td><td>First example notice</td>
<td><a href="/enc-session-example/a1">View Attachment</a></td></tr>
<tr><td>21-12-2026</td><td>Second example notice</td>
<td><a href="/enc-session-example/a2">View Attachment</a></td></tr>
</tbody></table></div>
</body></html>"#
    )
}

#[test]
fn real_dashboard_verified_shape_exact_counts() {
    let data = parse_dashboard(&real_dashboard(), NOW).expect("real dashboard parses");
    assert_eq!(data.institute.len(), 2);
    assert_eq!(data.institute[0].label, "Institute");
    assert_eq!(data.institute[0].value, "Example Institute");
    assert_eq!(data.attendance_overall_percent, Some(89.23));
    // Printed zeros are data; Announcement 0 is a count, not a notice.
    assert_eq!(data.assignments_count, Some(0));
    assert!(data.announcements.is_empty());
    // `No records to display` is the empty state, not a notification.
    assert!(data.notifications.is_empty());
    // Headers-only Today's table: empty, not drift.
    assert!(data.today_timetable.is_empty());
    // 7 time rows x Mon-Sat, every cell filled.
    assert_eq!(data.class_timetable.len(), 42);
    assert_eq!(data.class_timetable[0].weekday, Weekday::Mon);
    assert_eq!(data.class_timetable[0].slot_label, "09:00-10:00");
    assert_eq!(data.class_timetable[0].start_min, Some(9 * 60));
    assert_eq!(data.class_timetable[0].course_code, "INV11T");
    assert_eq!(data.class_timetable[41].weekday, Weekday::Sat);
    assert_eq!(data.class_timetable[41].slot_label, "16:00-17:00");
    assert_eq!(data.class_timetable[41].course_code, "INV76T");
    assert_eq!(data.class_timetable[0].faculty, None);
    assert_eq!(data.class_timetable[0].room, None);
    // One combined attendance row.
    assert_eq!(data.attendance_by_subject.len(), 1);
    assert_eq!(data.attendance_by_subject[0].subject, "All Subjects");
    assert_eq!(data.attendance_by_subject[0].lectures_present, 116);
    assert_eq!(data.attendance_by_subject[0].lectures_total, 130);
    assert_eq!(data.attendance_by_subject[0].percent, Some(89.23));
    // Four Sem III Regular exams.
    assert_eq!(data.exam_timetable.len(), 4);
    assert!(
        data.exam_timetable
            .iter()
            .all(|exam| exam.semester.as_deref() == Some("III")
                && exam.registration_kind == ExamRegistrationKind::Regular)
    );
    assert_eq!(data.exam_timetable[0].course_code, "INV201T");
    assert_eq!(
        data.exam_timetable[0].course_name.as_deref(),
        Some("Example Course One")
    );
    // Headers-only Placement, table-less Holiday: both empty.
    assert!(data.placement.is_empty());
    assert!(data.holidays.is_empty());
    // Two article blocks; the modal grid repeats them and must not
    // double the list. Attachment label kept, URL never stored.
    assert_eq!(data.notices.len(), 2);
    assert_eq!(data.notices[0].title, "First example notice");
    assert_eq!(data.notices[0].date.as_deref(), Some("20-12-2026"));
    assert_eq!(data.notices[1].title, "Second example notice");
    assert_eq!(data.notices[1].date.as_deref(), Some("21-12-2026"));
    for notice in &data.notices {
        let attachment = notice.attachment.as_ref().expect("label kept");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
        assert_eq!(attachment.url, None, "session href must not persist");
    }
    assert!(!data.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn real_empty_states_three_shapes() {
    // Headers-only tables, `No records to display` with no table,
    // and bare-count / heading-only widgets — all empty, none drift.
    let html = "<div>Attendance</div><div>80%</div>\
                <div>Assignments 0</div><div>Announcement</div><div>0</div>\
                <div>Notifications</div><div>No records to display</div>\
                <div>Today's Time Table</div><table><tr><th>Slot</th><th>CCode</th></tr>\
                <tr><td colspan=\"2\">No records to display</td></tr></table>\
                <div>Class Time Table</div>\
                <div>Attendance</div>\
                <div>Exam Time Table</div>\
                <div>Placement Details</div><table><tr><th>Company Name</th>\
                <th>Scheduled Date</th><th>Salary / Stipend</th><th>Eligibility</th>\
                <th>Degree &amp; Branch</th></tr></table>\
                <div>Holiday Details</div><div>No records to display</div>\
                <div>Notice/News</div><div>No records to display</div>";
    let data = parse_dashboard(html, NOW).expect("empty widgets parse");
    assert_eq!(data.attendance_overall_percent, Some(80.0));
    assert_eq!(data.assignments_count, Some(0));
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

const CLASS_HEADER: &str = "<tr><th>Time</th><th>Day</th><th>Monday</th><th>Tuesday</th>\
                            <th>Wednesday</th><th>Thursday</th><th>Friday</th>\
                            <th>Saturday</th></tr>";

#[test]
fn real_class_grid_blanks_duplicates_and_drift() {
    // Blank/dash cells are free slots; the Day column is ignored.
    let html = format!(
        "<div>Class Time Table</div><table>{CLASS_HEADER}\
         <tr><td>09:00-10:00</td><td>Day</td><td>INV101T</td><td>-</td><td></td>\
         <td>INV102T</td><td></td><td></td></tr>\
         <tr><td>10:00-11:00</td><td></td><td></td><td>INV103L</td><td></td>\
         <td></td><td></td><td>INV104T</td></tr></table>"
    );
    let data = parse_dashboard(&html, NOW).expect("class grid parses");
    assert_eq!(data.class_timetable.len(), 4);
    assert_eq!(data.class_timetable[0].weekday, Weekday::Mon);
    assert_eq!(data.class_timetable[1].weekday, Weekday::Thu);
    assert_eq!(data.class_timetable[3].weekday, Weekday::Sat);

    // An agreeing duplicate row collapses; a conflicting code in the
    // same cell is drift, never first/last-wins.
    let row = "<tr><td>09:00-10:00</td><td></td><td>INV101T</td><td></td>\
               <td></td><td></td><td></td><td></td></tr>";
    let html = format!("<div>Class Time Table</div><table>{CLASS_HEADER}{row}{row}</table>");
    let data = parse_dashboard(&html, NOW).expect("agreeing duplicate parses");
    assert_eq!(data.class_timetable.len(), 1);
    let conflict = "<tr><td>09:00-10:00</td><td></td><td>INV999T</td><td></td>\
                    <td></td><td></td><td></td><td></td></tr>";
    let html = format!("<div>Class Time Table</div><table>{CLASS_HEADER}{row}{conflict}</table>");
    assert!(parse_dashboard(&html, NOW).is_err());

    // Codes with no Time, a Sunday column, and the guessed
    // Day|Slot|CCode row shape are all drift.
    let html = format!(
        "<div>Class Time Table</div><table>{CLASS_HEADER}\
         <tr><td></td><td></td><td>INV101T</td><td></td><td></td><td></td>\
         <td></td><td></td></tr></table>"
    );
    assert!(parse_dashboard(&html, NOW).is_err());
    let html = "<div>Class Time Table</div><table><tr><th>Time</th><th>Day</th>\
                <th>Monday</th><th>Tuesday</th><th>Wednesday</th><th>Thursday</th>\
                <th>Friday</th><th>Sunday</th></tr></table>";
    assert!(parse_dashboard(html, NOW).is_err());
    let html = "<div>Class Time Table</div><table><tr><th>Day</th><th>Slot</th>\
                <th>CCode</th></tr><tr><td>Monday</td><td>09:00-10:00</td>\
                <td>INV101T</td></tr></table>";
    assert!(parse_dashboard(html, NOW).is_err());
}

#[test]
fn real_today_rows_and_broken_row() {
    let html = "<div>Today's Time Table</div><table><tr><th>Slot</th><th>CCode</th></tr>\
                <tr><td>09:00-10:00</td><td>INV101T</td></tr>\
                <tr><td>10:00-11:00</td><td>INV102L</td></tr></table>";
    let data = parse_dashboard(html, NOW).expect("today rows parse");
    assert_eq!(data.today_timetable.len(), 2);
    assert_eq!(data.today_timetable[1].course_code, "INV102L");

    let html = "<div>Today's Time Table</div><table><tr><th>Slot</th><th>CCode</th></tr>\
                <tr><td>09:00-10:00</td><td></td></tr></table>";
    assert!(parse_dashboard(html, NOW).is_err());
}

#[test]
fn real_guessed_synonyms_are_pruned() {
    // None of these guessed headings is a real widget: alone, the
    // page has no recognised heading and fails loudly.
    for heading in [
        "Placement Scheduled",
        "Holiday List",
        "Attendance per subject",
        "Subject wise attendance",
        "Overall Attendance",
        "Notices",
        "Announcements",
        "Notification",
        "Assignment",
        "Class Timetable",
        "Exam Timetable",
        "Todays Time Table",
    ] {
        let html = format!("<div>{heading}</div><div>0</div>");
        assert!(parse_dashboard(&html, NOW).is_err(), "{heading}");
    }
    // Guessed headers under a real heading are drift, not read
    // positionally on a synonym guess.
    for html in [
        "<div>Today's Time Table</div><table><tr><th>Slot</th><th>Course Code</th></tr></table>",
        "<div>Attendance</div><table><tr><th>Subject</th>\
         <th>Lectures present/total</th><th>%</th></tr></table>",
        "<div>Exam Time Table</div><table><tr><th>Date</th><th>Slot</th><th>CCode</th>\
         <th>Course</th><th>Semester</th><th>Regular/Backlog</th></tr></table>",
        "<div>Placement Details</div><table><tr><th>Company</th><th>Date</th>\
         <th>Salary</th><th>Eligibility</th><th>Degree&amp;Branch</th></tr></table>",
    ] {
        assert!(parse_dashboard(html, NOW).is_err(), "{html}");
    }
}

#[test]
fn real_scalar_widgets_same_line_absent_and_not_borrowed() {
    let html = "<div>Attendance 75.5%</div><div>Assignments 3</div>";
    let data = parse_dashboard(html, NOW).expect("same-line scalars parse");
    assert_eq!(data.attendance_overall_percent, Some(75.5));
    assert_eq!(data.assignments_count, Some(3));

    // Heading recognised, no value printed: None, never invented 0.
    let html = "<div>Attendance</div><div>Assignments</div>";
    let data = parse_dashboard(html, NOW).expect("bare headings parse");
    assert_eq!(data.attendance_overall_percent, None);
    assert_eq!(data.assignments_count, None);

    // The subject widget's percent is never borrowed as the overall.
    let html = "<div>Attendance</div><div>Assignments 0</div>\
                <div>Attendance</div><table><tr><th>Subject</th><th>Lectures</th>\
                <th>%</th></tr><tr><td>All Subjects</td><td>34/40</td>\
                <td>85</td></tr></table>";
    let data = parse_dashboard(html, NOW).expect("subject-only attendance parses");
    assert_eq!(data.attendance_overall_percent, None);
    assert_eq!(data.attendance_by_subject.len(), 1);

    assert!(parse_dashboard("<div>Attendance 100.01%</div>", NOW).is_err());
    assert!(parse_dashboard("<body>Sign in to continue</body>", NOW).is_err());
}

#[test]
fn real_notice_article_and_modal_shapes() {
    // Month-name date line, title line, attachment line.
    let html = "<div>Notice/News</div><div>22 Dec 2026</div>\
                <div><a href=\"/enc-session-example/n\">Example notice title</a></div>\
                <div><a href=\"/enc-session-example/a\">View Attachment</a></div>";
    let data = parse_dashboard(html, NOW).expect("article block parses");
    assert_eq!(data.notices.len(), 1);
    assert_eq!(data.notices[0].title, "Example notice title");
    assert_eq!(data.notices[0].date.as_deref(), Some("22 Dec 2026"));
    let attachment = data.notices[0].attachment.as_ref().expect("label kept");
    assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
    assert_eq!(attachment.url, None);

    // Whole entry on one line; no attachment printed = None.
    let html = "<div>Notice/News</div>\
                <div>20-12-2026 Example notice <a href=\"/enc/x\">View Attachment</a></div>\
                <div>21-12-2026</div><div>Plain example notice</div>";
    let data = parse_dashboard(html, NOW).expect("one-line notice parses");
    assert_eq!(data.notices.len(), 2);
    assert_eq!(data.notices[0].title, "Example notice");
    assert_eq!(data.notices[1].title, "Plain example notice");
    assert_eq!(data.notices[1].attachment, None);

    // Modal grid alone (headerless, one entry on this page).
    let html = "<div>Notice/News</div><table><tbody>\
                <tr><td>20-12-2026</td><td>Example notice</td>\
                <td><a href=\"/enc-session-example/a\">View Attachment</a></td></tr>\
                </tbody></table>";
    let data = parse_dashboard(html, NOW).expect("modal grid parses");
    assert_eq!(data.notices.len(), 1);
    assert_eq!(data.notices[0].date.as_deref(), Some("20-12-2026"));
    assert_eq!(
        data.notices[0]
            .attachment
            .as_ref()
            .and_then(|a| a.url.as_deref()),
        None
    );
}

#[test]
fn real_attendance_subject_exact_shape_and_drift() {
    // Percent may print with its sign; present above total, a
    // non-combined Lectures cell and percent above 100 are drift.
    let html = "<div>Attendance</div><div>85%</div><div>Attendance</div>\
                <table><tr><th>Subject</th><th>Lectures</th><th>%</th></tr>\
                <tr><td>All Subjects</td><td>34/40</td><td>85%</td></tr></table>";
    let data = parse_dashboard(html, NOW).expect("subject row parses");
    assert_eq!(data.attendance_by_subject[0].percent, Some(85.0));

    for row in [
        "<tr><td>All Subjects</td><td>41/40</td><td>85</td></tr>",
        "<tr><td>All Subjects</td><td>34</td><td>85</td></tr>",
        "<tr><td>All Subjects</td><td>34/40</td><td>100.01</td></tr>",
        "<tr><td></td><td>34/40</td><td>85</td></tr>",
    ] {
        let html = format!(
            "<div>Attendance</div><table><tr><th>Subject</th><th>Lectures</th>\
             <th>%</th></tr>{row}</table>"
        );
        assert!(parse_dashboard(&html, NOW).is_err(), "{row}");
    }
}

#[test]
fn real_placement_holiday_and_institute_populated() {
    let html = "<div>Institute Details</div><div>Institute</div>\
                <div>Example Institute</div><div>City</div><div>Example City</div>\
                <div>Placement Details</div><table><tr><th>Company Name</th>\
                <th>Scheduled Date</th><th>Salary / Stipend</th><th>Eligibility</th>\
                <th>Degree &amp; Branch</th></tr>\
                <tr><td>Example Corp</td><td>10-01-2027</td><td>6 LPA</td>\
                <td>60%</td><td>B.Tech CSE</td></tr></table>\
                <div>Holiday Details</div><table>\
                <tr><td>Example Day</td><td>26-01-2027</td><td>Tuesday</td></tr></table>\
                <div>Exam Time Table</div><table><tr><th>Exam Date</th><th>Slot</th>\
                <th>CCode</th><th>Course</th><th>Semester</th>\
                <th>Regular / Backlog</th></tr>\
                <tr><td>03-05-2027</td><td>10:00-13:00</td><td>INV201T</td>\
                <td>Example Course</td><td>III</td><td>Backlog</td></tr></table>";
    let data = parse_dashboard(html, NOW).expect("populated widgets parse");
    assert_eq!(data.institute.len(), 2);
    assert_eq!(data.institute[1].label, "City");
    assert_eq!(data.placement.len(), 1);
    assert_eq!(data.placement[0].company, "Example Corp");
    assert_eq!(data.placement[0].salary.as_deref(), Some("6 LPA"));
    assert_eq!(
        data.placement[0].degree_branch.as_deref(),
        Some("B.Tech CSE")
    );
    assert_eq!(data.holidays.len(), 1);
    assert_eq!(data.holidays[0].title, "Example Day");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Tuesday"));
    assert_eq!(
        data.exam_timetable[0].registration_kind,
        ExamRegistrationKind::Backlog
    );
}
