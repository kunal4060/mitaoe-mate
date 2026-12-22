//! Feedback parser contract tests (Academic → Student Feedback Form,
//! read side only; submitting feedback is a write and never happens
//! here). Recon verified the form table exists; its columns are
//! unverified, so rows are generic label/value pairs with `Status`
//! lifted out when present. These tests pin: verbatim fields, absent
//! status = `None` (never invented), legitimately-empty vs
//! unrecognised-layout, and panic-free drift errors.

use erp_proto::error::ErpError;
use erp_proto::parsers::feedback::{self, parse_feedback};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn page(rows: &str) -> String {
    format!("{MARKER}<html><body><table>{rows}</table></body></html>")
}

fn row(fields: &str) -> String {
    format!("<tr data-mock-row=\"feedback-row\" data-fields=\"{fields}\"></tr>")
}

fn assert_layout_error(html: &str) {
    match parse_feedback(html, NOW) {
        Err(ErpError::UnrecognisedLayout { page, .. }) => assert_eq!(page, "feedback"),
        other => panic!("expected feedback layout error, got {other:?}"),
    }
}

#[test]
fn fixture_rows_parse_verbatim_with_status_lifted() {
    let data = parse_feedback(include_str!("../fixtures/feedback.html"), NOW)
        .expect("mock feedback parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].status.as_deref(), Some("Submitted"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Pending"));
    // Every field, status included, stays in `fields` verbatim.
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(
        data.rows[0].get("Course"),
        Some("MOCK301 Mock Data Structures")
    );
    assert_eq!(data.rows[0].get("Status"), Some("Submitted"));
    assert_eq!(
        data.rows[1].get("course"),
        Some("MOCK302 Mock Operating Systems")
    );
}

#[test]
fn page_name_matches_pagespec_contract() {
    assert_eq!(feedback::PAGE, "feedback");
}

#[test]
fn recognised_page_with_no_rows_is_legitimately_empty() {
    let data = parse_feedback(&page(""), NOW).expect("empty feedback page parses");
    assert!(data.rows.is_empty());
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn unrecognised_layout_is_failure_not_empty() {
    // No mock marker: a real/drifted page must fail loudly, never
    // parse as "no feedback pending".
    assert_layout_error("");
    assert_layout_error("<html><body><table></table></body></html>");
    assert_layout_error(&row("Course=MOCK301;Status=Pending")); // rows, no marker
    assert_layout_error("Student Feedback Form — session expired, please login");
}

#[test]
fn absent_status_is_none_never_invented() {
    let data = parse_feedback(&page(&row("Course=MOCK301;Faculty=Mock Name")), NOW)
        .expect("row without status parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Faculty"), Some("Mock Name"));
}

#[test]
fn blank_status_is_none_but_row_survives_on_real_fields() {
    let data = parse_feedback(&page(&row("Course=MOCK301;Status=  ")), NOW)
        .expect("blank status with real course parses");
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK301"));
}

#[test]
fn conflicting_status_is_withheld_not_first_wins() {
    let data = parse_feedback(
        &page(&row("Course=MOCK301;Status=Pending;Status=Submitted")),
        NOW,
    )
    .expect("conflicting status row parses");
    assert_eq!(data.rows[0].status, None);
    // Both fields stay verbatim; nothing is silently dropped.
    assert_eq!(data.rows[0].fields.len(), 3);
}

#[test]
fn agreeing_duplicate_status_and_label_casing_and_padding() {
    let data = parse_feedback(
        &page(&row("Course=MOCK301; status = Pending ;STATUS=Pending")),
        NOW,
    )
    .expect("agreeing duplicate status parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn unknown_status_text_is_kept_verbatim_not_mapped() {
    // Columns/status vocabulary unverified: no enum invention.
    let data = parse_feedback(&page(&row("Course=MOCK301;Status=Window Closed")), NOW)
        .expect("unseen status text parses");
    assert_eq!(data.rows[0].status.as_deref(), Some("Window Closed"));
}

#[test]
fn blank_only_row_is_drift_not_a_record() {
    assert_layout_error(&page(&row("Status=;Course=  ")));
    assert_layout_error(&page("<tr data-mock-row=\"feedback-row\"></tr>"));
    assert_layout_error(&page(&row("")));
}

#[test]
fn malformed_generic_fields_are_drift() {
    assert_layout_error(&page(&row("CourseMOCK301;Status=Pending"))); // no '='
    assert_layout_error(&page(&row("=MOCK301;Status=Pending"))); // empty label
}

#[test]
fn value_containing_equals_and_entities_survive() {
    let data = parse_feedback(
        &page(&row("Course=MOCK301;Note=a=b &amp; c;Status=Pending")),
        NOW,
    )
    .expect("equals/entities in value parse");
    assert_eq!(data.rows[0].get("Note"), Some("a=b & c"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn other_row_kinds_are_ignored_not_mixed_in() {
    let html = page(&format!(
        "<tr data-mock-row=\"grievance-row\" data-fields=\"Status=Open\"></tr>{}",
        row("Course=MOCK301;Status=Pending")
    ));
    let data = parse_feedback(&html, NOW).expect("mixed kinds parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK301"));
}

#[test]
fn duplicate_rows_are_preserved_not_deduped() {
    let html = page(&format!(
        "{}{}",
        row("Course=MOCK301;Status=Pending"),
        row("Course=MOCK301;Status=Pending")
    ));
    let data = parse_feedback(&html, NOW).expect("duplicate rows parse");
    assert_eq!(data.rows.len(), 2);
}

#[test]
fn row_order_is_page_order() {
    let html = page(&format!(
        "{}{}{}",
        row("Course=MOCK303;Status=Pending"),
        row("Course=MOCK301;Status=Submitted"),
        row("Course=MOCK302;Status=Pending")
    ));
    let data = parse_feedback(&html, NOW).expect("ordered rows parse");
    let courses: Vec<Option<&str>> = data.rows.iter().map(|r| r.get("Course")).collect();
    assert_eq!(courses, [Some("MOCK303"), Some("MOCK301"), Some("MOCK302")]);
}

#[test]
fn hostile_and_truncated_input_errors_without_panic() {
    // Unterminated row tag / quote.
    assert_layout_error(&format!(
        "{MARKER}<tr data-mock-row=\"feedback-row\" data-fields=\"Course=MOCK301\""
    ));
    assert_layout_error(&format!(
        "{MARKER}<tr data-mock-row=\"feedback-row\" data-fields=\"Course=MOCK301>"
    ));
    // Duplicate attribute on one row is ambiguous, never first-wins.
    assert_layout_error(&page(
        "<tr data-mock-row=\"feedback-row\" data-fields=\"Course=MOCK301\" \
         data-fields=\"Course=MOCK302\"></tr>",
    ));
    // NULs / unicode / stray markup: no panic, whatever the verdict.
    let _ = parse_feedback(
        &format!(
            "{MARKER}\u{0}\u{1f600}<<<>>>{}",
            row("Course=é;Status=Pending")
        ),
        NOW,
    )
    .expect("unicode row parses");
}

#[test]
fn oversized_body_is_refused_not_scanned() {
    let huge = format!("{MARKER}{}", "x".repeat(4 * 1024 * 1024));
    assert_layout_error(&huge);
}

#[test]
fn row_flood_hits_the_page_cap() {
    let html = page(&row("Course=MOCK301;Status=Pending").repeat(10_001));
    assert_layout_error(&html);
}
