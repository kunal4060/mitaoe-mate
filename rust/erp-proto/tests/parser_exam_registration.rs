//! EXAM REGISTRATION grid parser contracts.
//!
//! Real structure verified 22 Dec 2026: label/value header, Report
//! button, exact headers `[All | Course Code | Course Name | Credit
//! | Course Type | Exam Type]`, 13 rows, checked DISABLED checkbox
//! in the All cell, every Exam Type `Regular`, already registered —
//! and NO Status column. These tests pin: the exact header row is
//! the only anchor (the old Status shape, reordered/renamed/extended
//! headers are drift), checked+disabled alone derives `REGISTERED`
//! while every uncaptured checkbox shape is loud drift (never an
//! invented not-registered), Credit/Course Type/Exam Type ride
//! verbatim in `extra`, generic label/value header pairs are
//! preserved with personal/payment pairs stripped, and no
//! exam-fee/payment surface ever reaches the payload. The mock
//! tests pin the fixture fallback (invented rows with a printed
//! status) under the same payment/personal rules.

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
            .all(|r| r.status.as_deref() == Some("REGISTERED") && r.is_registered()),
        "every printed REGISTERED status is carried, none upgraded/dropped"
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
         Remarks=Fee paid at office;Student Name=Mock Student;PRN=MOCKPRN001;Centre=Mock Hall;\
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
        "Mock Student",
        "MOCKPRN001",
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

// ---------------------------------------------------------------------------
// Real-shape grids: exact headers, checked+disabled All checkbox, no
// Status column (22 Dec 2026 capture). All codes/names invented.
// ---------------------------------------------------------------------------

const REAL_HEADER: &str = "<tr><th>All</th><th>Course Code</th><th>Course Name</th>\
                           <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>";
const CHECKED_DISABLED: &str = "<input type=\"checkbox\" checked disabled>";

fn real_row(code: &str, name: &str, credit: &str, course_type: &str, exam_type: &str) -> String {
    format!(
        "<tr><td>{CHECKED_DISABLED}</td><td>{code}</td><td>{name}</td>\
         <td>{credit}</td><td>{course_type}</td><td>{exam_type}</td></tr>"
    )
}

#[test]
fn real_grid_13_rows_exact_headers_registered_from_checked_disabled_box() {
    // The captured shape: label/value header, Report button, exact
    // six headers, 13 rows, checked DISABLED box in every All cell,
    // every Exam Type Regular. Personal/payment header pairs and the
    // Report button must never reach the payload; generic header
    // pairs ride at the head of each row's extra, then Credit /
    // Course Type / Exam Type verbatim.
    let mut html = String::from(
        r#"<!DOCTYPE html><html><body>
      <table><tr><td>Examination</td><td>EXAM REGISTRATION</td></tr></table>
      <table>
        <tr><td>Session :</td><td>MOCK 2026</td>
            <td>Semester :</td><td>III</td></tr>
        <tr><td>Examination :</td><td>Mock End Semester</td>
            <td>Centre :</td><td>Mock Hall</td></tr>
        <tr><td>Student Name :</td><td>Mock Student</td>
            <td>PRN :</td><td>MOCKPRN001</td></tr>
        <tr><td>Exam Fee :</td><td>500</td>
            <td>Payment Status :</td><td>Paid</td></tr>
      </table>
      <input type="submit" value="Report">
      <div><table cellspacing="0" rules="all" border="1"><thead>"#,
    );
    html.push_str(REAL_HEADER);
    html.push_str("</thead><tbody>");
    for i in 1..=13 {
        let (credit, course_type) = if i % 3 == 0 {
            ("1", "Practical")
        } else {
            ("3", "Theory")
        };
        html.push_str(&real_row(
            &format!("MOCK{i:03}"),
            &format!("Mock Course {i}"),
            credit,
            course_type,
            "Regular",
        ));
    }
    html.push_str("</tbody></table></div></body></html>");

    let data = parse_exam_registration(&html, NOW).expect("real grid parses");
    assert_eq!(data.session.as_deref(), Some("MOCK 2026"));
    assert_eq!(data.semester.as_deref(), Some("III"));
    assert_eq!(data.fetched_at_unix, NOW);
    assert_eq!(data.rows.len(), 13);
    assert!(data.rows.iter().all(|row| row.is_registered()));
    assert!(
        data.rows
            .iter()
            .all(|row| row.status.as_deref() == Some("REGISTERED") && row.semester.is_none())
    );
    assert_eq!(
        data.rows.first().and_then(|row| row.course_code.as_deref()),
        Some("MOCK001")
    );
    assert_eq!(
        data.rows.last().and_then(|row| row.course_code.as_deref()),
        Some("MOCK013")
    );

    let header_pairs = vec![
        LabelValue {
            label: "Session".to_string(),
            value: "MOCK 2026".to_string(),
        },
        LabelValue {
            label: "Semester".to_string(),
            value: "III".to_string(),
        },
        LabelValue {
            label: "Examination".to_string(),
            value: "Mock End Semester".to_string(),
        },
        LabelValue {
            label: "Centre".to_string(),
            value: "Mock Hall".to_string(),
        },
    ];
    let mut first_extra = header_pairs.clone();
    first_extra.extend([
        LabelValue {
            label: "Credit".to_string(),
            value: "3".to_string(),
        },
        LabelValue {
            label: "Course Type".to_string(),
            value: "Theory".to_string(),
        },
        LabelValue {
            label: "Exam Type".to_string(),
            value: "Regular".to_string(),
        },
    ]);
    assert_eq!(data.rows.first().expect("first row").extra, first_extra);
    // A practical row keeps its own Credit/Course Type verbatim.
    let third = data.rows.get(2).expect("third row");
    assert_eq!(
        third.extra.get(4),
        Some(&LabelValue {
            label: "Credit".to_string(),
            value: "1".to_string(),
        })
    );
    assert_eq!(
        third.extra.get(5),
        Some(&LabelValue {
            label: "Course Type".to_string(),
            value: "Practical".to_string(),
        })
    );

    let json = serde_json::to_string(&data).expect("serializes");
    for banned in [
        "Mock Student",
        "MOCKPRN001",
        "Exam Fee",
        "Payment Status",
        "Report",
        "\"500\"",
    ] {
        assert!(!json.contains(banned), "payload must not carry {banned:?}");
    }
    assert!(!pagespec::EXAM_REGISTRATION.is_empty(&data));
}

#[test]
fn real_header_pairs_th_labels_dedupe_and_chrome_rows_ignored() {
    // `<th>` label beside `<td>` value qualifies without `:`; an
    // exact duplicate pair collapses; a plain two-cell chrome row
    // and a pair row after the grid are not header fields.
    let html = format!(
        "<table><tr><td>Examination</td><td>EXAM REGISTRATION</td></tr></table>\
         <table>\
           <tr><th>Session</th><td>MOCK 2026</td></tr>\
           <tr><th>Session</th><td>MOCK 2026</td></tr>\
           <tr><td>Note :</td><td>Mock note</td></tr>\
         </table>\
         <table>{REAL_HEADER}{}</table>\
         <table><tr><td>Footer :</td><td>Mock footer</td></tr></table>",
        real_row("MOCK301", "Mock Structures", "3.00", "Theory", "Regular")
    );
    let data = parse_exam_registration(&html, NOW).expect("grid parses");
    assert_eq!(data.session.as_deref(), Some("MOCK 2026"));
    assert_eq!(data.semester, None);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Session".to_string(),
                value: "MOCK 2026".to_string(),
            },
            LabelValue {
                label: "Note".to_string(),
                value: "Mock note".to_string(),
            },
            // Credit verbatim as printed, never re-formatted.
            LabelValue {
                label: "Credit".to_string(),
                value: "3.00".to_string(),
            },
            LabelValue {
                label: "Course Type".to_string(),
                value: "Theory".to_string(),
            },
            LabelValue {
                label: "Exam Type".to_string(),
                value: "Regular".to_string(),
            },
        ]
    );
}

#[test]
fn real_conflicting_term_header_labels_are_drift() {
    for html in [
        format!(
            "<table><tr><td>Semester :</td><td>III</td></tr>\
             <tr><td>Semester :</td><td>IV</td></tr></table>\
             <table>{REAL_HEADER}</table>"
        ),
        format!(
            "<table><tr><td>Session :</td><td>MOCK 2026</td></tr>\
             <tr><td>Session :</td><td>MOCK 2027</td></tr></table>\
             <table>{REAL_HEADER}</table>"
        ),
    ] {
        assert_layout(parse_exam_registration(&html, NOW));
    }
}

#[test]
fn real_exact_headers_anchor_nothing_else() {
    // Every near-miss is drift: the old Status shape, reordered or
    // renamed headers, an added fee/action column, a missing All
    // column, different case. Exact means exact.
    let row = real_row("MOCK301", "Mock", "3", "Theory", "Regular");
    for html in [
        // Old assumption: a Status column. The real page has none.
        "<table><tr><th>Course Code</th><th>Course Name</th><th>Status</th></tr>\
         <tr><td>MOCK301</td><td>Mock</td><td>REGISTERED</td></tr></table>"
            .to_string(),
        format!(
            "<table><tr><th>Course Code</th><th>All</th><th>Course Name</th>\
             <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>{row}</table>"
        ),
        format!(
            "<table><tr><th>All</th><th>Subject Code</th><th>Course Name</th>\
             <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>{row}</table>"
        ),
        format!(
            "<table><tr><th>All</th><th>Course Code</th><th>Course Name</th>\
             <th>Credits</th><th>Course Type</th><th>Exam Type</th></tr>{row}</table>"
        ),
        format!(
            "<table><tr><th>All</th><th>Course Code</th><th>Course Name</th>\
             <th>Credit</th><th>Course Type</th><th>Exam Type</th>\
             <th>Exam Fee</th></tr>{row}</table>"
        ),
        "<table><tr><th>Course Code</th><th>Course Name</th><th>Credit</th>\
             <th>Course Type</th><th>Exam Type</th></tr>\
             <tr><td>MOCK301</td><td>Mock</td><td>3</td><td>Theory</td>\
             <td>Regular</td></tr></table>"
            .to_string(),
        format!(
            "<table><tr><th>all</th><th>course code</th><th>course name</th>\
             <th>credit</th><th>course type</th><th>exam type</th></tr>{row}</table>"
        ),
        String::new(),
        "<html><body><p>EXAM REGISTRATION</p></body></html>".to_string(),
    ] {
        assert_layout(parse_exam_registration(&html, NOW));
    }
    // Whitespace inside a header cell collapses (HTML rendering);
    // the spelling itself is still exact.
    let html = format!(
        "<table><tr><th> All </th><th>Course\nCode</th><th>Course Name</th>\
         <th>Credit</th><th>Course Type</th><th>Exam Type</th></tr>{row}</table>"
    );
    let data = parse_exam_registration(&html, NOW).expect("whitespace-collapsed headers parse");
    assert_eq!(data.rows.len(), 1);
}

#[test]
fn real_uncaptured_checkbox_shapes_are_drift_never_invented() {
    // Only checked+disabled is captured. Unchecked/enabled in any
    // combination, a missing box, two boxes, text beside the box,
    // or a hidden box derive nothing — loud drift, so the previous
    // cache stands and the shape gets captured instead of guessed.
    let grid = |all_cell: &str| {
        format!(
            "<table>{REAL_HEADER}<tr><td>{all_cell}</td><td>MOCK301</td>\
             <td>Mock</td><td>3</td><td>Theory</td><td>Regular</td></tr></table>"
        )
    };
    for all_cell in [
        "<input type=\"checkbox\">",
        "<input type=\"checkbox\" checked>",
        "<input type=\"checkbox\" disabled>",
        "",
        "Registered",
        "<input type=\"checkbox\" checked disabled>Registered",
        "<input type=\"checkbox\" checked disabled>\
         <input type=\"checkbox\" checked disabled>",
        "<span style=\"display:none\">\
         <input type=\"checkbox\" checked disabled></span>",
        "<input type=\"checkbox\" checked disabled hidden>",
        "<input type=\"text\" checked disabled>",
    ] {
        let detail = assert_layout(parse_exam_registration(&grid(all_cell), NOW));
        assert!(
            detail.contains("All cell"),
            "drift must name the All cell shape: {detail}"
        );
    }
    // Attribute spelling/order/case is HTML, not data: the same
    // checked+disabled state in ASP.NET dress still derives.
    for all_cell in [
        "<input disabled=\"disabled\" checked=\"checked\" type=\"checkbox\">",
        "<INPUT TYPE=\"CHECKBOX\" CHECKED DISABLED>",
        "<label><input type='checkbox' checked disabled></label>",
    ] {
        let data = parse_exam_registration(&grid(all_cell), NOW)
            .expect("checked+disabled spelling parses");
        assert!(data.rows.first().expect("one row").is_registered());
    }
    // One uncaptured row among good ones fails the whole page: no
    // partial payload that silently drops a registration.
    let html = format!(
        "<table>{REAL_HEADER}{}\
         <tr><td><input type=\"checkbox\"></td><td>MOCK302</td><td>Mock</td>\
         <td>3</td><td>Theory</td><td>Regular</td></tr></table>",
        real_row("MOCK301", "Mock", "3", "Theory", "Regular")
    );
    assert_layout(parse_exam_registration(&html, NOW));
}

#[test]
fn real_empty_grid_is_empty_but_keeps_typed_term() {
    for html in [
        format!("<table>{REAL_HEADER}</table>"),
        format!(
            "<table>{REAL_HEADER}\
             <tr><td colspan=\"6\">No records found</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}<tr><td></td><td></td><td></td><td></td>\
             <td></td><td></td></tr>\
             <tr><td colspan=\"6\">1 2 3</td></tr></table>"
        ),
    ] {
        let data = parse_exam_registration(&html, NOW).expect("empty grid parses");
        assert!(data.rows.is_empty(), "{html}");
        assert!(pagespec::EXAM_REGISTRATION.is_empty(&data));
    }
    // Header term survives an empty grid through the typed fields.
    let html = format!(
        "<table><tr><td>Session :</td><td>MOCK 2026</td>\
         <td>Semester :</td><td>III</td></tr></table>\
         <table>{REAL_HEADER}</table>"
    );
    let data = parse_exam_registration(&html, NOW).expect("empty grid parses");
    assert!(data.rows.is_empty());
    assert_eq!(data.session.as_deref(), Some("MOCK 2026"));
    assert_eq!(data.semester.as_deref(), Some("III"));
}

#[test]
fn real_login_bounce_is_session_expired_not_drift() {
    let html = "<html><body><form><input type=\"text\" name=\"u\">\
                <input type=\"password\" name=\"p\"></form></body></html>";
    assert_eq!(
        parse_exam_registration(html, NOW),
        Err(ErpError::SessionExpired)
    );
}

#[test]
fn real_drifted_rows_fail_the_whole_page() {
    let good = real_row("MOCK301", "Mock", "3", "Theory", "Regular");
    for html in [
        // Blank printed columns: the real grid prints every column.
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td></td>\
             <td>Mock</td><td>3</td><td>Theory</td><td>Regular</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td>MOCK301</td>\
             <td></td><td>3</td><td>Theory</td><td>Regular</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td>MOCK301</td>\
             <td>Mock</td><td></td><td>Theory</td><td>Regular</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td>MOCK301</td>\
             <td>Mock</td><td>3</td><td></td><td>Regular</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td>MOCK301</td>\
             <td>Mock</td><td>3</td><td>Theory</td><td></td></tr></table>"
        ),
        // Wrong width: a column vanished or appeared.
        format!(
            "<table>{REAL_HEADER}<tr><td>{CHECKED_DISABLED}</td><td>MOCK301</td>\
             <td>Mock</td><td>3</td><td>Regular</td></tr></table>"
        ),
        format!(
            "<table>{REAL_HEADER}{good}\
                 <tr><td>{CHECKED_DISABLED}</td><td>MOCK302</td><td>Mock</td>\
                 <td>3</td><td>Theory</td><td>Regular</td><td>extra</td></tr></table>"
        ),
        // A lone unspanned cell is a drifted row, not a footnote.
        format!("<table>{REAL_HEADER}<tr><td>MOCK301</td></tr></table>"),
    ] {
        assert_layout(parse_exam_registration(&html, NOW));
    }

    // Identity cells refuse control characters without echoing them.
    let bad_code = "MOCK\u{7}301";
    let detail = assert_layout(parse_exam_registration(
        &format!(
            "<table>{REAL_HEADER}{}</table>",
            real_row(bad_code, "Mock", "3", "Theory", "Regular")
        ),
        NOW,
    ));
    assert!(!detail.contains(bad_code), "error must not echo the code");
}

#[test]
fn real_payment_value_stripped_subject_name_preserved() {
    // A payment state hiding in Exam Type never reaches the cache,
    // while a course named like a payment topic is subject matter.
    let html = format!(
        "<table>{REAL_HEADER}{}</table>",
        real_row("MOCK401", "Payment Systems", "3", "Theory", "Fee Paid")
    );
    let data = parse_exam_registration(&html, NOW).expect("grid parses");
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_name.as_deref(), Some("Payment Systems"));
    assert_eq!(
        parsed.extra,
        vec![
            LabelValue {
                label: "Credit".to_string(),
                value: "3".to_string(),
            },
            LabelValue {
                label: "Course Type".to_string(),
                value: "Theory".to_string(),
            },
        ]
    );
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(!json.contains("Fee Paid"), "payment value was carried");
}

#[test]
fn real_repeated_and_split_exact_headers_merge_same_grid() {
    // Paging repeats the exact header inside one table; a split
    // grid repeats it in a second table. Rows keep printed order.
    let html = format!(
        "<table>{REAL_HEADER}{}{REAL_HEADER}{}</table>\
         <table>{REAL_HEADER}{}</table>",
        real_row("MOCK301", "Mock A", "3", "Theory", "Regular"),
        real_row("MOCK302", "Mock B", "1", "Practical", "Regular"),
        real_row("MOCK303", "Mock C", "2", "Theory", "Regular"),
    );
    let data = parse_exam_registration(&html, NOW).expect("split grid parses");
    assert_eq!(data.rows.len(), 3);
    let codes: Vec<Option<&str>> = data
        .rows
        .iter()
        .map(|row| row.course_code.as_deref())
        .collect();
    assert_eq!(
        codes,
        vec![Some("MOCK301"), Some("MOCK302"), Some("MOCK303")]
    );
}

#[test]
fn real_script_comment_and_hidden_lookalikes_invent_nothing() {
    // A fake exact grid in a script/comment is text, not markup; a
    // hidden span's id-like text is not printed and never carried.
    let html = format!(
        r#"<html><head><script>
        var x = "<table>{REAL_HEADER}{}</table>";
      </script></head><body>
      <!-- <table>{REAL_HEADER}{}</table> -->
      <table>{REAL_HEADER}
        <tr><td>{CHECKED_DISABLED}</td>
            <td>MOCK301<span style="display:none">HIDDEN-ID</span></td>
            <td>Mock &amp; Ünïcode — Papers</td><td>3</td>
            <td>Theory</td><td>Regular</td></tr>
      </table></body></html>"#,
        real_row("FAKE101", "Fake", "3", "Theory", "Regular"),
        real_row("FAKE102", "Fake", "3", "Theory", "Regular"),
    );
    let data = parse_exam_registration(&html, NOW).expect("real grid parses");
    assert_eq!(data.rows.len(), 1);
    let parsed = data.rows.first().expect("one row");
    assert_eq!(parsed.course_code.as_deref(), Some("MOCK301"));
    assert_eq!(
        parsed.course_name.as_deref(),
        Some("Mock & Ünïcode — Papers")
    );
    let json = serde_json::to_string(&data).expect("serializes");
    assert!(!json.contains("FAKE"), "script/comment grid invented rows");
    assert!(!json.contains("HIDDEN-ID"), "hidden text was carried");
}

#[test]
fn real_many_rows_keep_printed_order() {
    let mut html = format!("<table>{REAL_HEADER}");
    for i in 0..100 {
        html.push_str(&real_row(
            &format!("MOCK{i:03}"),
            "Mock Course",
            "3",
            "Theory",
            "Regular",
        ));
    }
    html.push_str("</table>");
    let data = parse_exam_registration(&html, NOW).expect("many rows parse");
    assert_eq!(data.rows.len(), 100);
    assert_eq!(
        data.rows.first().and_then(|row| row.course_code.as_deref()),
        Some("MOCK000")
    );
    assert_eq!(
        data.rows.last().and_then(|row| row.course_code.as_deref()),
        Some("MOCK099")
    );
    assert!(data.rows.iter().all(|row| row.is_registered()));
}
