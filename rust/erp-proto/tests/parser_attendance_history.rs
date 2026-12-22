//! Contract tests for the `attendance_history` popup parser alone.
//! UNVERIFIED shape: the 22 Dec 2026 real check
//! (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md) never opened the course-code
//! popup, so Date / Slot+type / Status PRESENT/ABSENT/OD and every
//! header/identity variant below are assumed, not captured. Treat a
//! pass here as "parser does what we guessed", never as ERP truth.
//!
//! Two extraction paths: a real HTML table anchored by its Date /
//! Slot / Status header row (real-shape fixtures below, invented
//! values — no captured ERP page, no personal data), with the mock
//! fixture format as fallback only when no table anchors.
//!
//! Pins: identity is required/trimmed/control-free and never
//! conflicting, Date+Status are required per row, Slot/session-type/
//! course-name absent-or-blank is `None` (never invented), unknown
//! status labels stay verbatim as `Other`, a recognised-but-rowless
//! popup is legitimately empty while an unrecognised body is a layout
//! error, anchored-table drift is loud (never a mock fallback), and
//! hostile bodies fail typed — never panic, never silent wrong data.
//! No payment surface exists on this page.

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

    // No mock marker and no header-anchored table = a body this
    // parser does not recognise — typed drift, never silent empty,
    // even if it carries lookalike mock rows/identity.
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

// ---------------------------------------------------------------------
// Real-shape HTML table (header anchor), invented values
// ---------------------------------------------------------------------

fn real_table(rows: &str) -> String {
    format!(
        "<table><thead><tr><th>Sr. No.</th><th>Date</th><th>Slot+Type</th>\
         <th>Status</th></tr></thead><tbody>{rows}</tbody></table>"
    )
}

fn real_page(rows: &str) -> String {
    format!(
        "<html><body><h3>MOCK301 - Mock Data Structures</h3>{}</body></html>",
        real_table(rows)
    )
}

fn real_row(sr: u32, date: &str, slot: &str, status: &str) -> String {
    format!("<tr><td>{sr}</td><td>{date}</td><td>{slot}</td><td>{status}</td></tr>")
}

#[test]
fn real_table_header_anchor_parses_recon_columns() {
    // A summary table before the popup table (no Date/Slot/Status
    // header) must not anchor; badge spans and entities are text.
    let body = format!(
        "<html><body><table><tr><th>Course</th><th>Total</th><th>Present</th></tr>\
         <tr><td>MOCK999</td><td>40</td><td>30</td></tr></table>\
         <h3>MOCK301 - Mock Data &amp; Structures</h3>{}</body></html>",
        real_table(
            &[
                real_row(
                    1,
                    "01-12-2026",
                    "09:00-10:00 (Theory)",
                    "<span class=\"badge\">PRESENT</span>"
                ),
                real_row(2, "02/12/2026", "09:00-10:00 (Theory)", "ABSENT"),
                real_row(3, "03-Dec-2026", "11:00-01:00 (Lab)", "OD"),
            ]
            .concat()
        )
    );
    let data = parse_attendance_history(&body, NOW).expect("real table parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name.as_deref(), Some("Mock Data & Structures"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.entries.len(), 3);
    let dates: Vec<&str> = data.entries.iter().map(|e| e.date.as_str()).collect();
    assert_eq!(dates, ["2026-12-01", "2026-12-02", "2026-12-03"]);
    let statuses: Vec<AttendanceStatus> = data.entries.iter().map(|e| e.status).collect();
    assert_eq!(
        statuses,
        [
            AttendanceStatus::Present,
            AttendanceStatus::Absent,
            AttendanceStatus::Od
        ]
    );
    assert_eq!(data.entries[0].slot.as_deref(), Some("09:00-10:00"));
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Theory"));
    assert_eq!(data.entries[2].slot.as_deref(), Some("11:00-01:00"));
    assert_eq!(data.entries[2].session_type.as_deref(), Some("Lab"));
    assert_eq!(data.entries[2].label.as_deref(), Some("OD"));
    assert!(!(pagespec::ATTENDANCE_HISTORY.is_empty)(&data));
}

#[test]
fn real_table_column_order_header_variants_and_separate_type() {
    // Columns in any order, header wording variants, a separate Type
    // column (slot then rides verbatim), a title row above the header,
    // a repeated header mid-table, and omitted </td>/</tr>.
    let body = "<html><body><p>Course Code: MOCK301</p><table>\
        <tr><td colspan=\"4\">Attendance History</td></tr>\
        <tr><td>Attendance Status</td><td>Session Type</td>\
        <td>Attendance Date</td><td>Time Slot</td></tr>\
        <tr><td>PRESENT</td><td>Lab</td><td>01-12-2026</td>\
        <td>09:00-10:00 (Theory)</td></tr>\
        <tr><td>Attendance Status</td><td>Session Type</td>\
        <td>Attendance Date</td><td>Time Slot</td></tr>\
        <tr><td>absent<td><td>02-12-2026<td>09:00-10:00\
        </table></body></html>";
    let data = parse_attendance_history(body, NOW).expect("reordered table parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name, None);
    assert_eq!(data.entries.len(), 2);
    assert_eq!(data.entries[0].date, "2026-12-01");
    assert_eq!(data.entries[0].status, AttendanceStatus::Present);
    // Separate Type column wins; the slot cell is not re-split.
    assert_eq!(
        data.entries[0].slot.as_deref(),
        Some("09:00-10:00 (Theory)")
    );
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Lab"));
    assert_eq!(data.entries[1].status, AttendanceStatus::Absent);
    assert_eq!(data.entries[1].label.as_deref(), Some("absent"));
    assert_eq!(data.entries[1].session_type, None);
}

#[test]
fn real_identity_shapes() {
    let one = real_row(1, "01-12-2026", "09:00-10:00", "PRESENT");
    // Label/value identity table above the popup table.
    let body = format!(
        "<table><tr><td>Course Code</td><td>MOCK301</td></tr>\
         <tr><td>Course Name</td><td>Mock Data Structures</td></tr></table>{}",
        real_table(&one)
    );
    let data = parse_attendance_history(&body, NOW).expect("label cells parse");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.course_name.as_deref(), Some("Mock Data Structures"));

    // Hidden form field carrying the code; no name printed anywhere.
    let body = format!(
        "<form><input type=\"hidden\" name=\"course_code\" value=\"MOCK302\"></form>{}",
        real_table(&one)
    );
    let data = parse_attendance_history(&body, NOW).expect("hidden field parses");
    assert_eq!(data.course_code, "MOCK302");
    assert_eq!(data.course_name, None);

    // Title-first heading, and a Course: label line.
    let body = format!(
        "<h3>Attendance History - MOCK303 (Mock Networks)</h3>{}",
        real_table(&one)
    );
    let data = parse_attendance_history(&body, NOW).expect("title heading parses");
    assert_eq!(data.course_code, "MOCK303");
    assert_eq!(data.course_name.as_deref(), Some("Mock Networks"));

    let body = format!(
        "<p>Course: MOCK304 - Mock Operating Systems</p>{}",
        real_table(&one)
    );
    let data = parse_attendance_history(&body, NOW).expect("course label parses");
    assert_eq!(data.course_code, "MOCK304");
    assert_eq!(data.course_name.as_deref(), Some("Mock Operating Systems"));

    // data-course-code attribute plus an explicit name label.
    let body = format!(
        "<div data-course-code=\"MOCK305\"><p>Course Name: Mock Compilers</p>{}</div>",
        real_table(&one)
    );
    let data = parse_attendance_history(&body, NOW).expect("attribute identity parses");
    assert_eq!(data.course_code, "MOCK305");
    assert_eq!(data.course_name.as_deref(), Some("Mock Compilers"));
}

#[test]
fn real_empty_table_is_legitimately_empty() {
    for rows in [
        String::new(),
        "<tr><td colspan=\"4\">No records found</td></tr>".to_string(),
        "<tr><td colspan=\"4\">No attendance data available</td></tr>".to_string(),
    ] {
        let data = parse_attendance_history(&real_page(&rows), NOW)
            .expect("rowless anchored table parses");
        assert!(data.entries.is_empty());
        assert_eq!(data.course_code, "MOCK301");
        assert!((pagespec::ATTENDANCE_HISTORY.is_empty)(&data));
    }
}

#[test]
fn real_missing_or_conflicting_identity_is_drift() {
    let one = real_row(1, "01-12-2026", "09:00-10:00", "PRESENT");
    // Anchored table, no identity anywhere: loud, never filed under
    // no course and never rescued by guessing.
    assert_layout(parse_attendance_history(&real_table(&one), NOW));
    // Two different codes (heading vs label, attribute vs label).
    let body = format!(
        "<h3>MOCK301 - Mock Data Structures</h3><p>Course Code: MOCK302</p>{}",
        real_table(&one)
    );
    assert_layout(parse_attendance_history(&body, NOW));
    let body = format!(
        "<div data-course-code=\"MOCK302\"></div><p>Course Code: MOCK301</p>{}",
        real_table(&one)
    );
    assert_layout(parse_attendance_history(&body, NOW));
    // A code label with no usable value, and a junk code attribute.
    let body = format!("<p>Course Code:</p>{}", real_table(&one));
    assert_layout(parse_attendance_history(&body, NOW));
    let body = format!("<div data-course-code=\"!!!\"></div>{}", real_table(&one));
    assert_layout(parse_attendance_history(&body, NOW));
    // Agreeing identity repeated (heading + label) is one identity.
    let data = parse_attendance_history(
        &format!(
            "<h3>MOCK301 - Mock Data Structures</h3><p>Course Code: MOCK301</p>{}",
            real_table(&one)
        ),
        NOW,
    )
    .expect("agreeing identity parses");
    assert_eq!(data.course_code, "MOCK301");
}

#[test]
fn real_row_drift_is_loud_never_fallback() {
    for rows in [
        real_row(1, "", "09:00-10:00", "PRESENT"),
        real_row(1, "01-12-2026", "09:00-10:00", "  "),
        // A good row does not rescue a drifted one after it.
        [
            real_row(1, "01-12-2026", "09:00-10:00", "PRESENT"),
            real_row(2, "02-12-2026", "09:00-10:00", ""),
        ]
        .concat(),
        // Short rows: lone date, and date+slot with Status cut off.
        "<tr><td>1</td><td>01-12-2026</td></tr>".to_string(),
        "<tr><td>1</td><td>01-12-2026</td><td>09:00-10:00</td></tr>".to_string(),
    ] {
        assert_layout(parse_attendance_history(&real_page(&rows), NOW));
    }
    // Duplicate anchor column: ambiguous, never first-wins.
    let body = "<h3>MOCK301 - Mock</h3><table><tr><th>Date</th><th>Date</th>\
        <th>Slot</th><th>Status</th></tr>\
        <tr><td>01-12-2026</td><td>01-12-2026</td><td>09:00</td><td>PRESENT</td></tr></table>";
    assert_layout(parse_attendance_history(body, NOW));
    // Truncated inside the anchored table.
    let body = "<h3>MOCK301 - Mock</h3><table><tr><th>Date</th><th>Slot</th><th>Status</th></tr>\
         <tr><td>01-12-2026</td><td>09:00</td><td>PRESENT</td></tr><tr"
        .to_string();
    assert_layout(parse_attendance_history(&body, NOW));
    // Row flood past the shared cap is a typed refusal.
    let flood = real_row(1, "01-12-2026", "09:00-10:00", "PRESENT").repeat(10_001);
    assert_layout(parse_attendance_history(&real_page(&flood), NOW));
}

#[test]
fn real_status_and_date_verbatim_fallbacks() {
    let rows = [
        real_row(1, "2026-12-01", "-", "P"),
        real_row(2, "Dec 02, 2026", "NA", "A"),
        real_row(3, "03-12-26", "", "On Duty"),
        real_row(4, "Tue, 01-12-2026", "09:00-10:00", "HOLIDAY"),
        // Invalid calendar day and unparseable date ride verbatim,
        // never normalised into a guessed day.
        real_row(5, "31-02-2026", "09:00-10:00", "PRESENT."),
        real_row(6, "Someday", "09:00-10:00", "present"),
    ]
    .concat();
    let data = parse_attendance_history(&real_page(&rows), NOW).expect("verbatim rows parse");
    let dates: Vec<&str> = data.entries.iter().map(|e| e.date.as_str()).collect();
    assert_eq!(
        dates,
        [
            "2026-12-01",
            "2026-12-02",
            "2026-12-03",
            "2026-12-01",
            "31-02-2026",
            "Someday"
        ]
    );
    let statuses: Vec<AttendanceStatus> = data.entries.iter().map(|e| e.status).collect();
    assert_eq!(
        statuses,
        [
            AttendanceStatus::Present,
            AttendanceStatus::Absent,
            AttendanceStatus::Od,
            AttendanceStatus::Other,
            AttendanceStatus::Other,
            AttendanceStatus::Present,
        ]
    );
    assert_eq!(data.entries[3].label.as_deref(), Some("HOLIDAY"));
    assert_eq!(data.entries[4].label.as_deref(), Some("PRESENT."));
    // Placeholder/absent slot is None, never invented.
    assert_eq!(data.entries[0].slot, None);
    assert_eq!(data.entries[1].slot, None);
    assert_eq!(data.entries[2].slot, None);
    assert_eq!(data.entries[2].session_type, None);
}

#[test]
fn real_slot_type_split_shapes() {
    let rows = [
        real_row(1, "01-12-2026", "09:00-10:00 (Theory)", "PRESENT"),
        real_row(2, "02-12-2026", "Slot 3 - Lab", "PRESENT"),
        real_row(3, "03-12-2026", "09:00-10:00 / Practical", "PRESENT"),
        real_row(4, "04-12-2026", "09:00-10:00 Tutorial", "PRESENT"),
        real_row(5, "05-12-2026", "09:00-10:00", "PRESENT"),
        // Parenthesised non-type and a plain named slot ride verbatim.
        real_row(6, "06-12-2026", "09:00-10:00 (Room 4)", "PRESENT"),
        real_row(7, "07-12-2026", "Morning", "PRESENT"),
    ]
    .concat();
    let data = parse_attendance_history(&real_page(&rows), NOW).expect("slot shapes parse");
    let slots: Vec<(Option<&str>, Option<&str>)> = data
        .entries
        .iter()
        .map(|e| (e.slot.as_deref(), e.session_type.as_deref()))
        .collect();
    assert_eq!(
        slots,
        [
            (Some("09:00-10:00"), Some("Theory")),
            (Some("Slot 3"), Some("Lab")),
            (Some("09:00-10:00"), Some("Practical")),
            (Some("09:00-10:00"), Some("Tutorial")),
            (Some("09:00-10:00"), None),
            (Some("09:00-10:00 (Room 4)"), None),
            (Some("Morning"), None),
        ]
    );

    // A nested table inside the slot cell contributes its text, not
    // phantom rows.
    let rows = "<tr><td>1</td><td>01-12-2026</td>\
        <td><table><tr><td>09:00-10:00</td><td>Theory</td></tr></table></td>\
        <td>PRESENT</td></tr>";
    let data = parse_attendance_history(&real_page(rows), NOW).expect("nested cell parses");
    assert_eq!(data.entries.len(), 1);
    assert_eq!(data.entries[0].slot.as_deref(), Some("09:00-10:00"));
    assert_eq!(data.entries[0].session_type.as_deref(), Some("Theory"));
}

#[test]
fn real_banner_total_and_footer_rows_are_not_sessions() {
    let body = "<h3>MOCK301 - Mock Data Structures</h3><table>\
        <thead><tr><th>Date</th><th>Slot</th><th>Status</th></tr></thead>\
        <tfoot><tr><td>Total</td><td>2</td><td>1</td></tr></tfoot>\
        <tbody><tr><td colspan=\"3\">December 2026</td></tr>\
        <tr><td>01-12-2026</td><td>09:00-10:00</td><td>PRESENT</td></tr>\
        <tr><td>Total</td><td></td><td>1</td></tr>\
        <tr><td>02-12-2026</td><td>09:00-10:00</td><td>ABSENT</td></tr>\
        </tbody></table>";
    let data = parse_attendance_history(body, NOW).expect("banner/total rows skipped");
    assert_eq!(data.entries.len(), 2);
    assert_eq!(data.entries[0].status, AttendanceStatus::Present);
    assert_eq!(data.entries[1].status, AttendanceStatus::Absent);
}

#[test]
fn mock_fallback_only_when_no_table_anchors() {
    // A real-shaped table inside a comment or script is text: the
    // mock body still parses through the fallback. The marker
    // still opens the body (the fixture format's documented shape:
    // a marker buried after other markup is page text, never a
    // licence to serve mock rows), so the decoy sits between the
    // marker and the mock rows.
    let decoy = "<!-- <table><tr><th>Date</th><th>Slot</th><th>Status</th></tr>\
        <tr><td>01-12-2026</td><td>09:00</td><td>ABSENT</td></tr></table> -->\
        <script>\"<table><tr><th>Date</th><th>Slot</th><th>Status</th></tr>\"</script>";
    let body = format!(
        "{MARKER}{decoy}<body data-mock-course-code=\"MOCK301\">{}</body>",
        row("2026-12-01", "PRESENT")
    );
    let data = parse_attendance_history(&body, NOW).expect("mock fallback parses");
    assert_eq!(data.course_code, "MOCK301");
    assert_eq!(data.entries.len(), 1);
    assert_eq!(data.entries[0].status, AttendanceStatus::Present);

    // An anchored real table wins over mock rows on the same body;
    // sources are never mixed.
    let body = format!(
        "{}{}",
        page(&row("2026-12-01", "ABSENT")),
        real_page(&real_row(1, "02-12-2026", "09:00-10:00", "OD"))
    );
    let data = parse_attendance_history(&body, NOW).expect("real table wins");
    assert_eq!(data.entries.len(), 1);
    assert_eq!(data.entries[0].date, "2026-12-02");
    assert_eq!(data.entries[0].status, AttendanceStatus::Od);

    // Date+Status without a Slot column does not anchor (some other
    // page's table), and with no mock marker it is a layout error.
    let body = "<h3>MOCK301 - Mock</h3><table><tr><th>Date</th><th>Status</th></tr>\
        <tr><td>01-12-2026</td><td>PRESENT</td></tr></table>";
    assert_layout(parse_attendance_history(body, NOW));

    // Anchored table but identity only in mock attributes: real rows
    // are never filed under a mock identity.
    let body = format!(
        "{MARKER}<body data-mock-course-code=\"MOCK301\">{}</body>",
        real_table(&real_row(1, "01-12-2026", "09:00-10:00", "PRESENT"))
    );
    assert_layout(parse_attendance_history(&body, NOW));
}
