//! EXAM REGISTRATION grid parser contracts.
//!
//! Recon verified only that rows carry a status such as `REGISTERED`;
//! every other column is unverified and rides in `extra`. These tests
//! pin: absent optional values stay `None` (never invented), a
//! recognised-but-empty grid is empty while an unrecognised body or a
//! status-less row is loud drift, Regular/Backlog kind is preserved
//! verbatim, and no exam-fee/payment field ever reaches the payload.

use erp_proto::error::ErpError;
use erp_proto::pagespec;
use erp_proto::parsers::exam_registration::{self, parse_exam_registration};
use erp_proto::types::LabelValue;

const NOW: u64 = 1_767_225_600; // fixed stamp; parsers never read a clock
const MARKER: &str = "<!-- MOCK FIXTURE -->";

fn assert_layout<T: std::fmt::Debug>(result: Result<T, ErpError>) -> String {
    match result {
        Err(ErpError::UnrecognisedLayout { page, detail }) => {
            assert_eq!(page, "exam_registration", "layout error must name the page");
            assert!(!detail.is_empty(), "layout error must say what drifted");
            detail
        }
        other => panic!("expected UnrecognisedLayout for exam_registration, got {other:?}"),
    }
}

fn row(attrs: &str) -> String {
    format!("{MARKER}<tr data-mock-row=\"exam-registration-row\" {attrs}></tr>")
}

#[test]
fn fixture_grid_parses_status_rows_and_preserves_kind_in_extra() {
    let data = parse_exam_registration(include_str!("../fixtures/exam_registration.html"), NOW)
        .expect("mock exam registration parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 2);

    let first = data.rows.first().expect("first row");
    assert_eq!(first.course_code.as_deref(), Some("MOCK301"));
    assert_eq!(first.course_name.as_deref(), Some("Mock Data Structures"));
    assert_eq!(first.semester.as_deref(), Some("Sem 5"));
    assert_eq!(first.status.as_deref(), Some("REGISTERED"));
    assert!(first.is_registered());
    // The kind column has no typed field on this row; it is preserved
    // verbatim in `extra`, not dropped and not normalised.
    assert_eq!(
        first.extra,
        vec![LabelValue {
            label: "Exam Type".to_string(),
            value: "Mock Regular".to_string(),
        }]
    );

    let second = data.rows.get(1).expect("second row");
    assert_eq!(second.course_code.as_deref(), Some("MOCK302"));
    assert!(second.extra.is_empty());
    assert!(!pagespec::EXAM_REGISTRATION.is_empty(&data));
}

#[test]
fn absent_optional_values_stay_none_never_invented() {
    // Status alone is a complete row: code/course/semester and the
    // page term are unverified columns, so absence is `None`, and no
    // Regular kind is defaulted into `extra`.
    let data = parse_exam_registration(&row("data-status=\"REGISTERED\""), NOW)
        .expect("status-only row parses");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code, None);
    assert_eq!(parsed.course_name, None);
    assert_eq!(parsed.semester, None);
    assert_eq!(parsed.status.as_deref(), Some("REGISTERED"));
    assert!(parsed.extra.is_empty());

    // Blank/whitespace optionals are absent too, not empty strings.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"  \" data-mock-session=\"\">\
         <tr data-mock-row=\"exam-registration-row\" data-code=\" \" \
         data-course=\"\" data-semester=\"  \" data-status=\"REGISTERED\"></tr></body>"
    );
    let data = parse_exam_registration(&html, NOW).expect("blank optionals parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code, None);
    assert_eq!(parsed.course_name, None);
    assert_eq!(parsed.semester, None);
}

#[test]
fn unknown_status_is_preserved_verbatim_not_upgraded_to_registered() {
    for (printed, registered) in [
        ("REGISTERED", true),
        (" registered ", true),
        ("NOT REGISTERED", false),
        ("Pending Approval", false),
        ("REGISTERED FOR BACKLOG", false),
    ] {
        let data = parse_exam_registration(&row(&format!("data-status=\"{printed}\"")), NOW)
            .expect("printed status parses");
        let parsed = data.rows.first().expect("one row");
        assert_eq!(parsed.status.as_deref(), Some(printed.trim()));
        assert_eq!(parsed.is_registered(), registered, "status {printed:?}");
    }
}

#[test]
fn empty_grid_is_empty_but_unrecognised_body_is_failure() {
    // Recognised layout, no rows yet: legitimately empty, and the
    // page spec agrees — the cache guard, not the parser, decides
    // whether empty may replace good data.
    let data = parse_exam_registration(MARKER, NOW).expect("empty grid parses");
    assert!(data.rows.is_empty());
    assert_eq!(data.semester, None);
    assert_eq!(data.session, None);
    assert!(pagespec::EXAM_REGISTRATION.is_empty(&data));

    // No recognised layout at all is failure, never a silent empty.
    assert_layout(parse_exam_registration("", NOW));
    assert_layout(parse_exam_registration(
        "<html><body><table></table></body></html>",
        NOW,
    ));
    // A row of some other kind does not make this page parse as data;
    // it is simply not this grid, so the recognised page is empty.
    let data = parse_exam_registration(
        &format!("{MARKER}<tr data-mock-row=\"exam\" data-status=\"REGISTERED\"></tr>"),
        NOW,
    )
    .expect("foreign rows are not this grid");
    assert!(data.rows.is_empty());
}

#[test]
fn missing_or_blank_status_is_drift_and_fails_the_whole_page() {
    for html in [
        row("data-code=\"MOCK301\""),
        row("data-code=\"MOCK301\" data-status=\"\""),
        row("data-code=\"MOCK301\" data-status=\"   \""),
        row("data-code=\"MOCK301\" data-status"),
        // One drifted row among good ones: no partial payload that
        // would silently drop a registration from the cache.
        format!(
            "{MARKER}\
             <tr data-mock-row=\"exam-registration-row\" data-status=\"REGISTERED\"></tr>\
             <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK302\"></tr>"
        ),
    ] {
        assert_layout(parse_exam_registration(&html, NOW));
    }
}

#[test]
fn malformed_rows_are_drift_not_panics_or_partial_rows() {
    for html in [
        // Generic fields without '=' are drift, never dropped data.
        row("data-status=\"REGISTERED\" data-fields=\"Exam Type Regular\""),
        row("data-status=\"REGISTERED\" data-fields=\"=Regular\""),
        // Duplicate status attribute: ambiguous, never first-wins.
        row("data-status=\"REGISTERED\" data-status=\"Pending\""),
        // Unterminated row tag / quoted value.
        format!("{MARKER}<tr data-mock-row=\"exam-registration-row\" data-status=\"REGISTERED\""),
        format!("{MARKER}<tr data-mock-row=\"exam-registration-row\" data-status=\"REGISTERED>"),
    ] {
        assert_layout(parse_exam_registration(&html, NOW));
    }
}

#[test]
fn regular_backlog_and_unknown_kinds_are_preserved_in_order() {
    // Same course twice — Regular and Backlog — is two registrations,
    // not a duplicate to collapse. Kind spellings from the Exam Time
    // Table column and the fixture's Exam Type label both survive,
    // and an unrecognised kind is kept verbatim, never coerced.
    let html = format!(
        "{MARKER}\
         <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK301\" \
          data-status=\"REGISTERED\" data-regular-backlog=\"Regular\"></tr>\
         <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK301\" \
          data-status=\"REGISTERED\" data-regular-backlog=\"Backlog\"></tr>\
         <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK302\" \
          data-status=\"REGISTERED\" data-exam-type=\"Improvement\"></tr>\
         <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK303\" \
          data-status=\"REGISTERED\" \
          data-fields=\"Regular/Backlog=Backlog;Centre=Mock Hall\"></tr>"
    );
    let data = parse_exam_registration(&html, NOW).expect("kind rows parse");
    assert_eq!(data.rows.len(), 4);
    let kinds: Vec<Vec<LabelValue>> = data.rows.iter().map(|r| r.extra.clone()).collect();
    assert_eq!(
        kinds,
        vec![
            vec![LabelValue {
                label: "Regular/Backlog".to_string(),
                value: "Regular".to_string(),
            }],
            vec![LabelValue {
                label: "Regular/Backlog".to_string(),
                value: "Backlog".to_string(),
            }],
            vec![LabelValue {
                label: "Exam Type".to_string(),
                value: "Improvement".to_string(),
            }],
            vec![
                LabelValue {
                    label: "Regular/Backlog".to_string(),
                    value: "Backlog".to_string(),
                },
                LabelValue {
                    label: "Centre".to_string(),
                    value: "Mock Hall".to_string(),
                },
            ],
        ]
    );
    assert!(
        data.rows
            .iter()
            .all(|r| r.course_code.as_deref() != Some("MOCK301") || r.is_registered())
    );
}

#[test]
fn exam_fee_and_payment_fields_never_reach_the_payload() {
    // Payment is permanently out: fee columns, payment states, pay
    // actions and payment links on this grid are stripped, while the
    // registration data around them — kind, centre, a registration
    // due date, feedback, a subject named like a payment topic — is
    // preserved.
    let html = row("data-code=\"MOCK301\" data-course=\"Payment Systems\" \
         data-status=\"REGISTERED\" data-fee=\"500\" data-payment-status=\"Paid\" \
         data-fields=\"Regular/Backlog=Backlog;Exam Fee=500;Fee Status=Paid;\
         Payment Status=Pending;Amount Payable=500;Total Due=500;\
         Action=Pay Now;Link=https://example.invalid/onlinepayment;\
         Remarks=Fee paid at office;Centre=Mock Hall;\
         Due Date=2027-01-15;Feedback=Submitted;Course=Payment Systems\"");
    let data = parse_exam_registration(&html, NOW).expect("row parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_name.as_deref(), Some("Payment Systems"));
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Regular/Backlog".to_string(),
                value: "Backlog".to_string(),
            },
            LabelValue {
                label: "Centre".to_string(),
                value: "Mock Hall".to_string(),
            },
            LabelValue {
                label: "Due Date".to_string(),
                value: "2027-01-15".to_string(),
            },
            LabelValue {
                label: "Feedback".to_string(),
                value: "Submitted".to_string(),
            },
            LabelValue {
                label: "Course".to_string(),
                value: "Payment Systems".to_string(),
            },
        ]
    );
    let json = serde_json::to_string(&data).expect("serializes");
    for banned in [
        "Exam Fee",
        "Pay Now",
        "onlinepayment",
        "Fee paid",
        "Payable",
    ] {
        assert!(!json.contains(banned), "payload must not carry {banned:?}");
    }
}

#[test]
fn payment_state_as_status_is_drift_not_a_registration_status() {
    for status in ["FEE PAID", "Payment Pending", "Pay Now", "UNPAID"] {
        let detail = assert_layout(parse_exam_registration(
            &row(&format!("data-code=\"MOCK301\" data-status=\"{status}\"")),
            NOW,
        ));
        assert!(
            !detail.contains(status),
            "error must not echo the printed status"
        );
    }
}

#[test]
fn identity_values_refuse_control_characters_without_echoing_them() {
    let bad_code = "MOCK\u{7}301";
    let detail = assert_layout(parse_exam_registration(
        &row(&format!(
            "data-code=\"{bad_code}\" data-status=\"REGISTERED\""
        )),
        NOW,
    ));
    assert!(!detail.contains(bad_code), "error must not echo the code");

    // The term identity the cache is filed under is held to the same
    // rule, on the row and on the page.
    assert_layout(parse_exam_registration(
        &row("data-semester=\"Sem\u{1b}5\" data-status=\"REGISTERED\""),
        NOW,
    ));
    assert_layout(parse_exam_registration(
        &format!(
            "{MARKER}<body data-mock-semester=\"Sem\u{1b}5\">\
             <tr data-mock-row=\"exam-registration-row\" \
             data-status=\"REGISTERED\"></tr></body>"
        ),
        NOW,
    ));
    assert_layout(parse_exam_registration(
        &format!(
            "{MARKER}<body data-mock-session=\"2026\u{7}-27\">\
             <tr data-mock-row=\"exam-registration-row\" \
             data-status=\"REGISTERED\"></tr></body>"
        ),
        NOW,
    ));
}

#[test]
fn page_term_and_row_semester_are_preserved_as_printed() {
    // A row semester that differs from the page semester (a backlog
    // paper from an earlier term) is data, not something to overwrite
    // with the page value or reject.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\" data-mock-session=\"2026-27\">\
         <tr data-mock-row=\"exam-registration-row\" data-code=\"MOCK201\" \
         data-semester=\"Sem 3\" data-status=\"REGISTERED\" \
         data-regular-backlog=\"Backlog\"></tr></body>"
    );
    let data = parse_exam_registration(&html, NOW).expect("backlog row parses");
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.session.as_deref(), Some("2026-27"));
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.semester.as_deref(), Some("Sem 3"));

    // Conflicting page-term duplicates are ambiguous: they read as
    // absent (`None`), never first-wins and never invented, while the
    // rows themselves still parse.
    let html = format!(
        "{MARKER}<body data-mock-semester=\"Sem 5\" data-mock-semester=\"Sem 6\">\
         <tr data-mock-row=\"exam-registration-row\" \
         data-status=\"REGISTERED\"></tr></body>"
    );
    let data = parse_exam_registration(&html, NOW).expect("rows still parse");
    assert_eq!(data.semester, None);
    assert_eq!(data.rows.len(), 1);
}

#[test]
fn verbatim_text_entities_and_unicode_survive() {
    let html = row(
        "data-code=\"MOCK301\" data-course=\"Mock &amp; Ünïcode — Papers\" \
         data-status=\"REGISTERED\" \
         data-fields=\"Centre=Mock Hall &gt; Block B;Regular/Backlog=Regular\"",
    );
    let data = parse_exam_registration(&html, NOW).expect("unicode row parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(
        parsed.course_name.as_deref(),
        Some("Mock & Ünïcode — Papers")
    );
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Centre".to_string(),
                value: "Mock Hall > Block B".to_string(),
            },
            LabelValue {
                label: "Regular/Backlog".to_string(),
                value: "Regular".to_string(),
            },
        ]
    );
}

#[test]
fn many_rows_keep_printed_order() {
    let mut html = String::from(MARKER);
    for i in 0..100 {
        html.push_str(&format!(
            "<tr data-mock-row=\"exam-registration-row\" \
             data-code=\"MOCK{i:03}\" data-status=\"REGISTERED\"></tr>"
        ));
    }
    let data = parse_exam_registration(&html, NOW).expect("many rows parse");
    assert_eq!(data.rows.len(), 100);
    assert_eq!(
        data.rows.first().and_then(|r| r.course_code.as_deref()),
        Some("MOCK000")
    );
    assert_eq!(
        data.rows.last().and_then(|r| r.course_code.as_deref()),
        Some("MOCK099")
    );
}

#[test]
fn payload_round_trips_through_cache_json_with_null_optionals() {
    let data = parse_exam_registration(&row("data-status=\"REGISTERED\""), NOW)
        .expect("status-only row parses");
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(
        json.contains("\"course_code\":null"),
        "absent code is null: {json}"
    );
    assert!(
        json.contains("\"semester\":null"),
        "absent term is null: {json}"
    );
    assert!(json.contains("\"extra\":[]"), "no invented extra: {json}");
    let back: erp_proto::types::ExamRegistrationData =
        serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, data);
    assert_eq!(exam_registration::PAGE, "exam_registration");
}
