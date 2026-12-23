//! Admit Card table parser contracts.
//!
//! Real structure captured 22 Dec 2026
//! (`docs/REAL-STRUCTURE-ANALYSIS-22DEC.md`): Examination > ADMIT
//! CARD, heading `Exam Hall Ticket`, headers exactly
//! `[Session | Registration Type | Semester | Course | Exam Type |
//! Download]`, two rows (Sem I, Sem III), a `Hall Ticket` link in
//! the Download cell. There is no Seat No column — the old recon
//! assumption is removed, and `seat_no`/`course_code` stay `None`
//! on the real path, never invented. These tests pin: the heading
//! + exact-header anchor (the six headers in order, no synonyms,
//!   no reordering, no extra data column; extra payment/personal
//!   columns beside them are stripped, never stored), verbatim
//!   Session/Registration Type/Semester/Course/
//!   Exam Type, download availability without ever storing the href,
//!   headers-only as the only empty state (empty-state wording was
//!   not captured, so no guessed wording anchors), and no
//!   exam-fee/payment or personal field ever reaching the payload
//!   (payment is permanently out of the app — the card document is a
//!   host download, never parsed).
//!
//! The mock-fixture tests pin the invented `data-*` fallback
//! contract (its `data-seat-no` is fixture-only) until redacted
//! real captures replace it. All values are invented; no real
//! student data.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::admit_card::{self, parse_admit_card};
use erp_proto::types::{AdmitCardData, LabelValue};

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) -> String {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "admit_card", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for admit_card, got {other:?}"),
    }
}

fn row(attrs: &str) -> String {
    format!("{MARKER}<tr data-mock-row=\"admit-card-row\" {attrs}></tr>")
}

#[test]
fn fixture_is_the_mock_empty_state() {
    let data = parse_admit_card(include_str!("../fixtures/admit_card.html"), NOW)
        .expect("empty admit card parses");
    assert!(data.rows.is_empty());
    assert!(!data.download_available);
    assert_eq!(data.fetched_at_unix, NOW);
    assert!(pagespec::ADMIT_CARD.is_empty(&data));
    assert_eq!(admit_card::PAGE, "admit_card");
    assert_eq!(pagespec::ADMIT_CARD.name, admit_card::PAGE);
}

#[test]
fn issued_row_parses_typed_fields_and_preserves_extra_in_order() {
    let html = format!(
        "{MARKER}<body data-mock-download-available=\"true\">\
         <tr data-mock-row=\"admit-card-row\" data-code=\"MOCK301\" \
         data-course=\"Mock Data Structures\" data-exam=\"Mock End Semester\" \
         data-seat-no=\"M-42\" \
         data-fields=\"Centre=Mock Hall;Regular/Backlog=Regular\"></tr></body>"
    );
    let data = parse_admit_card(&html, NOW).expect("issued admit card parses");
    assert!(data.download_available);
    assert_eq!(data.rows.len(), 1);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code.as_deref(), Some("MOCK301"));
    assert_eq!(parsed.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(parsed.exam_name.as_deref(), Some("Mock End Semester"));
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Centre".to_string(),
                value: "Mock Hall".to_string(),
            },
            LabelValue {
                label: "Regular/Backlog".to_string(),
                value: "Regular".to_string(),
            },
        ]
    );
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));

    // Cache JSON round-trips exactly; no payment-shaped key exists.
    let json = serde_json::to_string(&data).expect("serializes");
    let back: AdmitCardData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
    let lower = json.to_ascii_lowercase();
    for banned in ["payment", "pay_now", "fee", "gateway", "checkout"] {
        assert!(
            !lower.contains(banned),
            "cache JSON carries {banned}: {json}"
        );
    }
}

#[test]
fn absent_and_blank_optionals_stay_none_never_invented() {
    // Seat No alone is a complete mock row; the other columns stay
    // `None`, not defaulted. (Fixture-only: the real page prints
    // no seat column at all.)
    let data = parse_admit_card(&row("data-seat-no=\"M-42\""), NOW).expect("seat-only parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code, None);
    assert_eq!(parsed.course_name, None);
    assert_eq!(parsed.exam_name, None);
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
    assert!(parsed.extra.is_empty());
    assert!(!data.download_available, "absent download flag is false");

    // Any single typed column, or generic fields alone, is a mock row.
    for attrs in [
        "data-code=\"MOCK301\"",
        "data-course=\"Mock Data Structures\"",
        "data-exam=\"Mock End Semester\"",
        "data-fields=\"Centre=Mock Hall\"",
    ] {
        let data = parse_admit_card(&row(attrs), NOW).expect("single-column row parses");
        assert_eq!(data.rows.len(), 1, "{attrs}");
    }

    // Blank/whitespace optionals are absent too, not empty strings.
    let data = parse_admit_card(
        &row("data-code=\" \" data-course=\"\" data-exam=\"  \" \
             data-seat-no=\"M-42\" data-fields=\"Centre=\""),
        NOW,
    )
    .expect("blank optionals parse beside a real seat");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code, None);
    assert_eq!(parsed.course_name, None);
    assert_eq!(parsed.exam_name, None);
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
}

#[test]
fn values_are_trimmed_with_inner_text_and_entities_preserved() {
    let data = parse_admit_card(
        &row(
            "data-code=\"  MOCK301  \" data-course=\"Mock  Data &amp; Structures\" \
             data-seat-no=\" M-42 \"",
        ),
        NOW,
    )
    .expect("padded values parse");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code.as_deref(), Some("MOCK301"));
    assert_eq!(
        parsed.course_name.as_deref(),
        Some("Mock  Data & Structures")
    );
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
}

#[test]
fn empty_table_is_empty_but_unrecognised_body_is_failure() {
    // Recognised mock layout, no rows yet: legitimately empty, and
    // the page spec agrees — the cache guard, not the
    // parser, decides whether empty may replace good data.
    let data = parse_admit_card(MARKER, NOW).expect("empty table parses");
    assert!(data.rows.is_empty());
    assert!(!data.download_available);
    assert!(pagespec::ADMIT_CARD.is_empty(&data));

    // A row of some other kind is not this table; the recognised
    // page is simply empty.
    let data = parse_admit_card(
        &format!("{MARKER}<tr data-mock-row=\"exam\" data-seat-no=\"M-42\"></tr>"),
        NOW,
    )
    .expect("foreign rows are not this table");
    assert!(data.rows.is_empty());

    // No recognised layout at all is failure, never a silent empty
    // that would read as "no card issued".
    assert_layout(parse_admit_card("", NOW));
    assert_layout(parse_admit_card(
        "<html><body><table></table></body></html>",
        NOW,
    ));
    assert_layout(parse_admit_card(
        "<tr data-mock-row=\"admit-card-row\" data-seat-no=\"M-42\"></tr>",
        NOW,
    ));
}

#[test]
fn blank_row_is_drift_and_fails_the_whole_page() {
    for html in [
        row(""),
        row("data-code=\" \" data-course=\"\" data-exam=\"  \" data-seat-no=\"\""),
        // Labels with every value blank are still a blank card.
        row("data-fields=\"Centre=;Seat=  \""),
        // A payment field alone is not a card either (see below).
        row("data-fields=\"Fee Paid=Yes\""),
        // One blank row among good ones: no partial payload that
        // would silently drop a paper from the cache.
        format!(
            "{MARKER}\
             <tr data-mock-row=\"admit-card-row\" data-seat-no=\"M-42\"></tr>\
             <tr data-mock-row=\"admit-card-row\"></tr>"
        ),
    ] {
        assert_layout(parse_admit_card(&html, NOW));
    }
}

#[test]
fn malformed_rows_are_drift_not_panics_or_partial_rows() {
    for html in [
        // Generic fields without '=' / with an empty label are
        // drift, never dropped data — even beside a real seat.
        row("data-seat-no=\"M-42\" data-fields=\"Centre Mock Hall\""),
        row("data-seat-no=\"M-42\" data-fields=\"=Mock Hall\""),
        // Duplicate seat attribute: ambiguous, never first-wins.
        row("data-seat-no=\"M-42\" data-seat-no=\"M-43\""),
        // Unterminated row tag / quoted value.
        format!("{MARKER}<tr data-mock-row=\"admit-card-row\" data-seat-no=\"M-42\""),
        format!("{MARKER}<tr data-mock-row=\"admit-card-row\" data-seat-no=\"M-42>"),
    ] {
        assert_layout(parse_admit_card(&html, NOW));
    }
}

#[test]
fn download_available_spellings_parse_and_garbage_is_drift() {
    for (printed, expected) in [
        ("true", true),
        ("TRUE", true),
        ("yes", true),
        ("1", true),
        ("false", false),
        ("no", false),
        ("0", false),
        ("", false),
        ("  ", false),
    ] {
        let html = format!("{MARKER}<body data-mock-download-available=\"{printed}\"></body>");
        let data = parse_admit_card(&html, NOW).expect("printed flag parses");
        assert_eq!(data.download_available, expected, "flag {printed:?}");
    }
    // Agreeing duplicates are the same flag, not a conflict.
    let html = format!(
        "{MARKER}<body data-mock-download-available=\"true\" \
         data-mock-download-available=\" true \"></body>"
    );
    assert!(
        parse_admit_card(&html, NOW)
            .expect("agreeing duplicates parse")
            .download_available
    );
    // An unrecognised flag value is drift, never guessed either way:
    // guessing false hides an issued card, guessing true invents one.
    for printed in ["perhaps", "on", "2", "available"] {
        let html = format!("{MARKER}<body data-mock-download-available=\"{printed}\"></body>");
        assert_layout(parse_admit_card(&html, NOW));
    }
}

#[test]
fn download_state_and_rows_are_independent_signals() {
    // Mock rows without a download yet parse, and count as data
    // for the cache guard.
    let data = parse_admit_card(&row("data-seat-no=\"M-42\""), NOW).expect("rows parse");
    assert!(!data.download_available);
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));

    // A download offer with no table rows is kept as state, not
    // collapsed to empty: `is_empty` treats it as data, so it can
    // never silently overwrite a cached card as "nothing issued".
    // (Mock-only shape: the real page anchors on heading + exact
    // headers, so a download-only real body is drift.)
    let html = format!("{MARKER}<body data-mock-download-available=\"true\"></body>");
    let data = parse_admit_card(&html, NOW).expect("download-only parses");
    assert!(data.rows.is_empty());
    assert!(data.download_available);
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));
}

#[test]
fn control_characters_in_identity_values_are_drift_not_stored() {
    // A control character in a mock identity value is a drifted
    // column, exactly as `MockRow::require_identity` refuses it for
    // required codes. The offending value is never echoed.
    for attrs in [
        "data-code=\"MOCK\u{1}301\" data-seat-no=\"M-42\"",
        "data-code=\"MOCK301\" data-seat-no=\"M\u{7f}42\"",
        "data-seat-no=\"M\t42\"",
    ] {
        let detail = assert_layout(parse_admit_card(&row(attrs), NOW));
        assert!(
            !detail.chars().any(char::is_control),
            "error echoes a control character: {detail:?}"
        );
    }
}

#[test]
fn payment_fields_never_reach_the_cache() {
    // Exam-fee/payment columns or pay actions riding in the mock
    // generic fields are stripped, not stored: payment is
    // permanently out of the app. Real columns beside them, and a
    // course merely named after payment systems, survive.
    let data = parse_admit_card(
        &row(
            "data-seat-no=\"M-42\" data-fields=\"Centre=Mock Hall;Fee Paid=Yes;\
             Pay Now=Online;Amount Due=500;Remarks=Fee paid;\
             Course=Payment Systems\"",
        ),
        NOW,
    )
    .expect("row with payment fields parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Centre".to_string(),
                value: "Mock Hall".to_string(),
            },
            LabelValue {
                label: "Course".to_string(),
                value: "Payment Systems".to_string(),
            },
        ]
    );
    let json = serde_json::to_string(&data)
        .expect("serializes")
        .to_ascii_lowercase();
    for banned in ["fee", "pay now", "amount due"] {
        assert!(
            !json.contains(banned),
            "cache JSON carries {banned}: {json}"
        );
    }
}

#[test]
fn row_order_and_duplicate_courses_are_preserved() {
    // Same course twice — Regular and Backlog papers — is two
    // rows, not a duplicate to collapse or reorder.
    let html = format!(
        "{MARKER}\
         <tr data-mock-row=\"admit-card-row\" data-code=\"MOCK301\" \
          data-seat-no=\"M-42\" data-fields=\"Regular/Backlog=Regular\"></tr>\
         <tr data-mock-row=\"admit-card-row\" data-code=\"MOCK302\" \
          data-seat-no=\"M-43\"></tr>\
         <tr data-mock-row=\"admit-card-row\" data-code=\"MOCK301\" \
          data-seat-no=\"M-44\" data-fields=\"Regular/Backlog=Backlog\"></tr>"
    );
    let data = parse_admit_card(&html, NOW).expect("rows parse");
    let seats: Vec<Option<&str>> = data.rows.iter().map(|r| r.seat_no.as_deref()).collect();
    assert_eq!(seats, vec![Some("M-42"), Some("M-43"), Some("M-44")]);
    assert_eq!(
        data.rows
            .first()
            .expect("first")
            .extra
            .first()
            .map(|f| f.value.as_str()),
        Some("Regular")
    );
    assert_eq!(
        data.rows
            .get(2)
            .expect("third")
            .extra
            .first()
            .map(|f| f.value.as_str()),
        Some("Backlog")
    );
}

#[test]
fn oversized_body_is_a_layout_error_not_a_panic() {
    // Hostile/broken body past the parser cap: loud drift, bounded
    // work, never a panic or a truncated "empty" card.
    let html = format!("{MARKER}{}", "x".repeat(16 * 1024 * 1024));
    assert_layout(parse_admit_card(&html, NOW));
}

#[test]
fn fetched_at_is_stamped_verbatim() {
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_admit_card(MARKER, stamp).expect("empty parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}

// ---------------------------------------------------------------------------
// Real-shape HTML (captured structure, invented values).
// ---------------------------------------------------------------------------

const REAL_HEADERS: &str = "<tr><th scope=\"col\">Session</th>\
    <th scope=\"col\">Registration Type</th><th scope=\"col\">Semester</th>\
    <th scope=\"col\">Course</th><th scope=\"col\">Exam Type</th>\
    <th scope=\"col\">Download</th></tr>";

/// Captured shape: heading, exact headers, Sem I + Sem III rows,
/// `Hall Ticket` link in the Download cell. Session/course/exam-type
/// values invented; the href carries an invented session token that
/// must never reach the payload.
const REAL_ISSUED: &str = r#"<!DOCTYPE html><html><body>
<form method="post" action="./AdmitCard.aspx" id="form1">
<div class="aspNetHidden"><input type="hidden" name="__VIEWSTATE" value="invented" /></div>
<h2>Exam Hall Ticket</h2>
<table id="ctl00_ContentPlaceHolder1_gvAdmitCard" cellspacing="0" border="1">
  <tr>
    <th scope="col">Session</th><th scope="col">Registration Type</th>
    <th scope="col">Semester</th><th scope="col">Course</th>
    <th scope="col">Exam Type</th><th scope="col">Download</th>
  </tr>
  <tr>
    <td>DECEMBER 2025</td><td>Regular</td><td>I</td>
    <td>Invented Course</td><td>Regular</td>
    <td><a href="HallTicket.aspx?s=invented-session-token">Hall Ticket</a></td>
  </tr>
  <tr>
    <td>DECEMBER 2026</td><td>Regular</td><td>III</td>
    <td>Invented Course</td><td>Regular</td>
    <td><a href="HallTicket.aspx?s=invented-session-token">Hall Ticket</a></td>
  </tr>
</table>
</form></body></html>"#;

#[test]
fn real_exact_headers_two_rows_parse_verbatim() {
    let data = parse_admit_card(REAL_ISSUED, NOW).expect("real table parses");
    assert!(data.download_available, "Hall Ticket link is availability");
    assert_eq!(data.rows.len(), 2);
    let first = data.rows.first().expect("Sem I row");
    // No Seat No / course-code column on the real page: both stay
    // None, never invented.
    assert_eq!(first.seat_no, None);
    assert_eq!(first.course_code, None);
    assert_eq!(first.course_name.as_deref(), Some("Invented Course"));
    assert_eq!(first.exam_name.as_deref(), Some("Regular"));
    assert_eq!(
        first.extra,
        vec![
            LabelValue {
                label: "Session".to_string(),
                value: "DECEMBER 2025".to_string(),
            },
            LabelValue {
                label: "Registration Type".to_string(),
                value: "Regular".to_string(),
            },
            LabelValue {
                label: "Semester".to_string(),
                value: "I".to_string(),
            },
        ]
    );
    let second = data.rows.get(1).expect("Sem III row");
    assert_eq!(second.seat_no, None);
    assert_eq!(
        second.extra.get(2).map(|f| f.value.as_str()),
        Some("III"),
        "Semester verbatim"
    );
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));

    // The Download href is never stored — only availability.
    let json = serde_json::to_string(&data).expect("serializes");
    for banned in ["invented-session-token", "HallTicket.aspx", "href"] {
        assert!(
            !json.contains(banned),
            "cache JSON carries {banned}: {json}"
        );
    }
    let back: AdmitCardData = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
}

#[test]
fn real_heading_and_exact_headers_are_both_required() {
    let row = "<tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>\
               <td>Invented Course</td><td>Regular</td>\
               <td><a href=\"x\">Hall Ticket</a></td></tr>";
    // Exact headers without the heading: drift, never a silent card.
    assert_layout(parse_admit_card(
        &format!("<table>{REAL_HEADERS}{row}</table>"),
        NOW,
    ));
    // Heading without the table, and a download-only page: the real
    // anchor is heading + exact headers together.
    assert_layout(parse_admit_card(
        "<h2>Exam Hall Ticket</h2><a href=\"x\">Hall Ticket</a>",
        NOW,
    ));
    // The old Seat No assumption is gone: that table is drift even
    // under the right heading and ASP.NET id.
    assert_layout(parse_admit_card(
        "<h2>Exam Hall Ticket</h2>\
         <table id=\"ctl00_ContentPlaceHolder1_gvAdmitCard\">\
         <tr><th>Course Code</th><th>Course Name</th><th>Seat No</th></tr>\
         <tr><td>INV301</td><td>Invented</td><td>A-42</td></tr></table>",
        NOW,
    ));
    // Synonyms, reordering, a missing column, and an extra data
    // column (Centre, Seat No) are all drift — exact means exact.
    for headers in [
        "<tr><th>Session</th><th>Registration Type</th><th>Sem</th>\
         <th>Course</th><th>Exam Type</th><th>Download</th></tr>",
        "<tr><th>Registration Type</th><th>Session</th><th>Semester</th>\
         <th>Course</th><th>Exam Type</th><th>Download</th></tr>",
        "<tr><th>Session</th><th>Registration Type</th><th>Semester</th>\
         <th>Course</th><th>Exam Type</th></tr>",
        "<tr><th>Session</th><th>Registration Type</th><th>Semester</th>\
         <th>Course</th><th>Exam Type</th><th>Centre</th>\
         <th>Download</th></tr>",
        "<tr><th>Session</th><th>Registration Type</th><th>Semester</th>\
         <th>Course</th><th>Exam Type</th><th>Seat No</th>\
         <th>Download</th></tr>",
    ] {
        assert_layout(parse_admit_card(
            &format!("<h2>Exam Hall Ticket</h2><table>{headers}{row}</table>"),
            NOW,
        ));
    }
}

#[test]
fn real_headers_only_is_the_only_empty_state() {
    // Empty-state wording was not captured: a headers-only table
    // under the heading is empty; no guessed wording is an anchor.
    let html = format!("<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}</table>");
    let data = parse_admit_card(&html, NOW).expect("headers-only parses empty");
    assert!(data.rows.is_empty());
    assert!(!data.download_available);
    assert!(pagespec::ADMIT_CARD.is_empty(&data));

    for wording in ["No records found", "No records to display", "Not issued"] {
        let html = format!(
            "<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}\
             <tr><td colspan=\"6\">{wording}</td></tr></table>"
        );
        assert_layout(parse_admit_card(&html, NOW));
    }
}

#[test]
fn real_unrecognised_body_is_loud_drift() {
    for html in [
        "",
        "<html><body><p>Welcome</p></body></html>",
        // A table, but not this page's table.
        "<table><tr><th>Course</th><th>Marks</th></tr>\
         <tr><td>INV301</td><td>40</td></tr></table>",
        // Login-shaped body: never a silent empty card.
        "<form><input type=\"text\" id=\"txtUserName\" />\
         <input type=\"password\" id=\"txtPassword\" /></form>",
        // Heading phrase only inside a script is not a heading.
        "<script>var h = \"Exam Hall Ticket\";</script>",
    ] {
        assert_layout(parse_admit_card(html, NOW));
    }
}

#[test]
fn real_payment_and_personal_columns_never_reach_the_cache() {
    // Payment/personal columns beside the exact six are stripped,
    // not stored; a pay link is not a download.
    let html = r#"<h2>Exam Hall Ticket</h2>
      <table id="ctl00_cp_gvAdmitCard">
      <tr><th>Student Name</th><th>PRN</th><th>Session</th>
          <th>Registration Type</th><th>Semester</th><th>Course</th>
          <th>Exam Type</th><th>Fee Paid</th><th>Pay Now</th>
          <th>Download</th></tr>
      <tr><td>Invented Student</td><td>INV0001</td><td>DECEMBER 2026</td>
          <td>Regular</td><td>III</td><td>Invented Course</td>
          <td>Regular</td><td>Yes</td><td><a href="x">Pay Now</a></td>
          <td></td></tr></table>
      <a id="ctl00_cp_lnkPayFee" href="x">Pay Exam Fee</a>"#;
    let data = parse_admit_card(html, NOW).expect("row parses");
    assert!(!data.download_available, "pay link is not a download");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.extra.len(), 3, "only Session/RegType/Semester ride");
    let json = serde_json::to_string(&data)
        .expect("serializes")
        .to_ascii_lowercase();
    for banned in ["invented student", "inv0001", "fee", "pay now", "prn"] {
        assert!(
            !json.contains(banned),
            "cache JSON carries {banned}: {json}"
        );
    }
}

#[test]
fn real_download_availability_from_cell_and_controls() {
    // Blank / dash Download cell: row parses, nothing offered.
    for cell in ["", "-"] {
        let html = format!(
            "<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}\
             <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>\
             <td>Invented Course</td><td>Regular</td><td>{cell}</td></tr></table>"
        );
        let data = parse_admit_card(&html, NOW).expect("parses");
        assert!(!data.download_available, "cell {cell:?} offers nothing");
        assert_eq!(data.rows.len(), 1);
    }
    // Disabled download button and another document's download do
    // not count beside a blank Download cell.
    let html = format!(
        "<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}\
         <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>\
         <td>Invented Course</td><td>Regular</td><td></td></tr></table>\
         <input type=\"submit\" id=\"ctl00_cp_btnDownloadAdmitCard\" \
          value=\"Download\" disabled=\"disabled\" />\
         <a href=\"#\">Download Syllabus</a>"
    );
    assert!(
        !parse_admit_card(&html, NOW)
            .expect("parses")
            .download_available
    );
}

#[test]
fn real_spacer_rows_and_blank_cells_are_tolerated() {
    let html = format!(
        "<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}\
         <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>\
         <td></td><td>Regular</td><td></td></tr>\
         <tr><td></td><td></td><td></td><td></td><td></td><td></td></tr>\
         </table>"
    );
    let data = parse_admit_card(&html, NOW).expect("parses");
    assert_eq!(data.rows.len(), 1);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_name, None, "blank Course stays None");
    assert_eq!(parsed.exam_name.as_deref(), Some("Regular"));
    assert_eq!(parsed.extra.len(), 3);
}

#[test]
fn real_mismatched_and_contentless_rows_are_drift() {
    // Cell count under the exact header.
    assert_layout(parse_admit_card(
        &format!(
            "<h2>Exam Hall Ticket</h2><table>{REAL_HEADERS}\
             <tr><td>DECEMBER 2026</td><td>III</td></tr></table>"
        ),
        NOW,
    ));
    // Row whose only content is a stripped payment column.
    assert_layout(parse_admit_card(
        "<h2>Exam Hall Ticket</h2><table>\
             <tr><th>Session</th><th>Registration Type</th><th>Semester</th>\
             <th>Course</th><th>Exam Type</th><th>Fee Paid</th>\
             <th>Download</th></tr>\
             <tr><td></td><td></td><td></td><td></td><td></td>\
             <td>Yes</td><td></td></tr></table>",
        NOW,
    ));
}

#[test]
fn real_exact_table_wins_over_decoy_tables() {
    // A decoy table without the exact headers is ignored; the
    // exact table under the heading is the card list.
    let html = format!(
        "<h2>Exam Hall Ticket</h2>\
         <table id=\"ctl00_cp_gvSeatingPlan\">\
         <tr><th>Seat No</th></tr><tr><td>X-1</td></tr></table>\
         <table id=\"ctl00_cp_gvAdmitCard\">{REAL_HEADERS}\
         <tr><td>DECEMBER 2026</td><td>Regular</td><td>III</td>\
         <td>Invented Course</td><td>Regular</td>\
         <td><a href=\"x\">Hall Ticket</a></td></tr></table>"
    );
    let data = parse_admit_card(&html, NOW).expect("parses");
    assert_eq!(data.rows.len(), 1);
    assert_eq!(data.rows[0].seat_no, None);
    assert!(data.download_available);
}
