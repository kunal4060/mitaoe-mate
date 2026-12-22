//! Student Information (`profile`) parser tests. All values invented.
//! Structure per docs/ERP-DATA-LAYER.md: Academic → Student Information,
//! typed identity fields plus generic `extra`, columns beyond identity
//! unverified. Payment and credential fields never reach the cache.

use erp_proto::ErpError;
use erp_proto::parsers::profile::{PAGE, parse_profile};

const NOW: u64 = 1_767_225_600;

fn page(attrs: &str) -> String {
    format!("<!-- MOCK FIXTURE --><html><body {attrs}></body></html>")
}

fn labels(data: &erp_proto::types::StudentProfile) -> Vec<&str> {
    data.extra
        .iter()
        .map(|field| field.label.as_str())
        .collect()
}

#[test]
fn fixture_parses_every_typed_field_and_extra() {
    let data =
        parse_profile(include_str!("../fixtures/profile.html"), NOW).expect("mock fixture parses");
    assert_eq!(PAGE, "profile");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.programme.as_deref(), Some("B.Tech"));
    assert_eq!(data.branch.as_deref(), Some("Mock Computer Engineering"));
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.division.as_deref(), Some("M"));
    assert_eq!(data.batch.as_deref(), Some("M1"));
    assert_eq!(data.email.as_deref(), Some("mock.student@example.invalid"));
    // The fixture prints no phone: absent is `None`, never invented.
    assert_eq!(data.phone, None);
    assert_eq!(labels(&data), vec!["Admission Year", "Category"]);
    assert_eq!(data.extra[0].value, "2024");
    assert_eq!(data.extra[1].value, "Mock");
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn name_only_page_parses_with_everything_else_absent() {
    let data = parse_profile(&page(r#"data-mock-name="Mock Student""#), 0)
        .expect("name-only profile parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn, None);
    assert_eq!(data.programme, None);
    assert_eq!(data.branch, None);
    assert_eq!(data.semester, None);
    assert_eq!(data.division, None);
    assert_eq!(data.batch, None);
    assert_eq!(data.email, None);
    assert_eq!(data.phone, None);
    assert!(data.extra.is_empty());
    assert_eq!(data.fetched_at_unix, 0, "stamp passes through verbatim");
}

#[test]
fn missing_blank_or_conflicting_name_is_drift() {
    for attrs in [
        "",
        r#"data-mock-prn="MOCK0000001""#,
        r#"data-mock-name="""#,
        r#"data-mock-name="   ""#,
        // Two different names: ambiguous identity, never first-wins.
        r#"data-mock-name="Mock One" data-mock-name="Mock Two""#,
    ] {
        let err = parse_profile(&page(attrs), NOW).expect_err("nameless profile is drift");
        assert!(
            matches!(&err, ErpError::UnrecognisedLayout { page, .. } if page == "profile"),
            "layout error names the page: {err}"
        );
    }
    // Agreeing duplicates (padding aside) are the same name.
    let data = parse_profile(
        &page(r#"data-mock-name="Mock Student" data-mock-name="  Mock Student  ""#),
        NOW,
    )
    .expect("agreeing duplicate name parses");
    assert_eq!(data.name, "Mock Student");
}

#[test]
fn unrecognised_layout_never_parses_empty() {
    for html in [
        String::new(),
        "<html><body>Student Information</body></html>".to_string(),
        // Attributes without the mock marker are not a recognised layout.
        r#"<body data-mock-name="Mock Student">"#.to_string(),
        "<!-- MOCK FIXTURE -->".to_string(),
        "<!-- MOCK FIXTURE --><<<>>>".to_string(),
        // Truncated attribute value.
        "<!-- MOCK FIXTURE --><body data-mock-name=\"Mock Student".to_string(),
    ] {
        assert!(
            parse_profile(&html, NOW).is_err(),
            "must drift, never panic or parse empty: {html:?}"
        );
    }
    // Over the 4 MiB body cap: refused before any scanning.
    let huge = format!(
        "<!-- MOCK FIXTURE --><body data-mock-name=\"Mock Student\">{}</body>",
        "x".repeat(4 * 1024 * 1024)
    );
    assert!(parse_profile(&huge, NOW).is_err());
}

#[test]
fn optional_fields_blank_or_conflicting_are_none_never_first_wins() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="Mock Student" data-mock-prn="MOCK1" data-mock-prn="MOCK2"
               data-mock-email="   " data-mock-phone="0000000000" data-mock-phone="0000000000"
               data-mock-branch="  Mock Branch  ""#,
        ),
        NOW,
    )
    .expect("profile parses");
    assert_eq!(data.prn, None, "conflicting PRNs are withheld");
    assert_eq!(data.email, None, "blank is absent, not Some(\"\")");
    assert_eq!(
        data.phone.as_deref(),
        Some("0000000000"),
        "agreeing duplicates yield the value"
    );
    assert_eq!(data.branch.as_deref(), Some("Mock Branch"), "trimmed");
}

#[test]
fn entities_decode_and_unicode_survives_verbatim() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="Mock विद्यार्थी" data-mock-branch="Mock &amp; Co &quot;Branch&quot;"
               data-mock-email="not-an-email""#,
        ),
        NOW,
    )
    .expect("profile parses");
    assert_eq!(data.name, "Mock विद्यार्थी");
    assert_eq!(data.branch.as_deref(), Some("Mock & Co \"Branch\""));
    // No format validation is invented for unverified columns: the
    // printed value rides verbatim.
    assert_eq!(data.email.as_deref(), Some("not-an-email"));
}

#[test]
fn control_characters_in_typed_fields_are_drift_and_never_echoed() {
    for key in [
        "name",
        "prn",
        "programme",
        "branch",
        "semester",
        "division",
        "batch",
        "email",
        "phone",
    ] {
        let attrs = if key == "name" {
            format!(r#"data-mock-name="Mock{}SecretName""#, '\u{1}')
        } else {
            format!(
                r#"data-mock-name="Mock Student" data-mock-{key}="Mock{}SecretValue""#,
                '\u{7}'
            )
        };
        let err = parse_profile(&page(&attrs), NOW)
            .expect_err("control character in a typed field is drift");
        assert!(
            !err.to_string().contains("Secret"),
            "error must not echo the page-controlled value: {err}"
        );
    }
}

#[test]
fn extra_rides_verbatim_order_duplicates_and_blanks() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="Mock Student"
               data-mock-fields="  Category  =  Mock  ;Note=a=b;Nickname=;Category=Mock2""#,
        ),
        NOW,
    )
    .expect("profile parses");
    assert_eq!(
        labels(&data),
        vec!["Category", "Note", "Nickname", "Category"],
        "order and duplicates preserved"
    );
    assert_eq!(data.extra[0].value, "Mock", "padding trimmed");
    assert_eq!(data.extra[1].value, "a=b", "value keeps its '='");
    assert_eq!(data.extra[2].value, "", "blank value rides verbatim");
    assert_eq!(data.extra[3].value, "Mock2");
}

#[test]
fn malformed_extra_is_drift_never_silently_dropped() {
    for fields in ["CategoryMock", "=Mock", "Category=Mock;BrokenPart"] {
        let html = page(&format!(
            r#"data-mock-name="Mock Student" data-mock-fields="{fields}""#
        ));
        assert!(
            parse_profile(&html, NOW).is_err(),
            "malformed generic field is drift: {fields}"
        );
    }
    // Field cap: 256 generic fields parse, 257 refuse.
    let at_cap = "A=B;".repeat(256);
    let html = page(&format!(
        r#"data-mock-name="Mock Student" data-mock-fields="{at_cap}""#
    ));
    let data = parse_profile(&html, NOW).expect("256 fields parse");
    assert_eq!(data.extra.len(), 256);
    let over_cap = "A=B;".repeat(257);
    let html = page(&format!(
        r#"data-mock-name="Mock Student" data-mock-fields="{over_cap}""#
    ));
    assert!(parse_profile(&html, NOW).is_err(), "257 fields refuse");
}

#[test]
fn payment_fields_in_extra_never_reach_the_cache() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="Mock Student"
               data-mock-fields="Category=Mock;Fee Status=MockPaid;Payment=MockPay;Pay Now=MockAction;Receipt No=MockR1;UPI Id=MockUpi;HDFC Gateway=MockGw;Transaction Id=MockTx;Feedback=MockFb;Due Date=2027-01-01""#,
        ),
        NOW,
    )
    .expect("profile parses");
    assert_eq!(
        labels(&data),
        vec!["Category", "Feedback", "Due Date"],
        "payment columns stripped, innocent labels kept (Feedback is not a fee)"
    );
    let cached = serde_json::to_string(&data).expect("profile serialises");
    for stripped in [
        "MockPaid",
        "MockPay",
        "MockAction",
        "MockR1",
        "MockUpi",
        "MockGw",
        "MockTx",
    ] {
        assert!(
            !cached.contains(stripped),
            "payment value {stripped} reached the cache JSON"
        );
    }
}

#[test]
fn credential_fields_in_extra_are_never_stored_or_logged() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="Mock Student"
               data-mock-fields="Category=Mock;Password=MockPw1;UserPassword=MockPw2;OTP Code=000000;TOTP=111111;Access Token=MockTok;Client Secret=MockSec;API Key=MockApi;apiKey=MockApi2;Private Key=MockPriv;Credentials=MockCred;Passphrase=MockPhrase;PIN=000000;Secretary Name=Mock Secretary;Footpath=Mock Path""#,
        ),
        NOW,
    )
    .expect("profile parses");
    assert_eq!(
        labels(&data),
        vec!["Category", "PIN", "Secretary Name", "Footpath"],
        "credential columns stripped; postal PIN, Secretary and Footpath are not secrets"
    );
    let cached = serde_json::to_string(&data).expect("profile serialises");
    let debugged = format!("{data:?}");
    for stripped in [
        "MockPw1",
        "MockPw2",
        "MockTok",
        "MockSec",
        "MockApi",
        "MockApi2",
        "MockPriv",
        "MockCred",
        "MockPhrase",
    ] {
        assert!(
            !cached.contains(stripped),
            "credential value {stripped} reached the cache JSON"
        );
        assert!(
            !debugged.contains(stripped),
            "credential value {stripped} reached Debug output"
        );
    }
}

#[test]
fn debug_output_redacts_identity_and_extra_values() {
    let data = parse_profile(
        &page(
            r#"data-mock-name="MockSecretName" data-mock-prn="MOCKSECRET1"
               data-mock-email="secret@example.invalid" data-mock-phone="9999999999"
               data-mock-fields="Category=MockSecretCategory""#,
        ),
        NOW,
    )
    .expect("profile parses");
    let debugged = format!("{data:?}");
    for secret in [
        "MockSecretName",
        "MOCKSECRET1",
        "secret@example.invalid",
        "9999999999",
        "MockSecretCategory",
    ] {
        assert!(
            !debugged.contains(secret),
            "Debug leaked {secret}: {debugged}"
        );
    }
}

#[test]
fn name_in_comment_script_or_text_is_not_an_attribute() {
    // The needle as text must neither supply nor veto the real name.
    let html = "<!-- MOCK FIXTURE --><!-- data-mock-name=\"Comment Fake\" -->\
                <script>var x = '<body data-mock-name=\"Script Fake\">';</script>\
                <p>data-mock-name=\"Text Fake\"</p>\
                <body data-mock-name=\"Mock Student\">";
    let data = parse_profile(html, NOW).expect("real attribute parses");
    assert_eq!(data.name, "Mock Student");

    // With no real attribute at all, text alone is drift.
    let html = "<!-- MOCK FIXTURE --><p>data-mock-name=\"Text Fake\"</p>";
    assert!(parse_profile(html, NOW).is_err());
}

#[test]
fn attribute_names_are_case_insensitive_like_html() {
    let data = parse_profile(
        &page(r#"DATA-MOCK-NAME="Mock Student" Data-Mock-PRN="MOCK0000001""#),
        NOW,
    )
    .expect("case-variant attribute names parse");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
}

#[test]
fn oversized_values_fail_or_withhold_never_truncate() {
    // A name past the 64 KiB attribute cap is drift, not a truncated name.
    let big_name = "N".repeat(64 * 1024 + 1);
    let html = page(&format!(r#"data-mock-name="{big_name}""#));
    assert!(parse_profile(&html, NOW).is_err());
    // An oversized optional value is withheld as `None`, never stored
    // truncated; the rest of the profile still parses.
    let big_email = "e".repeat(64 * 1024 + 1);
    let html = page(&format!(
        r#"data-mock-name="Mock Student" data-mock-email="{big_email}""#
    ));
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(data.email, None);
}
