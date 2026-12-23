//! Group E audit regressions: each test pins one fixed finding so it
//! cannot silently come back. Fixtures are MOCK (invented values).

use erp_proto::auth::{AttemptGate, FailureKind, GateRefusal, LockState, UNKNOWN_LOCKOUT_CAP_SECS};
use erp_proto::error::ErpError;
use erp_proto::http::Request;
use erp_proto::pagespec::{self, Query};
use erp_proto::parsers::{attendance, attendance_history, notices, timetable};
use erp_proto::term::{TermKey, TermKeyError, escape_cache_segment};
use erp_proto::types::{
    AttendanceCourse, CourseType, FeeInstallment, FeeKind, FeeRow, FeeStatus,
    InternalMarkComponent, InternalMarksCourse, OdRule, PercentConsistency, RecordRow,
};

const NOW: u64 = 1_767_225_600;

fn course(total: u32, present: u32, od: u32) -> AttendanceCourse {
    AttendanceCourse {
        course_code: "MOCK101".into(),
        course_name: "Mock".into(),
        course_type: CourseType::Theory,
        component: None,
        faculty_name: None,
        classes_total: total,
        classes_present: present,
        classes_absent: total.saturating_sub(present + od),
        classes_od: Some(od),
        erp_percent: None,
        history: Vec::new(),
    }
}

#[test]
fn planner_is_exact_at_the_threshold_boundary() {
    // 30/40 = 75% exactly: zero skippable, zero needed. Float headroom
    // must never round this into a free skip.
    let exact = course(40, 30, 0);
    assert_eq!(exact.skippable(75.0), 0);
    assert_eq!(exact.classes_needed(75.0), 0);
    // 33/40: skip 4 -> 33/44 = 75% exactly; a 5th breaks it.
    assert_eq!(course(40, 33, 0).skippable(75.0), 4);
    // Threshold quantises up: 75.001% is stricter than 75%.
    assert_eq!(course(40, 33, 0).skippable(75.001), 3);
    // 0% threshold: unbounded headroom sentinel, nothing needed.
    assert_eq!(exact.skippable(0.0), u32::MAX);
    assert_eq!(exact.classes_needed(0.0), 0);
    // Brute-force agreement across a grid, exact integer check.
    for total in 1..=60_u32 {
        for present in 0..=total {
            let c = course(total, present, 0);
            let skip = c.skippable(75.0);
            if u64::from(present) * 100 >= 75 * u64::from(total) {
                assert!(
                    u64::from(present) * 100 >= 75 * u64::from(total + skip),
                    "{present}/{total} skip {skip} drops below 75%"
                );
                assert!(
                    u64::from(present) * 100 < 75 * u64::from(total + skip + 1),
                    "{present}/{total} skip {skip} is not maximal"
                );
            } else {
                assert_eq!(skip, 0, "{present}/{total} below line, no skips");
            }
            let need = c.classes_needed(75.0);
            assert!(
                u64::from(present + need) * 100 >= 75 * u64::from(total + need),
                "{present}/{total} need {need} still below 75%"
            );
            if need > 0 {
                assert!(
                    u64::from(present + need - 1) * 100 < 75 * u64::from(total + need - 1),
                    "{present}/{total} need {need} is not minimal"
                );
            }
        }
    }
}

#[test]
fn corrupt_counts_and_percents_never_display() {
    let mut c = course(10, 12, 0);
    assert_eq!(c.computed_percent(), None, "present > total");
    c.erp_percent = Some(f32::NAN);
    assert_eq!(c.percent(), None);
    assert_eq!(c.percent_consistency(), PercentConsistency::NoErpPercent);
    c.erp_percent = Some(150.0);
    assert_eq!(c.percent_consistency(), PercentConsistency::NoErpPercent);
    assert_eq!(
        course(10, 5, 0).computed_percent_with_rule(OdRule::Unknown),
        None
    );
}

#[test]
fn fee_cleared_never_nets_rows_or_ignores_instalments() {
    let row = |excess: i64, outstanding: i64| FeeRow {
        year: "2099".into(),
        semester: None,
        category: "Mock".into(),
        applied_paise: 0,
        paid_paise: 0,
        excess_paise: excess,
        outstanding_paise: outstanding,
        receipt_date: None,
        receipt_no: None,
        cancelled: None,
    };
    let mut status = FeeStatus {
        kind: FeeKind::Academic,
        // One row still outstanding, another overpaid into Excess:
        // the excess must not net the outstanding row away.
        rows: vec![row(0, 10_000), row(10_000, 0)],
        installments: Vec::new(),
        fetched_at_unix: NOW,
    };
    assert!(
        !status.is_cleared(),
        "excess must not mask an outstanding row"
    );
    status.rows = vec![row(0, 0)];
    assert!(status.is_cleared());
    status.installments.push(FeeInstallment {
        label: None,
        due_date: None,
        fine_paise: None,
        payable_paise: Some(500),
    });
    assert!(!status.is_cleared(), "positive instalment blocks cleared");
}

#[test]
fn obtained_total_rejects_poisoned_components() {
    let mk = |obtained: Option<f32>| InternalMarksCourse {
        course_code: "MOCK101".into(),
        course_name: None,
        obtained: None,
        components: vec![InternalMarkComponent {
            assessment_type: "Mock".into(),
            obtained,
            max: Some(20.0),
        }],
    };
    assert_eq!(mk(Some(18.0)).obtained_total(), Some(18.0));
    assert_eq!(mk(Some(f32::NAN)).obtained_total(), None);
    assert_eq!(mk(Some(-1.0)).obtained_total(), None);
    assert_eq!(mk(None).obtained_total(), None);
}

#[test]
fn absurd_lockout_wait_becomes_unknown_duration_with_an_exit() {
    let mut gate = AttemptGate::new();
    let permit = gate.begin(true, 1_000).expect("attempt");
    gate.record_failure(permit, FailureKind::LockedOut, Some(u64::MAX), 1_000);
    assert_eq!(gate.lock_state(), LockState::UnknownDuration);
    // Bounded by the unknown-duration cap, with the deadline
    // shown — not an indefinite trap (the user-confirms exit has
    // no app caller).
    assert_eq!(
        gate.begin(true, 1_000).err(),
        Some(GateRefusal::LockedOut {
            until_unix: Some(1_000 + UNKNOWN_LOCKOUT_CAP_SECS)
        })
    );
    gate.clear_lockout_after_user_confirms(1_000);
    assert!(gate.begin(true, 1_031).is_ok(), "exit works after cooldown");
}

#[test]
fn term_labels_bounded_and_segments_collision_free() {
    let long = "x".repeat(129);
    assert_eq!(TermKey::new(long, "Sem 5"), Err(TermKeyError::TooLong));
    assert_ne!(escape_cache_segment(""), escape_cache_segment("\0"));
    assert_eq!(escape_cache_segment("NUL"), "%4EUL");
    assert_eq!(escape_cache_segment("lpt9"), "%6Cpt9");
}

#[test]
fn request_debug_never_prints_a_fake_scheme() {
    let req = Request::get("hunter2secret://example.invalid/path?tok=1");
    let shown = format!("{req:?}");
    assert!(!shown.contains("hunter2secret"), "{shown}");
    let req = Request::get("HTTPS://example.invalid/path");
    assert!(format!("{req:?}").contains("https://example.invalid"));
}

#[test]
fn excluded_payment_label_matches_in_any_section_and_shape() {
    for (section, label) in [
        ("Academic", "Online Payment"),
        ("Renamed Section", "online-payment"),
        ("Examination", "Online Payment."),
        ("", "ONLINE  PAYMENT   HOSTEL"),
        // Real-menu payment items without a payment/pay word.
        ("Academic", "Payment History"),
        ("Academic", "Apply for Exam Fees"),
        ("Renamed Section", "apply-for-exam-fees"),
    ] {
        assert!(
            pagespec::is_excluded_menu_label(section, label),
            "{section}/{label}"
        );
    }
    assert!(!pagespec::is_excluded_menu_label(
        "Academic",
        "Student Complete Detail"
    ));
}

#[test]
fn require_arg_trims_and_refuses_conflicts_and_controls() {
    let term = TermKey::new("2099-2100", "Sem 5").expect("term");
    let query = Query {
        term: Some(&term),
        args: &[("course_code", "  MOCK301  ")],
        discovered_href: None,
    };
    assert_eq!(query.require_arg("course_code"), Ok("MOCK301"));
    let conflict = Query {
        term: Some(&term),
        args: &[("course_code", "MOCK301"), ("course_code", "MOCK302")],
        discovered_href: None,
    };
    assert!(matches!(
        conflict.require_arg("course_code"),
        Err(ErpError::InvalidArgument(_))
    ));
    let control = Query {
        term: Some(&term),
        args: &[("course_code", "MOCK\u{7}301")],
        discovered_href: None,
    };
    assert!(control.require_arg("course_code").is_err());
}

#[test]
fn hostel_fees_builder_is_disabled_not_pending() {
    let outcome = (pagespec::HOSTEL_FEES.build_request)(&Query::NONE);
    assert!(
        matches!(outcome, Err(ErpError::ConfigurationError(_))),
        "{outcome:?}"
    );
}

#[test]
fn missing_summary_or_popup_identity_fails_loudly() {
    let fixture = include_str!("../fixtures/attendance.html");
    let drifted = fixture.replace("data-mock-summary-total=", "data-mock-summary-totals=");
    assert!(attendance::parse_attendance(&drifted, NOW).is_err());
    let popup = include_str!("../fixtures/attendance_history.html");
    let drifted = popup.replace("data-mock-course-code=", "data-mock-course=");
    assert!(attendance_history::parse_attendance_history(&drifted, NOW).is_err());
}

#[test]
fn notice_attachment_url_never_stored_whatever_its_shape() {
    let fixture = include_str!("../fixtures/notices.html");
    // The mutation target must exist exactly once: without this, a
    // fixture URL change makes every replace below a no-op and the
    // whole hostile-URL sweep passes vacuously on the original URL.
    assert_eq!(
        fixture
            .matches("https://example.invalid/mock-notice-attachment")
            .count(),
        1,
        "mutation target present exactly once"
    );
    for hostile in [
        "javascript:alert(1)",
        "/enc-session-href/attachment",
        "https://user:pw@example.invalid/x",
        "http://example.invalid/x",
        // The session href made absolute: still a session secret, on
        // this ERP instance, a subdomain, or any MasterSoft instance.
        // Case, a root dot and the default port do not launder it.
        "https://mitaoe.mastersofterp.in/enc-href/attachment",
        "HTTPS://MITAOE.MASTERSOFTERP.IN.:443/enc-href/attachment",
        "https://files.mitaoe.mastersofterp.in/attachment",
        "https://other.mastersofterp.in/enc-href/attachment",
        "https://mastersofterp.in/enc-href/attachment",
        // Session/credential markers on an otherwise public host,
        // including percent-encoded and double-encoded spellings, a
        // signed-URL query, a nested redirect target and a fragment.
        "https://example.edu/x;jsessionid=abc123",
        // Matrix parameters in the path carry the same short
        // credential keys as the query: `;sid=`/`;auth=` must drop
        // exactly like `?sid=`/`?auth=`, wherever in the path they
        // sit and however they are percent-encoded.
        "https://example.edu/x;sid=abc123",
        "https://example.edu/x;auth=abc123",
        "https://example.edu/notices/exam.pdf;sig=abc123",
        "https://example.edu/a;lang=en;key=abc123/exam.pdf",
        "https://example.edu/x%3bsid%3dabc123",
        "https://example.edu/x;jwt=abc123",
        "https://example.edu/x;hash=abc123&expires=1893456000",
        "https://example.edu/x?sid=abc123",
        "https://example.edu/x?auth=abc123",
        "https://example.edu/x?key=abc123",
        // Credential keys beyond sid/sig/auth/key, including the
        // signed-URL `hash` (with and without `expires`) and the
        // OAuth/magic-link `code`: all fail-closed.
        "https://example.edu/x?jwt=abc123",
        "https://example.edu/x?access_key=abc123",
        "https://example.edu/x?hash=abc123&expires=1893456000",
        "https://example.edu/x?hash=abc123",
        "https://example.edu/x?bearer=abc123",
        "https://example.edu/x?pwd=abc123",
        "https://example.edu/x?otp=123456",
        "https://example.edu/x?code=abc123",
        // Credential as a path segment name with the value as the
        // following segment: no `=` for the pair scan to catch, so
        // `/jwt/<value>`-shaped hrefs must drop on the segment rule,
        // nested, percent-encoded, behind an empty segment, and
        // under the same spelling variants as query keys.
        "https://example.edu/jwt/abc123",
        "https://example.edu/auth/abc123",
        "https://example.edu/sid/abc123",
        "https://example.edu/code/abc123",
        "https://example.edu/hash/abc123",
        "https://example.edu/key/abc123",
        "https://example.edu/otp/abc123",
        "https://example.edu/sig/abc123",
        "https://example.edu/bearer/abc123",
        "https://example.edu/pwd/abc123",
        "https://example.edu/passcode/abc123",
        "https://example.edu/access_key/abc123",
        "https://example.edu/private-key/abc123",
        "https://example.edu/notices/auth/abc123/exam.pdf",
        "https://example.edu/%6a%77%74/abc123",
        "https://example.edu/auth//abc123",
        "https://example.edu/my_auth/abc123",
        "https://example.edu/authCode/abc123",
        "https://example.edu/authcode/abc123",
        "https://example.edu/code_value/abc123",
        "https://example.edu/sid[0]/abc123",
        // Query/matrix key spelling variants of the same credential
        // keys: camelCase, separator-less compounds, snake/kebab/dot
        // suffixes and bracketed array keys.
        "https://example.edu/x?authCode=abc123",
        "https://example.edu/x?otpCode=abc123",
        "https://example.edu/x?accessCode=abc123",
        "https://example.edu/x?authcode=abc123",
        "https://example.edu/x?OTPCode=abc123",
        "https://example.edu/x?sid[]=abc123",
        "https://example.edu/x?sid[0]=abc123",
        "https://example.edu/x?sid.=abc123",
        "https://example.edu/x?my_auth=abc123",
        "https://example.edu/x?my-auth=abc123",
        "https://example.edu/x?my.auth=abc123",
        "https://example.edu/x?auth_code=abc123",
        "https://example.edu/x?code_value=abc123",
        "https://example.edu/x;authCode=abc123",
        "https://example.edu/x;my_auth=abc123",
        // Bare `pass`, CAS `ticket`, `hmac`, `nonce`, `pin` and
        // `md5` are credential keys too, in every position a
        // `key=value` pair or a value-bearing segment can hide:
        // query, matrix parameter and path segment. Spelling
        // variants (snake/camel/percent-encoded, `md5` behind a
        // separator or qualifier) drop exactly like the bare key.
        "https://example.edu/x?pass=abc123",
        "https://example.edu/x?ticket=ST-mock123",
        "https://example.edu/x?hmac=abc123",
        "https://example.edu/x?nonce=abc123",
        "https://example.edu/x?pin=1234",
        "https://example.edu/x?md5=abc123",
        "https://example.edu/exam.pdf;pass=abc123",
        "https://example.edu/exam.pdf;ticket=ST-mock123",
        "https://example.edu/exam.pdf;hmac=abc123",
        "https://example.edu/exam.pdf;nonce=abc123",
        "https://example.edu/exam.pdf;pin=1234",
        "https://example.edu/exam.pdf;md5=abc123",
        "https://example.edu/pass/abc123",
        "https://example.edu/ticket/ST-mock123",
        "https://example.edu/hmac/abc123",
        "https://example.edu/nonce/abc123",
        "https://example.edu/pin/1234",
        "https://example.edu/md5/abc123",
        "https://example.edu/x?my_pass=abc123",
        "https://example.edu/x?accessTicket=ST-mock123",
        "https://example.edu/x?hmacValue=abc123",
        "https://example.edu/x?nonce_value=abc123",
        "https://example.edu/x?pinCode=1234",
        "https://example.edu/x?my_md5=abc123",
        "https://example.edu/x?%70ass=abc123",
        "https://example.edu/my_ticket/ST-mock123",
        "https://example.edu/md5_value/abc123",
        "https://example.edu/x?session_id=abc123",
        "https://example.edu/%73ession/abc123",
        "https://example.edu/%2573ession/abc123",
        "https://example.edu/x?access_token=abc123",
        "https://example.edu/x?X-Amz-Signature=abc123",
        "https://example.edu/x?next=https://127.0.0.1/admin",
        "https://example.edu/x#token=abc123",
        // Localhost, private/special-use names and bare LAN names.
        "https://localhost/attachment",
        "https://foo.localhost/attachment",
        "https://LOCALHOST./attachment",
        "https://printer.local/attachment",
        "https://server.internal/attachment",
        "https://host.home.arpa/attachment",
        "https://intranet/attachment",
        "https://localhost.example.edu/attachment",
        "https://127.0.0.1.nip.io/attachment",
        "https://192-168-1-1.sslip.io/attachment",
        // Loopback wildcard names resolve to 127.0.0.1 by design.
        "https://localtest.me/attachment",
        "https://foo.localtest.me/attachment",
        "https://lvh.me/attachment",
        "https://foo.lvh.me/attachment",
        "https://traefik.me/attachment",
        "https://127.0.0.1.traefik.me/attachment",
        // IP literals: loopback, private, link-local metadata, the
        // unspecified address and a public address alike, in dotted,
        // short, integer, hex, octal-looking and IPv6 spellings.
        "https://127.0.0.1/attachment",
        "https://127.0.0.1./attachment",
        "https://10.0.0.5/attachment",
        "https://172.16.0.1/attachment",
        "https://192.168.1.1/attachment",
        "https://169.254.169.254/latest/meta-data",
        "https://0.0.0.0/attachment",
        "https://8.8.8.8/attachment",
        "https://127.1/attachment",
        "https://2130706433/attachment",
        "https://0x7f000001/attachment",
        "https://0x7f.0.0.1/attachment",
        "https://0177.0.0.1/attachment",
        "https://[::1]/attachment",
        "https://[fe80::1]/attachment",
        "https://[2606:4700:4700::1111]/attachment",
        // Non-default or malformed ports, malformed hosts.
        "https://example.edu:8443/attachment",
        "https://example.edu:0/attachment",
        "https://example.edu:abc/attachment",
        "https://example.edu:443:443/attachment",
        "https://bad_host.example.edu/attachment",
        "https://-bad.example.edu/attachment",
        "https://example..edu/attachment",
    ] {
        let mutated = fixture.replace("https://example.invalid/mock-notice-attachment", hostile);
        let data = notices::parse_notices(&mutated, NOW).expect("parses");
        let attachment = data.notices[0].attachment.as_ref().expect("label kept");
        assert_eq!(attachment.url, None, "{hostile} must not persist");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
    }
    // Plain public https URLs are dropped exactly like hostile
    // ones: the URL is never stored, whatever its shape — only the
    // label survives and the host re-discovers the target live.
    for public in [
        "https://example.invalid/mock-notice-attachment",
        "https://cdn.example.edu/notices/exam.pdf?file=notice-1",
        "https://cdn.example.edu/notices/exam.pdf?file=notice-1&id=42&page=2",
        // Benign matrix parameters and innocent words containing a
        // credential key as a substring (`author`, `hash-table`,
        // `monkey`, `keyboard`): dropped like everything else.
        "https://example.edu/notices;lang=en/exam.pdf?file=notice-1",
        "https://example.edu/author/hash-table.pdf?monkey=1&keyboard=2",
        // Innocent segment names and keys containing a credential
        // substring, including `hash-table` as a query key, and a
        // credential segment with no following value segment.
        "https://example.edu/author/jane/hash-table/intro?monkey=1&author=2&hash-table=3",
        "https://example.edu/monkey/business?keyboard=2&barcode=3",
        // Innocent words merely containing `pass`/`ticket`/`pin`
        // (`passage`, `ticketing`, `pinned`, `compass`) as segments
        // and as query keys.
        "https://example.edu/passage/ticketing?passage=1&ticketing=2&pinned=3&compass=4",
        "https://example.edu/auth",
        "https://example.edu/jwt/",
        "https://example.edu/sid/?file=notice-1",
        "Https://EXAMPLE.EDU:443/notices/exam.pdf",
        "https://example.edu./notices/exam.pdf",
        "https://123.example.edu/notices/exam.pdf",
    ] {
        let mutated = fixture.replace("https://example.invalid/mock-notice-attachment", public);
        let data = notices::parse_notices(&mutated, NOW).expect("parses");
        let attachment = data.notices[0].attachment.as_ref().expect("label kept");
        assert_eq!(attachment.url, None, "{public} must not persist");
        assert_eq!(attachment.label.as_deref(), Some("View Attachment"));
    }
}

#[test]
fn reversed_slot_range_derives_no_minutes() {
    let fixture = include_str!("../fixtures/timetable.html");
    // Unconditional: if the fixture stops carrying this slot, the
    // test must fail, not silently pass without checking anything.
    assert!(fixture.contains("09:00-10:00"), "mutation target present");
    let mutated = fixture.replace("09:00-10:00", "10:00-09:00");
    assert_ne!(mutated, fixture);
    let data = timetable::parse_timetable(&mutated, NOW).expect("parses");
    let reversed: Vec<_> = data
        .slots
        .iter()
        .filter(|s| s.slot_label == "10:00-09:00")
        .collect();
    assert!(!reversed.is_empty(), "reversed slot present after mutation");
    assert!(
        reversed
            .iter()
            .all(|s| s.start_min.is_none() && s.end_min.is_none()),
        "reversed slot must not carry minutes"
    );
}

#[test]
fn record_row_status_is_recomputed_on_deserialize() {
    // A corrupt/hand-edited cache must not display a status its own
    // fields contradict: the stored `status` is derived data and is
    // recomputed from `fields`, never trusted from the wire.
    let forged: RecordRow = serde_json::from_str(
        r#"{"fields":[{"label":"Status","value":"Pending"}],"status":"Approved"}"#,
    )
    .expect("row deserializes");
    assert_eq!(forged.status.as_deref(), Some("Pending"));
    // Conflicting statuses withhold, stored value notwithstanding.
    let conflict: RecordRow = serde_json::from_str(
        r#"{"fields":[{"label":"Status","value":"Pending"},
                      {"label":"status","value":"Approved"}],
            "status":"Approved"}"#,
    )
    .expect("row deserializes");
    assert_eq!(conflict.status, None);
    assert_eq!(conflict.get("status"), None, "no first-wins bypass");
    // A consistent row round-trips unchanged.
    let honest: RecordRow = serde_json::from_str(
        r#"{"fields":[{"label":"Status","value":"Pending"}],"status":"Pending"}"#,
    )
    .expect("row deserializes");
    let json = serde_json::to_string(&honest).expect("serializes");
    let back: RecordRow = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(back, honest);
}

#[test]
fn oversized_body_is_refused() {
    let mut body = String::from("MOCK FIXTURE");
    body.push_str(&"x".repeat(16 * 1024 * 1024));
    assert!(notices::parse_notices(&body, NOW).is_err());
}
