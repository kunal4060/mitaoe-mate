//! Student profile (`profile`) parser tests. All values invented.
//! Real structure (22 Dec 2026,
//! docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): there is **no Student
//! Information menu item**; identity fields live on Student Complete
//! Detail → Personal Details tab (pagespec route), whose exact
//! field shape is uncaptured — the "Student Information" heading
//! shape below is a guessed anchor, not a verified one, and the
//! heading-free name+typed-fields fallback is what a real Personal
//! Details pane would rely on. Typed identity fields plus generic
//! `extra`, columns beyond identity unverified. Payment and
//! credential fields never reach the cache.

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
    // Over the 16 MiB body cap: refused before any scanning.
    let huge = format!(
        "<!-- MOCK FIXTURE --><body data-mock-name=\"Mock Student\">{}</body>",
        "x".repeat(16 * 1024 * 1024)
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
               data-mock-fields="Category=Mock;Username=MockUser;Bank Account No=MockAcct;Password=MockPw1;UserPassword=MockPw2;Change Password=MockPwChange;Old Password=MockPwOld;New Password=MockPwNew;Confirm Password=MockPwConfirm;Login Password=MockPwLogin;Pwd=MockPwdVal;Passwd=MockPasswdVal;OTP Code=MockOtpCode;TOTP=111111;Access Token=MockTok;Client Secret=MockSec;API Key=MockApi;apiKey=MockApi2;Private Key=MockPriv;Credentials=MockCred;Passphrase=MockPhrase;PIN=000000;Secretary Name=Mock Secretary;Footpath=Mock Path""#,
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
        "MockUser",
        "MockAcct",
        "MockPw1",
        "MockPw2",
        "MockPwChange",
        "MockPwOld",
        "MockPwNew",
        "MockPwConfirm",
        "MockPwLogin",
        "MockPwdVal",
        "MockPasswdVal",
        "MockOtpCode",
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

// ---------------------------------------------------------------------------
// Real-layout shape: label/value block under a Student Information
// heading, no mock marker. All values invented.
// ---------------------------------------------------------------------------

fn real_page(body: &str) -> String {
    format!(
        "<html><head><title>MITAOE ERP</title></head><body>\
         <nav><ul><li><a href=\"#\">Student Information</a></li></ul></nav>\
         <div class=\"card\"><div class=\"card-header\">Student Information</div>{body}</div>\
         </body></html>"
    )
}

#[test]
fn real_table_block_parses_typed_and_extra() {
    // Two pairs per row, colon labels, &nbsp;, a nested span and a
    // readonly input value — the shapes an ERP table prints.
    let html = real_page(
        r#"<table>
          <tr><th>Field</th><th>Value</th><th>Field</th><th>Value</th></tr>
          <tr><td>Student Name :</td><td><span>Mock Student</span></td>
              <td>PRN No</td><td>MOCK0000001</td></tr>
          <tr><td>Programme</td><td>: B.Tech</td>
              <td>Branch</td><td>Mock &amp; Computer Engineering</td></tr>
          <tr><td>Semester</td><td>Sem&nbsp;5</td>
              <td>Division</td><td><input type="text" readonly value="M"></td></tr>
          <tr><td>Batch</td><td>M1</td>
              <td>Email ID</td><td>mock.student@example.invalid</td></tr>
          <tr><td>Mobile No</td><td>0000000000</td>
              <td>Admission Year</td><td>2024</td></tr>
          <tr><td>Category</td><td>Mock</td><td>Roll No</td><td>MOCK-42</td></tr>
        </table>"#,
    );
    let data = parse_profile(&html, NOW).expect("real table block parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.programme.as_deref(), Some("B.Tech"));
    assert_eq!(data.branch.as_deref(), Some("Mock & Computer Engineering"));
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
    assert_eq!(data.division.as_deref(), Some("M"));
    assert_eq!(data.batch.as_deref(), Some("M1"));
    assert_eq!(data.email.as_deref(), Some("mock.student@example.invalid"));
    assert_eq!(data.phone.as_deref(), Some("0000000000"));
    // Roll No keeps its printed label in extra: the identifier label is
    // unverified, so it is never renamed into `prn`.
    assert_eq!(labels(&data), vec!["Admission Year", "Category", "Roll No"]);
    assert_eq!(data.extra[2].value, "MOCK-42");
    assert_eq!(data.fetched_at_unix, NOW);
}

#[test]
fn real_form_block_label_for_select_and_dt_dd_parse() {
    let html = real_page(
        r#"<form>
          <div class="form-group"><label for="nm">Student Name</label>
            <input id="nm" type="text" readonly value="Mock Student"></div>
          <div class="form-group"><label>PRN</label><span>MOCK0000001</span></div>
          <div class="row"><div class="col">Branch</div>
            <div class="col">Mock Computer Engineering</div></div>
          <div class="form-group"><label for="sem">Semester</label>
            <select id="sem"><option>Sem 4</option>
            <option selected>Sem 5</option></select></div>
          <dl><dt>Division</dt><dd>M</dd><dt>Category</dt><dd>Mock</dd></dl>
          <p><strong>Batch:</strong> M1</p>
        </form>"#,
    );
    let data = parse_profile(&html, NOW).expect("real form block parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.branch.as_deref(), Some("Mock Computer Engineering"));
    assert_eq!(data.semester.as_deref(), Some("Sem 5"), "selected option");
    assert_eq!(data.division.as_deref(), Some("M"));
    assert_eq!(data.batch.as_deref(), Some("M1"));
    assert_eq!(labels(&data), vec!["Category"]);
}

#[test]
fn real_unclosed_cells_and_inline_known_labels_parse() {
    // Older ERP markup: unclosed td/tr, inline Label: Value text.
    let html = "<html><body><h2>Student Information</h2><table>\
        <tr><td>Student Name<td>Mock Student\
        <tr><td>PRN<td>MOCK0000001\
        <tr><td>Branch<td>Mock Branch</table>\
        <p>Semester: Sem 5</p></body></html>";
    let data = parse_profile(html, NOW).expect("unclosed markup parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.prn.as_deref(), Some("MOCK0000001"));
    assert_eq!(data.branch.as_deref(), Some("Mock Branch"));
    assert_eq!(data.semester.as_deref(), Some("Sem 5"));
}

#[test]
fn real_payment_and_credential_rows_never_reach_the_cache() {
    let html = real_page(
        r##"<table>
          <tr><td>Student Name</td><td>Mock Student</td>
              <td>PRN</td><td>MOCK0000001</td></tr>
          <tr><td>Branch</td><td>Mock Branch</td>
              <td>Fee Status</td><td>MockPaid</td></tr>
          <tr><td>Password</td>
              <td><input type="password" value="MockPw1"></td>
              <td>Username</td><td>MockUser</td></tr>
          <tr><td>Change Password</td><td>MockPwChangeReal</td>
              <td>Confirm Password</td><td>MockPwConfirmReal</td></tr>
          <tr><td>OTP</td><td>MockOtpReal</td>
              <td>Bank Account No</td><td>MockAcct</td></tr>
          <tr><td>Pay Now</td><td><a href="#">MockAction</a></td>
              <td>Feedback</td><td>MockFb</td></tr>
          <tr><td>PIN</td><td>000000</td>
              <td>Category</td><td>Mock</td></tr>
        </table>
        <input type="hidden" name="token" value="MockHiddenTok">"##,
    );
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(labels(&data), vec!["Feedback", "PIN", "Category"]);
    let cached = serde_json::to_string(&data).expect("profile serialises");
    let debugged = format!("{data:?}");
    for stripped in [
        "MockPaid",
        "MockPw1",
        "MockPwChangeReal",
        "MockPwConfirmReal",
        "MockOtpReal",
        "MockUser",
        "MockAcct",
        "MockAction",
        "MockHiddenTok",
    ] {
        assert!(!cached.contains(stripped), "{stripped} reached cache JSON");
        assert!(!debugged.contains(stripped), "{stripped} reached Debug");
    }
}

#[test]
fn real_conflicting_name_is_drift_conflicting_optional_is_none() {
    let html = real_page(
        "<table>\
         <tr><td>Student Name</td><td>Mock One</td></tr>\
         <tr><td>Student Name</td><td>Mock Two</td></tr></table>",
    );
    assert!(parse_profile(&html, NOW).is_err(), "two names is drift");

    let html = real_page(
        "<table>\
         <tr><td>Student Name</td><td>Mock Student</td>\
             <td>PRN</td><td>MOCK1</td></tr>\
         <tr><td>PRN</td><td>MOCK2</td>\
             <td>Branch</td><td>Mock Branch</td></tr>\
         <tr><td>Email</td><td>-</td>\
             <td>Mobile No</td><td>NA</td></tr></table>",
    );
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(
        data.prn, None,
        "conflicting PRNs withheld, never first-wins"
    );
    assert_eq!(data.email, None, "dash print is absent");
    assert_eq!(data.phone, None, "NA print is absent");
    assert_eq!(data.branch.as_deref(), Some("Mock Branch"));
}

#[test]
fn real_block_without_heading_or_name_is_drift() {
    // A name pair alone (dashboard greeting shape) is not a profile,
    // and the sidebar menu naming Student Information proves nothing.
    for html in [
        "<html><body><table><tr><td>Student Name</td>\
         <td>Mock Student</td></tr></table></body></html>"
            .to_string(),
        "<html><body><nav><a href=\"#\">Student Information</a></nav>\
         <table><tr><td>Student Name</td><td>Mock Student</td></tr>\
         </table></body></html>"
            .to_string(),
        // Heading but no name: drift, never an empty profile.
        real_page("<table><tr><td>PRN</td><td>MOCK1</td></tr></table>"),
        // Login shape: credentials only.
        "<html><body><h2>Student Login</h2><form>\
         <label>Username</label><input type=\"text\" value=\"MockUser\">\
         <label>Password</label><input type=\"password\" value=\"MockPw\">\
         </form></body></html>"
            .to_string(),
    ] {
        let err = parse_profile(&html, NOW).expect_err("not a profile block");
        assert!(
            matches!(&err, ErpError::UnrecognisedLayout { page, .. } if page == "profile"),
            "layout error names the page: {err}"
        );
    }
    // No heading, but name + two typed fields is a recognised block.
    let html = "<html><body><table>\
        <tr><td>Student Name</td><td>Mock Student</td>\
            <td>PRN</td><td>MOCK1</td></tr>\
        <tr><td>Branch</td><td>Mock Branch</td></tr></table></body></html>";
    let data = parse_profile(html, NOW).expect("typed block parses without heading");
    assert_eq!(data.name, "Mock Student");
}

#[test]
fn real_script_comment_and_hidden_markup_invent_no_fields() {
    let html = real_page(
        r#"<script>var x = '<table><tr><td>Student Name</td><td>Script Fake</td></tr></table>';</script>
        <!-- <tr><td>Student Name</td><td>Comment Fake</td></tr> -->
        <table>
          <tr><td>Student Name</td><td>Mock Student</td>
              <td>PRN</td><td>MOCK0000001</td></tr>
          <tr style="display:none"><td>Branch</td><td>Hidden Fake</td></tr>
          <tr><td>Branch</td><td>Mock Branch</td></tr>
        </table>"#,
    );
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.branch.as_deref(), Some("Mock Branch"));
}

#[test]
fn real_duplicate_agreeing_rows_dedupe_distinct_extra_kept() {
    let html = real_page(
        "<table>\
         <tr><td>Student Name</td><td>Mock Student</td>\
             <td>PRN</td><td>MOCK1</td></tr>\
         <tr><td>Category</td><td>Mock</td>\
             <td>Category</td><td>Mock</td></tr>\
         <tr><td>Note</td><td>First</td><td>Note</td><td>Second</td></tr>\
         </table>",
    );
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(labels(&data), vec!["Category", "Note", "Note"]);
    assert_eq!(data.extra[1].value, "First");
    assert_eq!(data.extra[2].value, "Second");
}

#[test]
fn real_control_characters_and_oversized_values_never_store() {
    let html = real_page(&format!(
        "<table><tr><td>Student Name</td><td>Mock{}SecretName</td></tr></table>",
        '\u{1}'
    ));
    let err = parse_profile(&html, NOW).expect_err("control char in name is drift");
    assert!(!err.to_string().contains("Secret"), "never echoed: {err}");

    // Oversized optional value withheld as None; the rest parses.
    let big_email = "e".repeat(64 * 1024 + 1);
    let html = real_page(&format!(
        "<table><tr><td>Student Name</td><td>Mock Student</td>\
         <td>Email</td><td>{big_email}</td></tr></table>"
    ));
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(data.email, None);

    // Extra field cap: 257 distinct generic rows refuse.
    let mut rows = String::from("<table><tr><td>Student Name</td><td>Mock Student</td></tr>");
    for i in 0..257 {
        rows.push_str(&format!("<tr><td>Field {i}</td><td>V{i}</td></tr>"));
    }
    rows.push_str("</table>");
    assert!(parse_profile(&real_page(&rows), NOW).is_err());
}

#[test]
fn real_parent_and_personal_labels_stay_in_extra() {
    // Exact-label typing: a parent's name/mobile and a personal email
    // are never mistaken for the student's own.
    let html = real_page(
        "<table>\
         <tr><td>Student Name</td><td>Mock Student</td>\
             <td>Father Name</td><td>Mock Father</td></tr>\
         <tr><td>Parent Mobile</td><td>1111111111</td>\
             <td>Personal Email</td><td>personal@example.invalid</td></tr>\
         <tr><td>Email</td><td>mock.student@example.invalid</td>\
             <td>Mobile No</td><td>0000000000</td></tr></table>",
    );
    let data = parse_profile(&html, NOW).expect("profile parses");
    assert_eq!(data.name, "Mock Student");
    assert_eq!(data.email.as_deref(), Some("mock.student@example.invalid"));
    assert_eq!(data.phone.as_deref(), Some("0000000000"));
    assert_eq!(
        labels(&data),
        vec!["Father Name", "Parent Mobile", "Personal Email"]
    );
}

// --- Profile-photo pattern seam (invented img shapes only). The raw
// src is session-shaped in the worst case: it must never reach the
// parsed profile, its Debug, or its serialised cache form. ---

use erp_proto::parsers::profile::{photo_pattern_report, photo_src_live};
use erp_proto::types::PhotoSrcShape;

const PROFILE_ROWS: &str = "<table>\
    <tr><td>Student Name</td><td>Mock Student</td><td>PRN No</td><td>MOCK0000001</td></tr>\
    <tr><td>Branch</td><td>Mock Computer Engineering</td><td>Semester</td><td>Sem 5</td></tr></table>";

#[test]
fn photo_single_labelled_candidate_notes_pattern_without_src() {
    let html = real_page(&format!(
        "<img id=\"imgStudentPhoto\" alt=\"Student Photo\" width=\"120\" height=\"150\" \
         src=\"/mock/photo.aspx?id=MOCK-SESSION-TOKEN\">{PROFILE_ROWS}"
    ));
    let data = parse_profile(&html, NOW).expect("profile parses");
    let pattern = data.photo_pattern.as_ref().expect("one candidate fires");
    assert_eq!(pattern.src_shape, PhotoSrcShape::SameOriginPath);
    assert!(pattern.src_has_query, "query presence noted, value dropped");
    assert!(pattern.alt_present);
    assert!(!pattern.title_present);
    assert_eq!(pattern.width, Some(120));
    assert_eq!(pattern.height, Some(150));
    let serialised = serde_json::to_string(&data).expect("serialises");
    for shown in [serialised, format!("{data:?}")] {
        assert!(!shown.contains("MOCK-SESSION-TOKEN"), "{shown}");
        assert!(!shown.contains("photo.aspx"), "{shown}");
    }
    // The live seam hands the src to the session only, verbatim.
    assert_eq!(
        photo_src_live(&html).expect("live seam"),
        Some("/mock/photo.aspx?id=MOCK-SESSION-TOKEN".to_string())
    );
}

#[test]
fn photo_src_shapes_classify_without_storing() {
    for (src, shape) in [
        ("data:image/png;base64,AAAA", PhotoSrcShape::DataUri),
        ("https://example.invalid/p.jpg", PhotoSrcShape::AbsoluteUrl),
        ("//example.invalid/p.jpg", PhotoSrcShape::ProtocolRelative),
        ("javascript:alert(1)", PhotoSrcShape::Other),
        ("", PhotoSrcShape::Missing),
    ] {
        let html = real_page(&format!(
            "<img alt=\"Profile Photo\" src=\"{src}\">{PROFILE_ROWS}"
        ));
        let pattern = parse_profile(&html, NOW)
            .expect("profile parses")
            .photo_pattern
            .expect("candidate fires");
        assert_eq!(pattern.src_shape, shape, "src shape for {src:?}");
        // Only fetchable shapes reach the live seam; data:/javascript:
        // and missing srcs never do.
        let live = photo_src_live(&html).expect("live seam");
        assert_eq!(
            live.is_some(),
            matches!(
                shape,
                PhotoSrcShape::AbsoluteUrl | PhotoSrcShape::ProtocolRelative
            )
        );
    }
}

#[test]
fn photo_ambiguous_or_chrome_candidates_stay_none() {
    // Two labelled candidates: ambiguous, never first-wins.
    let two = real_page(&format!(
        "<img alt=\"Student Photo\" src=\"/a.jpg\"><img alt=\"Profile Photo\" src=\"/b.jpg\">{PROFILE_ROWS}"
    ));
    assert_eq!(
        parse_profile(&two, NOW).expect("parses").photo_pattern,
        None
    );
    assert_eq!(photo_src_live(&two).expect("live seam"), None);
    let report = photo_pattern_report(&two).expect("report");
    assert_eq!(report.candidates.len(), 2);
    assert!(report.heading_present);

    // Institute logo in header chrome + unlabelled icon: no candidate,
    // placeholder territory. Counts still note the shapes for analysis.
    let chrome = format!(
        "<html><body><header><img class=\"logo\" alt=\"Institute Photo Logo\" src=\"/logo.png\"></header>\
         <div class=\"card\"><div class=\"card-header\">Student Information</div>\
         <img src=\"/icon.png\">{PROFILE_ROWS}</div></body></html>"
    );
    assert_eq!(
        parse_profile(&chrome, NOW).expect("parses").photo_pattern,
        None
    );
    let report = photo_pattern_report(&chrome).expect("report");
    assert_eq!(report.total_imgs, 2);
    assert_eq!(report.chrome_imgs, 1);
    assert_eq!(report.unlabelled_imgs, 1);
    assert!(report.candidates.is_empty());
}

#[test]
fn photo_absent_and_mock_pages_have_no_pattern() {
    let plain = real_page(PROFILE_ROWS);
    assert_eq!(
        parse_profile(&plain, NOW).expect("parses").photo_pattern,
        None
    );
    assert_eq!(photo_src_live(&plain).expect("live seam"), None);
    let mock = page(r#"data-mock-name="Mock Student""#);
    assert_eq!(
        parse_profile(&mock, NOW).expect("parses").photo_pattern,
        None
    );
    assert!(
        photo_pattern_report(&mock)
            .expect("report")
            .candidates
            .is_empty()
    );
    // A labelled img on a page that is not a recognised profile is
    // never a live photo source.
    let stray = "<html><body><img alt=\"Student Photo\" src=\"/x.jpg\"></body></html>";
    assert_eq!(photo_src_live(stray).expect("live seam"), None);
}

#[test]
fn photo_dimensions_and_strip_rules_hold_together() {
    // CSS-shaped dimensions are not pixel counts; payment/credential
    // stripping is unchanged by the photo seam.
    let html = real_page(&format!(
        "<img title=\"Photograph\" width=\"50%\" height=\"150px\" src=\"photo.jpg\">{PROFILE_ROWS}\
         <table><tr><td>Password</td><td>MOCK-SECRET</td><td>Fee Paid</td><td>1</td></tr></table>"
    ));
    let data = parse_profile(&html, NOW).expect("profile parses");
    let pattern = data.photo_pattern.as_ref().expect("candidate fires");
    assert!(pattern.title_present);
    assert_eq!(pattern.width, None);
    assert_eq!(pattern.height, None);
    assert_eq!(pattern.src_shape, PhotoSrcShape::SameOriginPath);
    assert!(labels(&data).is_empty(), "stripped fields stay stripped");
}
