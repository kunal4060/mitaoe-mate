//! Admit Card table parser contracts.
//!
//! Recon verified only that the Examination → Admit Card table has a
//! Seat No column and was empty (no card issued yet — a legitimate
//! empty state); every other column is unverified and rides in
//! `extra`. These tests pin: absent optional values stay `None`
//! (never invented), a recognised-but-empty table is empty while an
//! unrecognised body or a blank row is loud drift, identity values
//! carrying control characters are drift, and no exam-fee/payment
//! field ever reaches the payload (payment is permanently out of
//! the app — the card document is a host download, never parsed).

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
fn fixture_is_the_recon_empty_state() {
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
    // Seat No alone — the one recon-verified column — is a complete
    // row; the unverified columns stay `None`, not defaulted.
    let data = parse_admit_card(&row("data-seat-no=\"M-42\""), NOW).expect("seat-only parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code, None);
    assert_eq!(parsed.course_name, None);
    assert_eq!(parsed.exam_name, None);
    assert_eq!(parsed.seat_no.as_deref(), Some("M-42"));
    assert!(parsed.extra.is_empty());
    assert!(!data.download_available, "absent download flag is false");

    // Any single typed column, or generic fields alone, is a row:
    // the column set is unverified until an issued card is captured.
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
    // Recognised layout, no rows yet: legitimately empty (recon
    // state), and the page spec agrees — the cache guard, not the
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
    // Rows without a download yet (seat allotted first) parse, and
    // count as data for the cache guard.
    let data = parse_admit_card(&row("data-seat-no=\"M-42\""), NOW).expect("rows parse");
    assert!(!data.download_available);
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));

    // A download offer with no table rows is kept as state, not
    // collapsed to empty: `is_empty` treats it as data, so it can
    // never silently overwrite a cached card as "nothing issued".
    // (Whether the real ERP can print this shape is unverified —
    // flagged for capture, not decided here.)
    let html = format!("{MARKER}<body data-mock-download-available=\"true\"></body>");
    let data = parse_admit_card(&html, NOW).expect("download-only parses");
    assert!(data.rows.is_empty());
    assert!(data.download_available);
    assert!(!pagespec::ADMIT_CARD.is_empty(&data));
}

#[test]
fn control_characters_in_identity_values_are_drift_not_stored() {
    // Course code joins this row to the exam schedule / registered
    // courses, and seat no is the verified identity column: a
    // control character in either is a drifted column, exactly as
    // `MockRow::require_identity` refuses it for required codes.
    // The offending value is never echoed into the error.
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
    // Exam-fee/payment columns or pay actions riding in the
    // unverified generic fields are stripped, not stored: payment
    // is permanently out of the app. Real columns beside them, and
    // a course merely named after payment systems, survive.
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
    let html = format!("{MARKER}{}", "x".repeat(4 * 1024 * 1024));
    assert_layout(parse_admit_card(&html, NOW));
}

#[test]
fn fetched_at_is_stamped_verbatim() {
    for stamp in [0, NOW, u64::MAX] {
        let data = parse_admit_card(MARKER, stamp).expect("empty parses");
        assert_eq!(data.fetched_at_unix, stamp);
    }
}
