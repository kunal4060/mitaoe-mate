//! Feedback parser contract tests (Academic → Student Feedback Form,
//! read side only; submitting feedback is a write and never happens
//! here). The menu items exist (Student Course Feedback /
//! Feedback Submission, 22 Dec 2026 capture) but no feedback table
//! shape was captured: the generic header anchor below is an
//! assumption, columns unverified beyond status, so rows are
//! generic label/value pairs
//! keyed by the printed headers with `Status` lifted out when
//! present. Real HTML is anchored on header text; the mock fixture
//! format is the fallback for marker-carrying bodies. These tests
//! pin: verbatim fields, absent status = `None` (never invented),
//! legitimately-empty vs unrecognised-layout, no stored href/hidden
//! field/control value, and panic-free drift errors.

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
        other => panic!("expected feedback layout error for {html:?}, got {other:?}"),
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
    // No mock marker and no anchored feedback header: a drifted or
    // session-expired page must fail loudly, never parse as "no
    // feedback pending".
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
    let data = parse_feedback(
        &format!(
            "{MARKER}\u{0}\u{1f600}<<<>>>{}",
            row("Course=é;Status=Pending")
        ),
        NOW,
    )
    .expect("unicode row parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("é"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn oversized_body_is_refused_not_scanned() {
    let huge = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
    assert_layout_error(&huge);
}

#[test]
fn row_flood_hits_the_page_cap() {
    let html = page(&row("Course=MOCK301;Status=Pending").repeat(10_001));
    assert_layout_error(&html);
}

// ---------------------------------------------------------------------------
// Real HTML table shape (generic header anchor, no mock marker).
// ---------------------------------------------------------------------------

fn real_page(body: &str) -> String {
    format!("<html><head><title>Student Feedback Form</title></head><body>{body}</body></html>")
}

#[test]
fn real_table_parses_through_page_chrome_without_storing_secrets() {
    // ASP.NET-shaped page: nav table, viewstate hidden field, grid
    // with an Action submit link per row. Only rendered labelled
    // cell text may be stored — never the token, href or affordance.
    let html = real_page(
        "<table><tr><td>Home</td><td>Academic</td></tr></table>\
         <form method=\"post\">\
         <input type=\"hidden\" name=\"__VIEWSTATE\" value=\"SECRETTOKEN\">\
         <table id=\"ctl00_ContentPlaceHolder1_gvFeedback\">\
         <tr><th>Sr. No.</th><th>Course Code</th><th>Course Name</th>\
         <th>Faculty Name</th><th>Status</th><th>Action</th></tr>\
         <tr><td>1</td><td>MOCK301</td><td>Mock Data Structures</td>\
         <td>Mock Faculty One</td><td>Submitted</td>\
         <td><a href=\"FeedbackForm.aspx?enc=SESSIONHREF\">View</a></td></tr>\
         <tr><td>2</td><td>MOCK302</td><td>Mock Operating Systems</td>\
         <td>Mock Faculty Two</td><td>Pending</td>\
         <td><a href=\"FeedbackForm.aspx?enc=SESSIONHREF\">Give Feedback</a></td></tr>\
         </table></form>",
    );
    let data = parse_feedback(&html, NOW).expect("real feedback table parses");
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);
    assert_eq!(data.rows[0].status.as_deref(), Some("Submitted"));
    assert_eq!(data.rows[1].status.as_deref(), Some("Pending"));
    assert_eq!(data.rows[0].get("Course Code"), Some("MOCK301"));
    assert_eq!(data.rows[0].get("Faculty Name"), Some("Mock Faculty One"));
    assert_eq!(data.rows[0].get("Sr. No."), Some("1"));
    // Action column dropped; no field carries token/href/affordance.
    assert_eq!(data.rows[0].fields.len(), 5);
    for record in &data.rows {
        for field in &record.fields {
            assert!(
                !field.value.contains("SECRETTOKEN")
                    && !field.value.contains("SESSIONHREF")
                    && !field.value.contains("Give Feedback"),
                "stored field leaked page chrome: {field:?}"
            );
        }
    }
}

#[test]
fn real_header_anchor_tolerates_reorder_td_headers_and_qualifiers() {
    // Columns reordered, header printed as <td>, `Feedback Status`
    // canonicalised to `Status` for the lift, entities/nbsp/<br>
    // rendered as text.
    let html = real_page(
        "<table><tr><td>Feedback Status</td><td>Subject</td><td>Teacher</td></tr>\
         <tr><td>Pending</td><td>MOCK301<br>Data &amp; Structures</td>\
         <td>Mock&nbsp;Faculty</td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("reordered real table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
    assert_eq!(data.rows[0].get("Status"), Some("Pending"));
    assert_eq!(
        data.rows[0].get("Subject"),
        Some("MOCK301 Data & Structures")
    );
    assert_eq!(data.rows[0].get("Teacher"), Some("Mock Faculty"));
}

#[test]
fn real_course_faculty_table_without_status_column_is_none_not_invented() {
    let html = real_page(
        "<table><tr><th>Course</th><th>Faculty</th><th></th></tr>\
         <tr><td>MOCK301</td><td>Mock Faculty</td>\
         <td><input type=\"submit\" value=\"Give Feedback\"></td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("course/faculty table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 2);
}

#[test]
fn real_header_only_and_no_records_row_are_legitimately_empty() {
    let header = "<tr><th>Course</th><th>Status</th></tr>";
    let data = parse_feedback(&real_page(&format!("<table>{header}</table>")), NOW)
        .expect("header-only table parses");
    assert!(data.rows.is_empty());
    let data = parse_feedback(
        &real_page(&format!(
            "<table>{header}<tr><td colspan=\"2\">No records found</td></tr></table>"
        )),
        NOW,
    )
    .expect("no-records table parses");
    assert!(data.rows.is_empty());
}

#[test]
fn real_table_without_feedback_anchor_is_drift_not_empty() {
    // Some other grid, a question/rating submit form, and a lone
    // status widget are none of them the feedback listing.
    assert_layout_error(&real_page(
        "<table><tr><th>Name</th><th>City</th></tr>\
         <tr><td>Mock</td><td>Mock City</td></tr></table>",
    ));
    assert_layout_error(&real_page(
        "<table><tr><th>Sr. No.</th><th>Question</th><th>Rating</th></tr>\
         <tr><td>1</td><td>Mock question?</td><td>5</td></tr></table>",
    ));
    assert_layout_error(&real_page(
        "<table><tr><th>Status</th><th>Count</th></tr>\
         <tr><td>Pending</td><td>2</td></tr></table>",
    ));
}

#[test]
fn scripted_or_commented_table_does_not_invent_records() {
    let fake = "<table><tr><th>Course</th><th>Status</th></tr>\
                <tr><td>FAKE301</td><td>Submitted</td></tr></table>";
    assert_layout_error(&real_page(&format!("<script>var x = '{fake}';</script>")));
    assert_layout_error(&real_page(&format!("<!-- {fake} -->")));
    // The real table after the fake one is the one that parses.
    let html = real_page(&format!(
        "<script>var x = '{fake}';</script>\
         <table><tr><th>Course</th><th>Status</th></tr>\
         <tr><td>MOCK301</td><td>Pending</td></tr></table>"
    ));
    let data = parse_feedback(&html, NOW).expect("real table after script parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK301"));
}

#[test]
fn real_blank_and_conflicting_status_follow_the_mock_contract() {
    let html = real_page(
        "<table><tr><th>Course</th><th>Status</th><th>Feedback Status</th></tr>\
         <tr><td>MOCK301</td><td>Pending</td><td>Submitted</td></tr>\
         <tr><td>MOCK302</td><td></td><td></td></tr>\
         <tr><td>MOCK303</td><td>Window Closed</td><td>Window Closed</td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("status variants parse");
    assert_eq!(data.rows.len(), 3);
    // Conflicting duplicate status columns: withheld, both kept.
    assert_eq!(data.rows[0].status, None);
    assert_eq!(data.rows[0].fields.len(), 3);
    // Blank status: None, row survives on its course.
    assert_eq!(data.rows[1].status, None);
    assert_eq!(data.rows[1].get("Course"), Some("MOCK302"));
    // Agreeing duplicates lift; unseen vocabulary kept verbatim.
    assert_eq!(data.rows[2].status.as_deref(), Some("Window Closed"));
}

#[test]
fn real_rows_keep_order_duplicates_and_second_grid() {
    // Theory grid, then a lab grid with its own headers, then an
    // unrelated table whose rows must not mix in. A repeated header
    // and a blank spacer row inside the first grid are not records.
    let html = real_page(
        "<table><tr><th>Course</th><th>Status</th></tr>\
         <tr><td>MOCK302</td><td>Pending</td></tr>\
         <tr><td></td><td></td></tr>\
         <tr><th>Course</th><th>Status</th></tr>\
         <tr><td>MOCK302</td><td>Pending</td></tr></table>\
         <table><tr><th>Subject</th><th>Faculty</th><th>Status</th></tr>\
         <tr><td>MOCK301L</td><td>Mock Faculty</td><td>Submitted</td></tr></table>\
         <table><tr><th>Name</th><th>City</th></tr>\
         <tr><td>Mock</td><td>Mock City</td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("two grids parse");
    assert_eq!(data.rows.len(), 3);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK302"));
    assert_eq!(data.rows[1].get("Course"), Some("MOCK302"));
    assert_eq!(data.rows[2].get("Subject"), Some("MOCK301L"));
    assert_eq!(data.rows[2].status.as_deref(), Some("Submitted"));
}

#[test]
fn real_mismatched_or_blank_labelled_row_is_drift() {
    let header = "<tr><th>Course</th><th>Faculty</th><th>Status</th></tr>";
    // Short row: columns cannot be guessed.
    assert_layout_error(&real_page(&format!(
        "<table>{header}<tr><td>MOCK301</td><td>Pending</td></tr></table>"
    )));
    // Unknown full-width message row is not a silent empty.
    assert_layout_error(&real_page(&format!(
        "<table>{header}<tr><td colspan=\"3\">Session expired</td></tr></table>"
    )));
    // Data only in the dropped Action column is a blank record.
    assert_layout_error(&real_page(
        "<table><tr><th>Course</th><th>Status</th><th>Action</th></tr>\
         <tr><td></td><td></td><td>Give Feedback</td></tr></table>",
    ));
}

#[test]
fn real_select_textarea_and_input_follow_rendered_text_only() {
    // Selected option is the rendered status; unselected choices,
    // radio/hidden values are not data. Textarea remarks are text.
    let html = real_page(
        "<table><tr><th>Course</th><th>Status</th><th>Remarks</th></tr>\
         <tr><td>MOCK301<input type=\"hidden\" value=\"SECRETTOKEN\"></td>\
         <td><select name=\"status\"><option value=\"\">--Select--</option>\
         <option value=\"P\" selected>Pending</option>\
         <option value=\"S\">Submitted</option></select></td>\
         <td><textarea name=\"remarks\">Mock remarks</textarea></td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("form-control cells parse");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
    assert_eq!(data.rows[0].get("Course"), Some("MOCK301"));
    assert_eq!(data.rows[0].get("Remarks"), Some("Mock remarks"));
}

#[test]
fn real_colspan_header_stores_spanned_value_once() {
    let html = real_page(
        "<table><tr><th colspan=\"2\">Course</th><th>Status</th></tr>\
         <tr><td colspan=\"2\">MOCK301 Mock Structures</td><td>Pending</td></tr></table>",
    );
    let data = parse_feedback(&html, NOW).expect("colspan table parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].fields.len(), 2);
    assert_eq!(data.rows[0].get("Course"), Some("MOCK301 Mock Structures"));
    assert_eq!(data.rows[0].status.as_deref(), Some("Pending"));
}

#[test]
fn real_hostile_input_errors_without_panic() {
    // Control character in a stored cell.
    assert_layout_error(&real_page(
        "<table><tr><th>Course</th><th>Status</th></tr>\
         <tr><td>MOCK\u{0}301</td><td>Pending</td></tr></table>",
    ));
    // Oversized cell is refused, never truncated into the cache.
    let big = "x".repeat(70 * 1024);
    assert_layout_error(&real_page(&format!(
        "<table><tr><th>Course</th><th>Status</th></tr>\
         <tr><td>{big}</td><td>Pending</td></tr></table>"
    )));
    // Truncated markup after a valid header with a partial row is
    // drift: accepting it as header-only empty would silently drop
    // the printed row from the cache.
    assert_layout_error(&real_page(
        "<table><tr><th>Course</th><th>Status</th></tr><tr><td>MOCK301",
    ));
}

#[test]
fn real_row_flood_hits_the_page_cap() {
    let row = "<tr><td>MOCK301</td><td>Pending</td></tr>";
    let html = real_page(&format!(
        "<table><tr><th>Course</th><th>Status</th></tr>{}</table>",
        row.repeat(10_001)
    ));
    assert_layout_error(&html);
}
