//! Student Complete Detail identity-tabs parser tests.
//! All values invented. Structure per the real page (22 Dec 2026,
//! docs/REAL-STRUCTURE-ANALYSIS-22DEC.md): 11 tabs in exact order —
//! Personal Details, Parents Details, Fees Details, Course
//! Registered, Attendance Details, Address Details, Result Details,
//! Previous Education, Educational Gap, Internal Marks,
//! Mentor-Mentee. This parser covers the identity tabs (the four
//! required ones, plus Educational Gap when populated) as generic
//! label/value sections, no invented columns, and the Fees Details
//! pane never leaks into identity.

use erp_proto::parsers::student_detail::parse_student_detail;

const NOW: u64 = 1_767_225_600;

fn section(title: &str, fields: &str) -> String {
    format!(
        "<div data-mock-row=\"detail-section\" data-title=\"{title}\" data-fields=\"{fields}\"></div>"
    )
}

fn page(sections: &[String]) -> String {
    format!("<!-- MOCK FIXTURE -->{}", sections.concat())
}

fn valid_sections() -> Vec<String> {
    vec![
        section(
            "Personal Details",
            "Name=Mock Student;PRN=MOCK0000001;Date of Birth=2006-01-01",
        ),
        section(
            "Parents Details",
            "Father Name=Mock Father;Mother Name=Mock Mother",
        ),
        section("Address Details", "City=Mock City;PIN=000000"),
        section("Previous Education", "Exam=Mock HSC;Percentage=90.0"),
    ]
}

#[test]
fn fixture_required_tabs_parse_verbatim_with_stamp() {
    let data = parse_student_detail(include_str!("../fixtures/student_detail.html"), NOW)
        .expect("mock fixture parses");
    assert_eq!(data.fetched_at_unix, NOW);
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education"
        ]
    );
    assert_eq!(data.sections[0].get("PRN"), Some("MOCK0000001"));
    assert_eq!(data.sections[1].get("father name"), Some("Mock Father"));
    assert_eq!(data.sections[3].get("Percentage"), Some("90.0"));
}

#[test]
fn tabs_may_arrive_in_any_order_output_is_real_tab_order() {
    let mut sections = valid_sections();
    sections.reverse();
    let data = parse_student_detail(&page(&sections), NOW).expect("reordered tabs parse");
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education"
        ],
        "output follows the real tab strip, not arrival order"
    );
}

#[test]
fn educational_gap_optional_populated_kept_never_a_substitute() {
    // Populated gap tab: kept, last in real tab order among identity.
    let mut sections = valid_sections();
    sections.push(section(
        "Educational Gap",
        "Gap Duration=Mock One Year;Reason=Mock Reason",
    ));
    let data = parse_student_detail(&page(&sections), NOW).expect("populated gap parses");
    assert_eq!(data.sections.len(), 5);
    assert_eq!(data.sections[4].title, "Educational Gap");
    assert_eq!(data.sections[4].get("Gap Duration"), Some("Mock One Year"));

    // The gap tab never substitutes for a required tab.
    let mut sections = valid_sections();
    sections[3] = section("Educational Gap", "Gap Duration=Mock One Year");
    assert!(parse_student_detail(&page(&sections), NOW).is_err());

    // A second populated gap section is ambiguous identity.
    let mut sections = valid_sections();
    sections.push(section("Educational Gap", "Gap Duration=Mock One Year"));
    sections.push(section("Educational Gap", "Gap Duration=Mock Two Years"));
    assert!(parse_student_detail(&page(&sections), NOW).is_err());
}

#[test]
fn missing_tab_is_drift_not_a_partial_identity() {
    // Three of four required tabs, one tab, and no sections at all:
    // a partial identity page must fail loudly, never parse as good
    // cache.
    for sections in [
        valid_sections()[..3].to_vec(),
        valid_sections()[..1].to_vec(),
        Vec::new(),
    ] {
        assert!(
            parse_student_detail(&page(&sections), NOW).is_err(),
            "{} sections must be drift",
            sections.len()
        );
    }
}

#[test]
fn duplicate_tab_is_drift_never_first_wins() {
    // Personal Details twice (conflicting invented DOBs), Address
    // Details missing.
    let mut sections = valid_sections();
    sections[2] = section("Personal Details", "Date of Birth=2007-02-02");
    assert!(parse_student_detail(&page(&sections), NOW).is_err());

    // All four required plus a second copy of one tab.
    let mut sections = valid_sections();
    sections.push(section("Address Details", "City=Other Mock City"));
    assert!(parse_student_detail(&page(&sections), NOW).is_err());

    // Case-variant duplicate is still a duplicate.
    let mut sections = valid_sections();
    sections[2] = section("personal details", "Date of Birth=2007-02-02");
    assert!(parse_student_detail(&page(&sections), NOW).is_err());
}

#[test]
fn unknown_other_or_guessed_tab_is_drift_and_title_not_echoed() {
    // Other real tabs are not identity sections, and the earlier
    // guessed tab names are pruned: none of these may parse as a
    // section here.
    for bad_title in [
        "Fees Details",
        "Course Registered",
        "Attendance Details",
        "Result Details",
        "Internal Marks",
        "Mentor-Mentee",
        "Student Info",
        "Personal",
        "Address",
        "Qualification",
        "Disciplinary",
        "MockSecretTitle",
    ] {
        let mut sections = valid_sections();
        sections[3] = section(bad_title, "Exam=Mock HSC");
        let err =
            parse_student_detail(&page(&sections), NOW).expect_err("unknown tab must be drift");
        assert!(
            !err.to_string().contains(bad_title),
            "error must not echo page-controlled title: {err}"
        );
    }
}

#[test]
fn case_variant_tab_titles_match_but_stay_verbatim() {
    let sections = vec![
        section("personal details", "Name=Mock Student"),
        section("PARENTS DETAILS", "Father Name=Mock Father"),
        section("Address Details", "City=Mock City"),
        section("Previous Education", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("case variants parse");
    assert_eq!(data.sections[0].title, "personal details");
    assert_eq!(data.sections[1].title, "PARENTS DETAILS");
}

#[test]
fn absent_blank_and_conflicting_fields_are_none() {
    let sections = vec![
        section(
            "Personal Details",
            "Name=Mock Student;Nickname=;PRN=MOCK1;PRN=MOCK2",
        ),
        section(
            "Parents Details",
            "Father Name=Mock Father;Father Name=Mock Father",
        ),
        section("Address Details", "City=Mock City"),
        section("Previous Education", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    let personal = &data.sections[0];
    assert_eq!(personal.get("Name"), Some("Mock Student"));
    assert_eq!(
        personal.get("Nickname"),
        None,
        "blank is absent, not Some(\"\")"
    );
    assert_eq!(personal.get("Missing Label"), None);
    assert_eq!(personal.get("PRN"), None, "conflicting duplicates withheld");
    assert_eq!(
        data.sections[1].get("Father Name"),
        Some("Mock Father"),
        "agreeing duplicates yield the value"
    );
}

#[test]
fn values_keep_equals_and_padding_is_trimmed() {
    let sections = vec![
        section("Personal Details", "  Name  =  Mock Student  ;Note=a=b"),
        section("Parents Details", "Father Name=Mock Father"),
        section("Address Details", "City=Mock City"),
        section("Previous Education", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    assert_eq!(data.sections[0].get("Name"), Some("Mock Student"));
    assert_eq!(data.sections[0].get("Note"), Some("a=b"));
}

#[test]
fn debug_output_redacts_personal_values() {
    let sections = vec![
        section(
            "Personal Details",
            "Name=MockSecretName;PRN=MOCKSECRET1;Date of Birth=2006-01-01",
        ),
        section("Parents Details", "Father Name=MockSecretFather"),
        section("Address Details", "City=MockSecretCity"),
        section("Previous Education", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    for rendered in [
        format!("{data:?}"),
        format!("{:?}", data.sections),
        format!("{:?}", data.sections[0].fields),
    ] {
        for secret in [
            "MockSecretName",
            "MOCKSECRET1",
            "2006-01-01",
            "MockSecretFather",
            "MockSecretCity",
        ] {
            assert!(
                !rendered.contains(secret),
                "Debug leaked {secret}: {rendered}"
            );
        }
    }
}

#[test]
fn malformed_inputs_error_never_panic() {
    let cases: Vec<String> = vec![
        String::new(),
        "<html><body>no marker</body></html>".to_string(),
        "<!-- MOCK FIXTURE -->".to_string(),
        // Missing title attribute.
        page(&[
            "<div data-mock-row=\"detail-section\" data-fields=\"Name=Mock\"></div>".to_string(),
        ]),
        // Blank title.
        page(&[section("   ", "Name=Mock")]),
        // Missing fields attribute on an otherwise titled section.
        page(&[
            "<div data-mock-row=\"detail-section\" data-title=\"Personal Details\"></div>"
                .to_string(),
        ]),
        // Every value blank.
        page(&[section("Personal Details", "Name=;PRN=  ")]),
        // Field without '='.
        page(&[section("Personal Details", "NameMock")]),
        // Empty label.
        page(&[section("Personal Details", "=Mock")]),
        // Control character smuggled into a tab title.
        page(&[section("Personal Details\u{1}", "Name=Mock")]),
        // Truncated / unbalanced markup.
        "<!-- MOCK FIXTURE --><div data-mock-row=\"detail-section\" data-title=\"Personal"
            .to_string(),
        "<!-- MOCK FIXTURE --><<<>>>".to_string(),
    ];
    for html in &cases {
        assert!(
            parse_student_detail(html, NOW).is_err(),
            "must drift: {html:?}"
        );
    }
}

#[test]
fn unicode_values_parse_verbatim() {
    let sections = vec![
        section("Personal Details", "Name=Mock विद्यार्थी"),
        section("Parents Details", "Father Name=Mock Father"),
        section("Address Details", "City=Mock City"),
        section("Previous Education", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("unicode parses");
    assert_eq!(data.sections[0].get("Name"), Some("Mock विद्यार्थी"));
}

// ---------------------------------------------------------------------------
// Real-shape HTML: the real 11-tab strip and all 11 panes in real
// order. All values invented; no real student data. The non-identity
// panes (Fees Details above all) carry marker values that must not
// survive anywhere in the parsed output.
// ---------------------------------------------------------------------------

const REAL_PAGE: &str = r##"<html><body>
<ul class="nav nav-tabs">
<li class="active"><a href="#pane-personal" data-toggle="tab">Personal Details</a></li>
<li><a href="#pane-parents" data-toggle="tab">Parents Details</a></li>
<li><a href="#pane-fees" data-toggle="tab">Fees Details</a></li>
<li><a href="#pane-courses" data-toggle="tab">Course Registered</a></li>
<li><a href="#pane-attendance" data-toggle="tab">Attendance Details</a></li>
<li><a href="#pane-address" data-toggle="tab">Address Details</a></li>
<li><a href="#pane-result" data-toggle="tab">Result Details</a></li>
<li><a href="#pane-previous" data-toggle="tab">Previous Education</a></li>
<li><a href="#pane-gap" data-toggle="tab">Educational Gap</a></li>
<li><a href="#pane-internal" data-toggle="tab">Internal Marks</a></li>
<li><a href="#pane-mentor" data-toggle="tab">Mentor-Mentee</a></li>
</ul>
<div class="tab-content">
<div class="tab-pane active" id="pane-personal">
<h4>Personal Details</h4>
<table class="table table-bordered">
<tr><td>Student Name :</td><td>Mock Student</td>
    <td>PRN :</td><td>MOCK0000001</td></tr>
<tr><th>Branch</th><td>Mock Computer Engineering</td>
    <th>Semester</th><td><input type="text" readonly value="Sem 3"></td></tr>
<tr><td>Division :</td>
    <td><select disabled><option>Mock A</option>
        <option selected>Mock B</option></select></td>
    <td>Batch :</td><td>2026&nbsp;-&nbsp;27</td></tr>
<tr><td>Date of Birth :</td><td>2006-01-01</td>
    <td>Blood Group :</td><td>Mock+</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-parents">
<h4>Parents Details</h4>
<table>
<tr><td colspan="4">Parents Details</td></tr>
<tr><td>Father Name :</td><td>Mock Father &amp; Co</td>
    <td>Mother Name :</td><td>Mock Mother</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-fees">
<h4>Fees Details</h4>
<table>
<tr><th>Academic Year</th><th>Semester</th><th>Fees Type</th><th>Receipt No</th>
    <th>Actual Fees</th><th>Paid</th><th>Fees Outstanding</th></tr>
<tr><td>Mock Year</td><td>Mock Sem</td><td>Mock Type</td>
    <td><a href="#receipt">MockReceiptSecret</a></td>
    <td>MockActualSecret</td><td>MockPaidSecret</td><td>MockOutstandingSecret</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-courses">
<h4>Course Registered</h4>
<table>
<tr><td>Course :</td><td>MockCourseSecret</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-attendance">
<h4>Attendance Details</h4>
<table>
<tr><td>Present :</td><td>MockAttendanceSecret</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-address">
<h4>Address Details</h4>
<table>
<tr><td>City :</td><td>Mock City</td><td>PIN :</td><td>000000</td></tr>
<tr><td>State :</td><td>Mock State</td><td>Country :</td><td>Mockland</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-result">
<h4>Result Details</h4>
<table>
<tr><td>SGPA :</td><td>MockResultSecret</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-previous">
<h4>Previous Education</h4>
<table>
<tr><th>Exam</th><th>Board</th><th>Year of Passing</th><th>Percentage</th></tr>
<tr><td>Mock SSC</td><td>Mock Board</td><td>2022</td><td>91.0</td></tr>
<tr><td>Mock HSC</td><td>Mock Board</td><td>2024</td><td>90.0</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-gap">
<h4>Educational Gap</h4>
</div>
<div class="tab-pane" id="pane-internal">
<h4>Internal Marks</h4>
<table>
<tr><td>Internal Mark :</td><td>MockInternalSecret</td></tr>
</table>
</div>
<div class="tab-pane" id="pane-mentor">
<label>Session</label>
<select><option selected>Mock Session</option></select>
<fieldset><legend>Mock Legend</legend>
<h4>Counselling Details</h4>
<h4>Attendance Details</h4>
</fieldset>
</div>
</div>
</body></html>"##;

#[test]
fn real_eleven_tab_page_identity_only_fees_never_stored() {
    let data = parse_student_detail(REAL_PAGE, NOW).expect("real-shape page parses");
    assert_eq!(data.fetched_at_unix, NOW);
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education"
        ],
        "empty Educational Gap dropped, other tabs never sections"
    );
    let personal = &data.sections[0];
    assert_eq!(personal.get("Student Name"), Some("Mock Student"));
    assert_eq!(personal.get("PRN"), Some("MOCK0000001"));
    assert_eq!(personal.get("Branch"), Some("Mock Computer Engineering"));
    assert_eq!(
        personal.get("Semester"),
        Some("Sem 3"),
        "read-only input value"
    );
    assert_eq!(personal.get("Division"), Some("Mock B"), "selected option");
    assert_eq!(personal.get("Batch"), Some("2026 - 27"), "nbsp collapsed");
    assert_eq!(personal.get("Date of Birth"), Some("2006-01-01"));
    assert_eq!(
        data.sections[1].get("Father Name"),
        Some("Mock Father & Co")
    );
    assert_eq!(data.sections[2].get("City"), Some("Mock City"));
    assert_eq!(
        data.sections[2].get("PIN"),
        Some("000000"),
        "postal PIN kept"
    );
    // Previous Education grid: printed headers label every data row.
    let previous = &data.sections[3];
    assert_eq!(previous.fields.len(), 8);
    assert_eq!(previous.fields[0].label, "Exam");
    assert_eq!(previous.fields[0].value, "Mock SSC");
    assert_eq!(previous.fields[7].label, "Percentage");
    assert_eq!(previous.fields[7].value, "90.0");
    // Conflicting grid duplicates are withheld, never first-wins.
    assert_eq!(previous.get("Exam"), None);
    // No non-identity pane value is anywhere in the output — Fees
    // Details above all.
    let rendered = format!("{:?}", data.sections);
    for secret in [
        "MockReceiptSecret",
        "MockActualSecret",
        "MockPaidSecret",
        "MockOutstandingSecret",
        "MockCourseSecret",
        "MockAttendanceSecret",
        "MockResultSecret",
        "MockInternalSecret",
        "Mock Session",
    ] {
        assert!(
            !data
                .sections
                .iter()
                .flat_map(|s| &s.fields)
                .any(|f| f.value.contains(secret) || f.label.contains(secret)),
            "{secret} leaked into parsed fields"
        );
        assert!(!rendered.contains(secret), "{secret} leaked into Debug");
    }
}

fn real_panel(title: &str, rows: &str) -> String {
    format!("<div class=\"tab-pane\"><h4>{title}</h4><table>{rows}</table></div>")
}

fn real_page(panels: &[String]) -> String {
    format!("<html><body>{}</body></html>", panels.concat())
}

fn valid_real_panels() -> Vec<String> {
    vec![
        real_panel(
            "Personal Details",
            "<tr><td>Name :</td><td>Mock Student</td></tr>",
        ),
        real_panel(
            "Parents Details",
            "<tr><td>Father Name :</td><td>Mock Father</td></tr>",
        ),
        real_panel(
            "Address Details",
            "<tr><td>City :</td><td>Mock City</td></tr>",
        ),
        real_panel(
            "Previous Education",
            "<tr><td>Exam :</td><td>Mock HSC</td></tr>",
        ),
    ]
}

#[test]
fn real_strip_anchors_opaque_panes_no_cross_tab_leak() {
    // Panes carry no headings and opaque ids, in scrambled DOM
    // order; only the 11-tab strip says which pane is which. The
    // Fees Details pane sits between identity panes in the DOM and
    // its rows must close identity, never leak into a neighbour.
    let html = "<html><body><ul class=\"nav nav-tabs\">\
        <li><a href=\"#p1\">Personal Details</a></li>\
        <li><a href=\"#p2\">Parents Details</a></li>\
        <li><a href=\"#p3\">Fees Details</a></li>\
        <li><a href=\"#p4\">Course Registered</a></li>\
        <li><a href=\"#p5\">Attendance Details</a></li>\
        <li><a href=\"#p6\">Address Details</a></li>\
        <li><a href=\"#p7\">Result Details</a></li>\
        <li><a href=\"#p8\">Previous Education</a></li>\
        <li><a href=\"#p9\">Educational Gap</a></li>\
        <li><a href=\"#p10\">Internal Marks</a></li>\
        <li><a href=\"#p11\">Mentor-Mentee</a></li></ul>\
        <div id=\"p8\"><table><tr><td>Exam :</td><td>Mock HSC</td></tr></table></div>\
        <div id=\"p3\"><table><tr><td>Receipt No :</td><td>MockReceiptSecret</td></tr>\
        <tr><td>Paid :</td><td>MockPaidSecret</td></tr></table></div>\
        <div id=\"p6\"><table><tr><td>City :</td><td>Mock City</td></tr></table></div>\
        <div id=\"p1\"><table><tr><td>Name :</td><td>Mock Student</td></tr></table></div>\
        <div id=\"p9\"></div>\
        <div id=\"p2\"><table><tr><td>Father Name :</td><td>Mock Father</td></tr></table></div>\
        <div id=\"p11\"><label>Session</label>\
        <select><option selected>Mock Session</option></select>\
        <h4>Counselling Details</h4><h4>Attendance Details</h4></div>\
        </body></html>";
    let data = parse_student_detail(html, NOW).expect("strip-anchored page parses");
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education"
        ]
    );
    assert_eq!(data.sections[0].get("Name"), Some("Mock Student"));
    assert_eq!(data.sections[2].get("City"), Some("Mock City"));
    assert!(
        !data.sections.iter().flat_map(|s| &s.fields).any(|f| f
            .value
            .contains("MockReceiptSecret")
            || f.value.contains("MockPaidSecret")
            || f.value.contains("Mock Session")),
        "fees/mentor pane leaked into identity"
    );
}

#[test]
fn real_educational_gap_populated_kept_empty_dropped() {
    // Populated gap pane: kept after Previous Education.
    let mut panels = valid_real_panels();
    panels.push(real_panel(
        "Educational Gap",
        "<tr><td>Gap Duration :</td><td>Mock One Year</td></tr>",
    ));
    let data = parse_student_detail(&real_page(&panels), NOW).expect("populated gap parses");
    assert_eq!(data.sections.len(), 5);
    assert_eq!(data.sections[4].title, "Educational Gap");
    assert_eq!(data.sections[4].get("Gap Duration"), Some("Mock One Year"));

    // Empty gap pane (heading only, or only blank values): dropped,
    // the required four still parse — no drift, no blank card.
    for gap in [
        "<div class=\"tab-pane\"><h4>Educational Gap</h4></div>".to_string(),
        real_panel(
            "Educational Gap",
            "<tr><td>Gap Duration :</td><td></td></tr>",
        ),
    ] {
        let mut panels = valid_real_panels();
        panels.push(gap);
        let data = parse_student_detail(&real_page(&panels), NOW).expect("empty gap parses");
        assert_eq!(data.sections.len(), 4);
    }
}

#[test]
fn real_missing_duplicate_or_blank_tab_is_drift() {
    // Three of four required panels: partial identity, never cached.
    assert!(parse_student_detail(&real_page(&valid_real_panels()[..3]), NOW).is_err());
    // A second Personal Details panel (conflicting invented DOBs).
    let mut panels = valid_real_panels();
    panels.push(real_panel(
        "Personal Details",
        "<tr><td>Date of Birth :</td><td>2007-02-02</td></tr>",
    ));
    assert!(parse_student_detail(&real_page(&panels), NOW).is_err());
    // A required panel whose every value is blank is a blank card.
    let mut panels = valid_real_panels();
    panels[1] = real_panel(
        "Parents Details",
        "<tr><td>Father Name :</td><td></td><td>Mother Name :</td><td> </td></tr>",
    );
    assert!(parse_student_detail(&real_page(&panels), NOW).is_err());
    // No identity panel at all.
    assert!(parse_student_detail("<html><body><h4>Dashboard</h4></body></html>", NOW).is_err());
    assert!(parse_student_detail("", NOW).is_err());
}

#[test]
fn real_fees_or_payment_panel_alone_is_drift_and_not_echoed() {
    for title in ["Fees Details", "Payment"] {
        let panels = vec![real_panel(
            title,
            "<tr><td>Amount :</td><td>MockSecretAmount</td></tr>",
        )];
        let err = parse_student_detail(&real_page(&panels), NOW)
            .expect_err("fees/payment alone must be drift");
        assert!(
            !err.to_string().contains("MockSecretAmount"),
            "error must not echo page values: {err}"
        );
    }
    // A payment-headed panel between identity panels closes the
    // open section: its rows never join the previous tab.
    let mut panels = valid_real_panels();
    panels.insert(
        1,
        real_panel(
            "Payment",
            "<tr><td>Gateway :</td><td>MockGatewaySecret</td></tr>",
        ),
    );
    let data = parse_student_detail(&real_page(&panels), NOW).expect("page parses");
    assert!(
        !data
            .sections
            .iter()
            .flat_map(|s| &s.fields)
            .any(|f| f.value.contains("MockGatewaySecret")),
        "payment panel leaked into identity"
    );
}

#[test]
fn real_login_bounce_is_session_expired() {
    let html = "<html><body><form><input type=\"text\" name=\"user\">\
                <input type=\"password\" name=\"pass\"></form></body></html>";
    let err = parse_student_detail(html, NOW).expect_err("login page must not parse");
    assert_eq!(err, erp_proto::error::ErpError::SessionExpired);
}

#[test]
fn real_payment_and_credential_fields_stripped_inside_identity() {
    let mut panels = valid_real_panels();
    panels[0] = real_panel(
        "Personal Details",
        "<tr><td>Name :</td><td>Mock Student</td>\
             <td>Password :</td><td>MockSecretPassword</td></tr>\
         <tr><td>Fee Paid :</td><td>MockSecretFee</td>\
             <td>PRN :</td><td>MOCK1</td></tr>",
    );
    let data = parse_student_detail(&real_page(&panels), NOW).expect("page parses");
    let personal = &data.sections[0];
    assert_eq!(personal.get("Name"), Some("Mock Student"));
    assert_eq!(personal.get("PRN"), Some("MOCK1"));
    assert_eq!(personal.get("Password"), None);
    assert_eq!(personal.get("Fee Paid"), None);
    assert!(
        !personal
            .fields
            .iter()
            .any(|f| f.value.contains("MockSecret")),
        "stripped values must not be stored"
    );
}

#[test]
fn real_pane_ids_and_dl_pairs_anchor_sections() {
    // No printed headings: tab-pane ids anchor the sections, and
    // Parents Details uses dt/dd pairs instead of a table.
    let html = "<html><body>\
        <div class=\"tab-pane\" id=\"tabPersonalDetails\"><table>\
          <tr><td>Name :</td><td>Mock Student</td></tr></table></div>\
        <div class=\"tab-pane\" id=\"tabParentsDetails\"><dl>\
          <dt>Father Name</dt><dd>Mock Father</dd>\
          <dt>Mother Name</dt><dd>Mock Mother</dd></dl></div>\
        <div class=\"tab-pane\" id=\"tabAddressDetails\"><table>\
          <tr><td>City :</td><td>Mock City</td></tr></table></div>\
        <div class=\"tab-pane\" id=\"tabPreviousEducation\"><table>\
          <tr><td>Exam :</td><td>Mock HSC</td></tr></table></div>\
        </body></html>";
    let data = parse_student_detail(html, NOW).expect("pane-id page parses");
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec![
            "Personal Details",
            "Parents Details",
            "Address Details",
            "Previous Education"
        ]
    );
    assert_eq!(data.sections[1].get("Father Name"), Some("Mock Father"));
    assert_eq!(data.sections[1].get("Mother Name"), Some("Mock Mother"));
}

#[test]
fn real_heading_case_and_subsection_keep_tab_open() {
    let mut panels = valid_real_panels();
    panels[2] = "<div class=\"tab-pane\"><h4>ADDRESS DETAILS</h4>\
        <table><tr><td>City :</td><td>Mock City</td></tr></table>\
        <h5>Permanent Address</h5>\
        <table><tr><td>State :</td><td>Mock State</td></tr></table></div>"
        .to_string();
    let data = parse_student_detail(&real_page(&panels), NOW).expect("page parses");
    assert_eq!(
        data.sections[2].title, "ADDRESS DETAILS",
        "title stays verbatim"
    );
    assert_eq!(data.sections[2].get("City"), Some("Mock City"));
    assert_eq!(
        data.sections[2].get("State"),
        Some("Mock State"),
        "subsection rows still belong to the tab"
    );
}

#[test]
fn real_script_and_comment_lookalikes_invent_no_sections() {
    let mut html = real_page(&valid_real_panels());
    html.push_str(
        "<script>var x = '<h4>Personal Details</h4><table><tr><td>DOB :</td>\
         <td>1999-09-09</td></tr></table>';</script>\
         <!-- <h4>Address Details</h4> -->",
    );
    let data = parse_student_detail(&html, NOW).expect("page parses");
    assert_eq!(data.sections.len(), 4);
    assert_eq!(data.sections[0].get("DOB"), None);
}

#[test]
fn real_malformed_inputs_error_never_panic() {
    for html in [
        "<html><body><h4>Personal Details<table><tr><td>Name :<td>Mock",
        "<div class=\"tab-pane\" id=\"tabParentsDetails\"><table><tr><td",
        "<h4>Personal Details</h4><table><tr><td></td><td>MockOrphan</td></tr></table>",
        "<<<>>>",
        "<html><body>\u{1}\u{2}</body></html>",
    ] {
        assert!(
            parse_student_detail(html, NOW).is_err(),
            "must drift: {html:?}"
        );
    }
}

#[test]
fn real_unicode_values_parse_verbatim() {
    let mut panels = valid_real_panels();
    panels[0] = real_panel(
        "Personal Details",
        "<tr><td>Name :</td><td>Mock विद्यार्थी</td></tr>",
    );
    let data = parse_student_detail(&real_page(&panels), NOW).expect("unicode parses");
    assert_eq!(data.sections[0].get("Name"), Some("Mock विद्यार्थी"));
}

#[test]
fn mock_payment_and_credential_fields_stripped_inside_identity() {
    // The mock path strips exactly like the real path: a fee or a
    // secret printed inside an identity section never reaches the
    // cache, while innocent labels (postal PIN, Feedback) survive.
    let mut sections = valid_sections();
    sections[0] = section(
        "Personal Details",
        "Name=Mock Student;Password=MockSecretPassword;\
         Change Password=MockSecretChange;Fee Paid=MockSecretFee;\
         PIN=000000;Feedback=Mock Feedback",
    );
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    let personal = &data.sections[0];
    assert_eq!(personal.get("Name"), Some("Mock Student"));
    assert_eq!(personal.get("Password"), None);
    assert_eq!(personal.get("Change Password"), None);
    assert_eq!(personal.get("Fee Paid"), None);
    assert_eq!(personal.get("PIN"), Some("000000"), "postal PIN kept");
    assert_eq!(personal.get("Feedback"), Some("Mock Feedback"));
    assert!(
        !personal
            .fields
            .iter()
            .any(|f| f.value.contains("MockSecret")),
        "stripped values must not be stored"
    );
}
