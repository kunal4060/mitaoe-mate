//! Phase H/I parser fixture-coverage audit: internal marks (+ detail
//! popup), results, mentor, assignments, notices, exam schedule,
//! holidays and placements.
//!
//! Already pinned elsewhere and not repeated here: every fixture's
//! happy path (`fixtures.rs`), marker removal / login bounce /
//! truncation / hostile bodies on all 26 pages and renamed columns
//! (`drift_mutations.rs`), Phase G required-column and strict-number
//! cases for internal marks / exam / holidays / notices
//! (`parser_hardening.rs`), mentor-name conflicts and the notice
//! attachment URL never-stored rule (unit + `group_e_regressions.rs`).
//!
//! What was missing, and what this file adds: the empty-vs-failure
//! split stated per H/I parser (marker-only bodies for results,
//! mentor, assignments and placement were unpinned), a published
//! mock results row (the fixture is an empty state; the real
//! Result Details summary-table shape verified 22 Dec 2026 is
//! pinned in `parser_results.rs`, this file pins the mock
//! fallback's SGPA/grade fields), assignments zero-vs-absent,
//! placement's required company, mentor section drift naming the
//! mentor page, and proof that a notice session attachment URL
//! never reaches the serialized cache payload — on the notices
//! page or any dashboard widget reusing the row shape.
//!
//! Fixtures are MOCK (invented values). Fees/payment are out of
//! scope here: read-only display only.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::{
    assignments, dashboard, exam_schedule, holidays, internal_marks, internal_marks_detail, mentor,
    notices, placement, results,
};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";
const LOGIN_BOUNCE: &str = "<html><body><form>Username Password Captcha Login</form></body></html>";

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
fn empty_state_is_ok_and_unmarked_body_is_failure_for_every_hi_parser() {
    // Mock honesty, per parser: a recognised layout with no rows is
    // a legitimately empty payload the pagespec calls empty (the
    // cache guard then decides whether it may replace good data),
    // while an unrecognised body — the login bounce a session expiry
    // returns with HTTP 200 — is a typed layout error naming the
    // page. The two must never collapse into each other.
    let internal = internal_marks::parse_internal_marks(MARKER, NOW).expect("empty");
    assert!(internal.courses.is_empty());
    assert!(pagespec::INTERNAL_MARKS.is_empty(&internal));
    assert_layout(
        internal_marks::parse_internal_marks(LOGIN_BOUNCE, NOW),
        "internal_marks",
    );

    let result = results::parse_results(MARKER, NOW).expect("empty");
    assert!(result.courses.is_empty());
    assert_eq!((result.sgpa, result.cgpa), (None, None));
    assert!(pagespec::RESULTS.is_empty(&result));
    assert_layout(results::parse_results(LOGIN_BOUNCE, NOW), "results");

    let mentor_data = mentor::parse_mentor(MARKER, NOW).expect("empty");
    assert_eq!(mentor_data.mentor_name, None);
    assert!(mentor_data.sections.is_empty());
    assert!(pagespec::MENTOR.is_empty(&mentor_data));
    assert_layout(mentor::parse_mentor(LOGIN_BOUNCE, NOW), "mentor");

    let assignment_data = assignments::parse_assignments(MARKER, NOW).expect("empty");
    assert_eq!(assignment_data.count, None, "absent count is unknown");
    assert!(pagespec::ASSIGNMENTS.is_empty(&assignment_data));
    assert_layout(
        assignments::parse_assignments(LOGIN_BOUNCE, NOW),
        "assignments",
    );

    let notice_data = notices::parse_notices(MARKER, NOW).expect("empty");
    assert!(notice_data.notices.is_empty());
    assert!(pagespec::NOTICES.is_empty(&notice_data));
    assert_layout(notices::parse_notices(LOGIN_BOUNCE, NOW), "notices");

    let exams = exam_schedule::parse_exam_schedule(MARKER, NOW).expect("empty");
    assert!(exams.exams.is_empty());
    assert!(pagespec::EXAM_SCHEDULE.is_empty(&exams));
    assert_layout(
        exam_schedule::parse_exam_schedule(LOGIN_BOUNCE, NOW),
        "exam_schedule",
    );

    let holiday_data = holidays::parse_holidays(MARKER, NOW).expect("empty");
    assert!(holiday_data.holidays.is_empty());
    assert!(pagespec::HOLIDAYS.is_empty(&holiday_data));
    assert_layout(holidays::parse_holidays(LOGIN_BOUNCE, NOW), "holidays");

    let placement_data = placement::parse_placement(MARKER, NOW).expect("empty");
    assert!(placement_data.drives.is_empty());
    assert!(pagespec::PLACEMENT.is_empty(&placement_data));
    assert_layout(placement::parse_placement(LOGIN_BOUNCE, NOW), "placement");

    // The detail popup is the one H/I page whose empty state still
    // needs its identity: marker-only is drift (no course to file
    // under), identity with zero components is honestly empty.
    assert_layout(
        internal_marks_detail::parse_internal_marks_detail(MARKER, NOW),
        "internal_marks_detail",
    );
    let detail = internal_marks_detail::parse_internal_marks_detail(
        &format!("{MARKER}<body data-mock-course-code=\"MOCK301\"></body>"),
        NOW,
    )
    .expect("identity with no components is empty, not drift");
    assert_eq!(detail.course_code, "MOCK301");
    assert_eq!(detail.course_name, None);
    assert!(detail.components.is_empty());
    assert!(pagespec::INTERNAL_MARKS_DETAIL.is_empty(&detail));
    assert_layout(
        internal_marks_detail::parse_internal_marks_detail(LOGIN_BOUNCE, NOW),
        "internal_marks_detail",
    );
}

#[test]
fn results_published_rows_parse_provisional_fields_verbatim() {
    // The fixture is the recon empty state; this invented published
    // page pins the provisional typed shape so a real-layout rewrite
    // has a contract. Absent optionals stay `None`, never 0, and a
    // printed grade is kept verbatim (no scale is assumed).
    let page = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\" data-mock-session=\"2026-27\" \
         data-mock-sgpa=\"8.75\" data-mock-cgpa=\"8.50\"><table>\
         <tr data-mock-row=\"results\" data-code=\"MOCK301\" \
         data-name=\"Mock Data Structures\" data-credits=\"4\" data-grade=\"A+\" \
         data-points=\"10\" data-total=\"92.5\"></tr>\
         <tr data-mock-row=\"results\" data-code=\"MOCK302\"></tr>\
         </table></body>"
    );
    let data = results::parse_results(&page, NOW).expect("published results parse");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.sgpa, Some(8.75));
    assert_eq!(data.cgpa, Some(8.5));
    assert_eq!(data.courses.len(), 2);
    let first = &data.courses[0];
    assert_eq!(first.course_code, "MOCK301");
    assert_eq!(first.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(first.credits, Some(4.0));
    assert_eq!(first.grade.as_deref(), Some("A+"));
    assert_eq!(first.grade_points, Some(10.0));
    assert_eq!(first.total_marks, Some(92.5));
    let bare = &data.courses[1];
    assert_eq!(bare.course_name, None);
    assert_eq!(bare.credits, None, "unprinted credits are unknown, never 0");
    assert_eq!(bare.grade, None);
    assert_eq!(bare.grade_points, None);
    assert_eq!(bare.total_marks, None);
    assert!(!pagespec::RESULTS.is_empty(&data));

    // The cache stores this JSON; it must read back identically.
    let json = serde_json::to_string(&data).expect("cache JSON");
    let back: erp_proto::types::ResultData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}

#[test]
fn results_drifted_identity_and_numbers_fail_loudly() {
    // Course code is the row identity: missing, blank or carrying a
    // control character is drift, exactly as on the Phase G pages.
    for row in [
        "<tr data-mock-row=\"results\" data-grade=\"A\"></tr>",
        "<tr data-mock-row=\"results\" data-code=\"  \" data-grade=\"A\"></tr>",
        "<tr data-mock-row=\"results\" data-code=\"MOCK\u{7}301\" data-grade=\"A\"></tr>",
    ] {
        assert_layout(
            results::parse_results(&format!("{MARKER}{row}"), NOW),
            "results",
        );
    }
    // Every provisional number is strict plain decimal: a drifted
    // column (word, sign, exponent, comma, NaN) must not coerce.
    for row in [
        "<tr data-mock-row=\"results\" data-code=\"MOCK301\" data-credits=\"four\"></tr>",
        "<tr data-mock-row=\"results\" data-code=\"MOCK301\" data-credits=\"-1\"></tr>",
        "<tr data-mock-row=\"results\" data-code=\"MOCK301\" data-points=\"1e1\"></tr>",
        "<tr data-mock-row=\"results\" data-code=\"MOCK301\" data-total=\"92,5\"></tr>",
    ] {
        assert_layout(
            results::parse_results(&format!("{MARKER}{row}"), NOW),
            "results",
        );
    }
    for attr in ["data-mock-sgpa=\"8,75\"", "data-mock-cgpa=\"NaN\""] {
        assert_layout(
            results::parse_results(&format!("{MARKER}<body {attr}></body>"), NOW),
            "results",
        );
    }
}

#[test]
fn assignments_zero_is_data_absent_is_unknown_and_bad_counts_drift() {
    // A printed 0 is a real count and non-empty data; no count at
    // all is unknown (`None`, empty) — the guard treats them
    // differently, so the parser must not merge them.
    let zero = assignments::parse_assignments(
        &format!("{MARKER}<body data-mock-assignments-count=\"0\"></body>"),
        NOW,
    )
    .expect("zero count parses");
    assert_eq!(zero.count, Some(0));
    assert!(!pagespec::ASSIGNMENTS.is_empty(&zero));

    let blank = assignments::parse_assignments(
        &format!("{MARKER}<body data-mock-assignments-count=\"  \"></body>"),
        NOW,
    )
    .expect("blank count is absent, not zero");
    assert_eq!(blank.count, None);
    assert!(pagespec::ASSIGNMENTS.is_empty(&blank));

    // Conflicting duplicate counts are ambiguous: unknown, never
    // first-wins (agreeing duplicates are the same count).
    let conflict = assignments::parse_assignments(
        &format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"5\"></div>"
        ),
        NOW,
    )
    .expect("conflicting counts parse as unknown");
    assert_eq!(conflict.count, None);

    let agreeing = assignments::parse_assignments(
        &format!(
            "{MARKER}<body data-mock-assignments-count=\"3\"></body>\
             <div data-mock-assignments-count=\"3\"></div>"
        ),
        NOW,
    )
    .expect("agreeing duplicate counts parse");
    assert_eq!(agreeing.count, Some(3));

    for count in ["-1", "3.0", "+3", "4294967296"] {
        assert_layout(
            assignments::parse_assignments(
                &format!("{MARKER}<body data-mock-assignments-count=\"{count}\"></body>"),
                NOW,
            ),
            "assignments",
        );
    }
}

#[test]
fn placement_company_is_required_and_optionals_stay_absent() {
    // Company is the drive's identity (recon-verified column):
    // missing or blank is drift, not a blank card.
    for row in [
        "<tr data-mock-row=\"placement-drive\" data-date=\"2027-01-20\"></tr>",
        "<tr data-mock-row=\"placement-drive\" data-company=\"  \"></tr>",
    ] {
        assert_layout(
            placement::parse_placement(&format!("{MARKER}{row}"), NOW),
            "placement",
        );
    }
    // A bare company row keeps every optional absent — salary in
    // particular is verbatim text when printed, never invented or
    // parsed into a number when it is not.
    let page = format!(
        "{MARKER}<table>\
         <tr data-mock-row=\"placement-drive\" data-company=\"MockSoft Systems\"></tr>\
         <tr data-mock-row=\"placement-drive\" data-company=\"MockSoft Systems\" \
         data-salary=\"Mock 6 LPA\"></tr></table>"
    );
    let data = placement::parse_placement(&page, NOW).expect("drives parse");
    assert_eq!(data.drives.len(), 2, "duplicate drives are kept verbatim");
    let bare = &data.drives[0];
    assert_eq!(bare.date, None);
    assert_eq!(bare.salary, None);
    assert_eq!(bare.eligibility, None);
    assert_eq!(bare.degree_branch, None);
    assert_eq!(data.drives[1].salary.as_deref(), Some("Mock 6 LPA"));
    assert!(!pagespec::PLACEMENT.is_empty(&data));
}

#[test]
fn mentor_section_drift_fails_loudly_naming_the_mentor_page() {
    // Sections are the only copy of the tab's unverified columns: a
    // section without a title, a malformed field, an empty label or
    // only blank values is drift — and the error names `mentor`,
    // not the shared student-detail helper.
    for row in [
        "<div data-mock-row=\"mentor-section\" data-fields=\"Mentor Name=Prof. Mock\"></div>",
        "<div data-mock-row=\"mentor-section\" data-title=\"Mentor-Mentee\" \
         data-fields=\"Mentor Name Prof. Mock\"></div>",
        "<div data-mock-row=\"mentor-section\" data-title=\"Mentor-Mentee\" \
         data-fields=\"=Prof. Mock\"></div>",
        "<div data-mock-row=\"mentor-section\" data-title=\"Mentor-Mentee\" \
         data-fields=\"Mentor Name=;Department=  \"></div>",
        "<div data-mock-row=\"mentor-section\" data-title=\"Mentor-Mentee\"></div>",
    ] {
        assert_layout(
            mentor::parse_mentor(&format!("{MARKER}{row}"), NOW),
            "mentor",
        );
    }
}

#[test]
fn internal_marks_optionals_absent_blank_code_drift_and_no_scheme_assumed() {
    // Course name and the semester/session page attributes are
    // optional; the code is identity, so a blank one is drift.
    let page =
        format!("{MARKER}<tr data-mock-row=\"internal-marks-course\" data-code=\"MOCK301\"></tr>");
    let data = internal_marks::parse_internal_marks(&page, NOW).expect("bare course parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert_eq!(data.courses[0].course_name, None);
    assert!(data.courses[0].components.is_empty());
    assert_layout(
        internal_marks::parse_internal_marks(
            &format!("{MARKER}<tr data-mock-row=\"internal-marks-course\" data-code=\"  \">"),
            NOW,
        ),
        "internal_marks",
    );

    // No assessment scheme is assumed: obtained above the printed
    // max is kept verbatim for the host to surface, not clamped,
    // zeroed or rejected by an invented rule.
    let page = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">\
         <tr data-mock-row=\"internal-mark-component\" \
         data-assessment-type=\"Mock Assessment 1\" data-obtained=\"12\" \
         data-max=\"10\"></tr></body>"
    );
    let detail =
        internal_marks_detail::parse_internal_marks_detail(&page, NOW).expect("popup parses");
    assert_eq!(detail.components[0].obtained, Some(12.0));
    assert_eq!(detail.components[0].max, Some(10.0));
}

#[test]
fn exam_and_holiday_blank_required_columns_and_verbatim_labels() {
    // Whitespace-only required columns are absent, hence drift —
    // the same rule as a renamed column, on both pages.
    assert_layout(
        exam_schedule::parse_exam_schedule(
            &format!(
                "{MARKER}<tr data-mock-row=\"exam\" data-date=\"  \" data-slot=\"10:00-13:00\" \
                 data-code=\"MOCK301\" data-regular-backlog=\"Regular\">"
            ),
            NOW,
        ),
        "exam_schedule",
    );
    assert_layout(
        holidays::parse_holidays(
            &format!(
                "{MARKER}<li data-mock-row=\"holiday\" data-title=\"  \" data-date=\"2026-12-25\">"
            ),
            NOW,
        ),
        "holidays",
    );

    // Date and weekday labels are verbatim text: the parser derives
    // no calendar truth and drops no duplicate rows.
    let page = format!(
        "{MARKER}<li data-mock-row=\"holiday\" data-title=\"Mock Winter Holiday\" \
         data-date=\"25 Dec 2026\" data-day=\"Mockday\">\
         <li data-mock-row=\"holiday\" data-title=\"Mock Winter Holiday\" \
         data-date=\"25 Dec 2026\" data-day=\"Mockday\">"
    );
    let data = holidays::parse_holidays(&page, NOW).expect("holidays parse");
    assert_eq!(data.holidays.len(), 2, "duplicate holidays kept verbatim");
    assert_eq!(data.holidays[0].date, "25 Dec 2026");
    assert_eq!(data.holidays[0].day.as_deref(), Some("Mockday"));
}

#[test]
fn notice_session_attachment_url_never_reaches_the_cache_json() {
    // The typed `url: None` cases are pinned elsewhere; this proves
    // the serialized payload the cache actually stores carries no
    // session href — relative, absolute on the ERP host, or a
    // token-bearing public URL — while the label survives so the
    // host can re-discover the target through the live session.
    let page = format!(
        "{MARKER}<ul>\
         <li data-mock-row=\"notice\" data-title=\"Mock: relative\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"/enc-session-href-mock/attachment\"></li>\
         <li data-mock-row=\"notice\" data-title=\"Mock: absolute\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://mitaoe.mastersofterp.in/enc-session-href-mock\"></li>\
         <li data-mock-row=\"notice\" data-title=\"Mock: token\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://example.edu/x?session=mocksecret\"></li>\
         </ul>"
    );
    let data = notices::parse_notices(&page, NOW).expect("notices parse");
    assert_eq!(data.notices.len(), 3);
    for notice in &data.notices {
        let attachment = notice.attachment.as_ref().expect("label kept");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
        assert_eq!(attachment.url, None, "session href must not persist");
    }
    let json = serde_json::to_string(&data).expect("cache JSON");
    for forbidden in [
        "mastersofterp",
        "enc-session-href-mock",
        "mocksecret",
        "session=",
    ] {
        assert!(
            !json.contains(forbidden),
            "session attachment leaked into cache JSON: {forbidden}"
        );
    }
    assert!(json.contains("View Attachment"), "label survives in cache");

    // Same proof on the dashboard, where Announcement, Notifications
    // and Notice/News reuse the row shape: no widget may smuggle a
    // session href into the dashboard cache payload.
    let page = format!(
        "{MARKER}\
         <li data-mock-row=\"announcement\" data-title=\"Mock announcement\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"/enc-session-href-mock/announcement\"></li>\
         <li data-mock-row=\"notification\" data-title=\"Mock notification\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://mitaoe.mastersofterp.in/enc-session-href-mock\"></li>\
         <li data-mock-row=\"notice\" data-title=\"Mock notice\" \
         data-attachment-label=\"View Attachment\" \
         data-attachment-url=\"https://example.edu/x?token=mocksecret\"></li>"
    );
    let data = dashboard::parse_dashboard(&page, NOW).expect("dashboard parses");
    // Each widget's row must actually land: chaining alone would
    // pass if a whole widget were silently dropped.
    assert_eq!(data.announcements.len(), 1);
    assert_eq!(data.notifications.len(), 1);
    assert_eq!(data.notices.len(), 1);
    for notice in data
        .announcements
        .iter()
        .chain(&data.notifications)
        .chain(&data.notices)
    {
        let attachment = notice.attachment.as_ref().expect("label kept");
        assert_eq!(attachment.url, None, "session href must not persist");
    }
    let json = serde_json::to_string(&data).expect("cache JSON");
    for forbidden in ["mastersofterp", "enc-session-href-mock", "mocksecret"] {
        assert!(
            !json.contains(forbidden),
            "session attachment leaked into dashboard cache JSON: {forbidden}"
        );
    }

    // A URL with no label leaves no attachment at all: attachment
    // URLs are never stored, public-looking or not — only a printed
    // label survives, and the host re-discovers the target live.
    let page = format!(
        "{MARKER}<li data-mock-row=\"notice\" data-title=\"Mock: public\" \
         data-attachment-url=\"https://example.invalid/mock-notice-attachment\"></li>"
    );
    let data = notices::parse_notices(&page, NOW).expect("notice parses");
    assert_eq!(data.notices[0].attachment, None);
    let json = serde_json::to_string(&data).expect("cache JSON");
    assert!(
        !json.contains("example.invalid"),
        "unlabelled attachment URL leaked into cache JSON"
    );
}
