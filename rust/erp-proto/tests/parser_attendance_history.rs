//! Contract tests for the `attendance_history` popup parser alone:
//! recon-verified columns Date, Slot+type, Status PRESENT/ABSENT/OD,
//! keyed by the popup's course-code identity.
//!
//! Pins: identity is required/trimmed/control-free, Date+Status are
//! required per row, Slot/session-type/course-name absent-or-blank is
//! `None` (never invented), unknown status labels stay verbatim as
//! `Other`, a recognised-but-rowless popup is legitimately empty while
//! an unrecognised body is a layout error, and hostile bodies fail
//! typed — never panic, never silent wrong data. No payment surface
//! exists on this page. Fixtures are MOCK (invented values).

use erp_proto::cache_guard::EmptyPolicy;
use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::attendance_history::{self, parse_attendance_history};
use erp_proto::types::AttendanceStatus;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(rows: &str) -> String {
    format!("{MARKER}<body data-mock-course-code=\"MOCK301\">{rows}</body>")
}

fn row(date: &str, status: &str) -> String {
    format!(
        "<tr data-mock-row=\"attendance-entry\" data-date=\"{date}\" \
         data-status=\"{status}\"></tr>"
    )
}

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, attendance_history::PAGE);
            assert!(!detail.is_empty(), "layout error must say what drifted");
        }
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }
}

#[test]
fn fixture_parses_verified_columns_and_stamp() {
    let data = parse_attendance_history(include_str!("../fixtures/attendance_history.html"), NOW)
        .expect("mock popup parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.entries.len(), 3);
    let statuses: Vec<AttendanceStatus> = data.entries.iter().map(|entry| entry.status).collect();
    assert_eq!(
        statuses,
        [
            AttendanceStatus::Present,
            AttendanceStatus::Absent,
            AttendanceStatus::Od
        ]
    );
    assert_eq!(data.entries[0].date, "2026-12-01");
    assert_eq!(data.entries[0].slot.as_deref(), Some("09:00-10:00"));
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Theory"));
    assert_eq!(data.entries[2].label.as_deref(), Some("OD"));
    assert!(!(pagespec::ATTENDANCE_HISTORY.is_empty)(&data));
}

#[test]
fn status_vocabulary_case_and_unknown_labels() {
    let rows = [
        row("2026-12-01", "PRESENT"),
        row("2026-12-02", "absent"),
        row("2026-12-03", "Od"),
        row("2026-12-04", " present "),
        row("2026-12-05", "HOLIDAY"),
        row("2026-12-06", "PRESENT."),
    ]
    .concat();
    let data = parse_attendance_history(&page(&rows), NOW).expect("popup parses");
    let statuses: Vec<AttendanceStatus> = data.entries.iter().map(|entry| entry.status).collect();
    assert_eq!(
        statuses,
        [
            AttendanceStatus::Present,
            AttendanceStatus::Absent,
            AttendanceStatus::Od,
            AttendanceStatus::Present,
            // Unrecognised printed labels are kept verbatim as Other,
            // never guessed into PRESENT/ABSENT/OD.
            AttendanceStatus::Other,
            AttendanceStatus::Other,
        ]
    );
    assert_eq!(data.entries[4].label.as_deref(), Some("HOLIDAY"));
    assert_eq!(data.entries[5].label.as_deref(), Some("PRESENT."));
    // Padding is trimmed like every mock attribute; the label is the
    // trimmed printed text, not a normalised invention.
    assert_eq!(data.entries[3].label.as_deref(), Some("present"));
}

#[test]
fn absent_or_blank_optionals_are_none_never_invented() {
    // No slot/session-type/course-name anywhere.
    let data = parse_attendance_history(&page(&row("2026-12-01", "PRESENT")), NOW)
        .expect("date+status alone parses");
    assert_eq!(data.course_name, None);
    assert_eq!(data.entries[0].slot, None);
    assert_eq!(data.entries[0].session_type, None);

    // Blank/whitespace optionals are absent, not empty strings.
    let rows = "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" \
                data-slot=\"  \" data-session-type=\"\" data-status=\"ABSENT\"></tr>";
    let body = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\" data-mock-course-name=\"  \">\
         {rows}</body>"
    );
    let data = parse_attendance_history(&body, NOW).expect("blank optionals parse");
    assert_eq!(data.course_name, None);
    assert_eq!(data.entries[0].slot, None);
    assert_eq!(data.entries[0].session_type, None);

    // Present optionals ride verbatim (trimmed), slot and type separate.
    let rows = "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" \
                data-slot=\" Slot 3 \" data-session-type=\" Lab \" \
                data-status=\"OD\"></tr>";
    let data = parse_attendance_history(&page(rows), NOW).expect("optionals parse");
    assert_eq!(data.entries[0].slot.as_deref(), Some("Slot 3"));
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Lab"));
}

#[test]
fn missing_or_blank_date_or_status_is_drift() {
    for rows in [
        // Date vanished.
        "<tr data-mock-row=\"attendance-entry\" data-status=\"PRESENT\"></tr>",
        // Status vanished.
        "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\"></tr>",
        // Blank is missing, not a half-blank entry.
        "<tr data-mock-row=\"attendance-entry\" data-date=\"  \" \
         data-status=\"PRESENT\"></tr>",
        "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" \
         data-status=\"\"></tr>",
        // A good row does not rescue a drifted one after it.
        "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" \
         data-status=\"PRESENT\"></tr>\
         <tr data-mock-row=\"attendance-entry\" data-status=\"ABSENT\"></tr>",
    ] {
        assert_layout(parse_attendance_history(&page(rows), NOW));
    }
}

#[test]
fn course_code_identity_is_required_trimmed_and_control_free() {
    // Absent, blank, and marker-only bodies: no identity, loud failure —
    // never a payload filed under no course.
    for body in [
        MARKER.to_string(),
        format!("{MARKER}<body>{}</body>", row("2026-12-01", "PRESENT")),
        format!("{MARKER}<body data-mock-course-code=\"  \"></body>"),
    ] {
        assert_layout(parse_attendance_history(&body, NOW));
    }

    // Control characters in the identity are drift, and the error must
    // not echo them (the code keys requests/cache paths and logs).
    let bad = "MOCK\u{7}301";
    match parse_attendance_history(
        &format!("{MARKER}<body data-mock-course-code=\"{bad}\"></body>"),
        NOW,
    ) {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, attendance_history::PAGE);
            assert!(
                !detail.chars().any(char::is_control),
                "error must not echo the control character: {detail:?}"
            );
        }
        other => panic!("expected UnrecognisedLayout, got {other:?}"),
    }

    // Conflicting duplicate identities are ambiguous, never first-wins.
    let body = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">\
         <div data-mock-course-code=\"MOCK302\"></div></body>"
    );
    assert_layout(parse_attendance_history(&body, NOW));

    // Agreeing duplicates differing only in padding are one identity,
    // stored trimmed so it matches the cache-path key.
    let body = format!(
        "{MARKER}<body data-mock-course-code=\" MOCK301 \">\
         <div data-mock-course-code=\"MOCK301\"></div></body>"
    );
    let data = parse_attendance_history(&body, NOW).expect("agreeing identity parses");
    assert_eq!(data.course_code, "MOCK301");
}

#[test]
fn empty_popup_is_legitimate_unrecognised_body_is_failure() {
    // Recognised popup, zero rows: legitimately empty (a course with no
    // sessions yet), distinct from failure; the spec says so too.
    let data = parse_attendance_history(&page(""), NOW).expect("rowless popup parses");
    assert!(data.entries.is_empty());
    assert_eq!(data.course_code, "MOCK301");
    assert!((pagespec::ATTENDANCE_HISTORY.is_empty)(&data));
    assert_eq!(
        pagespec::ATTENDANCE_HISTORY.empty_policy,
        EmptyPolicy::LegitimatelyEmpty
    );

    // No mock marker = a body this parser does not recognise (today:
    // anything the real ERP returns) — typed drift, never silent empty,
    // even if it carries lookalike rows/identity.
    for body in [
        String::new(),
        "<html><body>login</body></html>".to_string(),
        format!(
            "<body data-mock-course-code=\"MOCK301\">{}</body>",
            row("2026-12-01", "PRESENT")
        ),
    ] {
        assert_layout(parse_attendance_history(&body, NOW));
    }
}

#[test]
fn row_order_and_duplicates_are_preserved_as_printed() {
    // Same date twice (two sessions) and out-of-order dates: the parser
    // neither sorts nor dedups — printed order is the data.
    let rows = [
        row("2026-12-03", "OD"),
        row("2026-12-01", "PRESENT"),
        row("2026-12-01", "PRESENT"),
        row("2026-12-02", "ABSENT"),
    ]
    .concat();
    let data = parse_attendance_history(&page(&rows), NOW).expect("popup parses");
    let dates: Vec<&str> = data
        .entries
        .iter()
        .map(|entry| entry.date.as_str())
        .collect();
    assert_eq!(
        dates,
        ["2026-12-03", "2026-12-01", "2026-12-01", "2026-12-02"]
    );
}

#[test]
fn hostile_bodies_fail_typed_never_panic() {
    // Unterminated row tag, duplicate attribute on one row, and a row
    // kind that is not this page's (identity present, zero entries is
    // fine — but a drifted entry row must not parse as truth).
    assert_layout(parse_attendance_history(
        &page("<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\""),
        NOW,
    ));
    assert_layout(parse_attendance_history(
        &page(
            "<tr data-mock-row=\"attendance-entry\" data-date=\"2026-12-01\" \
             data-date=\"2026-12-02\" data-status=\"PRESENT\"></tr>",
        ),
        NOW,
    ));

    // Garbage around a recognised empty popup is inert text, not rows:
    // NULs, unicode, and lookalike markup in comments/scripts invent
    // no entries.
    let body = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">\
         \u{0}héllo <!-- <tr data-mock-row=\"attendance-entry\" \
         data-date=\"2026-12-01\" data-status=\"PRESENT\"> --> \
         <script>\"<tr data-mock-row=\\\"attendance-entry\\\">\"</script></body>"
    );
    let data = parse_attendance_history(&body, NOW).expect("inert garbage parses empty");
    assert!(data.entries.is_empty());

    // Row flood past the shared page budget is a typed refusal, not
    // unbounded allocation.
    let flood = row("2026-12-01", "PRESENT").repeat(10_001);
    assert_layout(parse_attendance_history(&page(&flood), NOW));
}
