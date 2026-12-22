//! Student Complete Detail identity-tabs parser tests.
//! All values invented. Structure per docs/ERP-DATA-LAYER.md: exactly the
//! four recon-verified tabs (Student Info, Personal, Address,
//! Qualification) as generic label/value sections, no invented columns,
//! no payment tab ever.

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
        section("Student Info", "Name=Mock Student;PRN=MOCK0000001"),
        section("Personal", "Date of Birth=2006-01-01;Blood Group=Mock"),
        section("Address", "City=Mock City;PIN=000000"),
        section("Qualification", "Exam=Mock HSC;Percentage=90.0"),
    ]
}

#[test]
fn fixture_four_tabs_parse_verbatim_with_stamp() {
    let data = parse_student_detail(include_str!("../fixtures/student_detail.html"), NOW)
        .expect("mock fixture parses");
    assert_eq!(data.fetched_at_unix, NOW);
    let titles: Vec<&str> = data.sections.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(
        titles,
        vec!["Student Info", "Personal", "Address", "Qualification"]
    );
    assert_eq!(data.sections[0].get("PRN"), Some("MOCK0000001"));
    assert_eq!(data.sections[1].get("date of birth"), Some("2006-01-01"));
    assert_eq!(data.sections[3].get("Percentage"), Some("90.0"));
}

#[test]
fn tabs_may_arrive_in_any_order_each_exactly_once() {
    let mut sections = valid_sections();
    sections.reverse();
    let data = parse_student_detail(&page(&sections), NOW).expect("reordered tabs parse");
    assert_eq!(data.sections.len(), 4);
    assert_eq!(data.sections[0].title, "Qualification");
    assert_eq!(data.sections[3].title, "Student Info");
}

#[test]
fn missing_tab_is_drift_not_a_partial_identity() {
    // Three of four tabs, one tab, and no sections at all: a partial
    // identity page must fail loudly, never parse as good cache.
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
    // Personal twice (conflicting invented DOBs), Address missing.
    let mut sections = valid_sections();
    sections[2] = section("Personal", "Date of Birth=2007-02-02");
    assert!(parse_student_detail(&page(&sections), NOW).is_err());

    // All four plus a second copy of one tab.
    let mut sections = valid_sections();
    sections.push(section("Address", "City=Other Mock City"));
    assert!(parse_student_detail(&page(&sections), NOW).is_err());

    // Case-variant duplicate is still a duplicate.
    let mut sections = valid_sections();
    sections[2] = section("personal", "Date of Birth=2007-02-02");
    assert!(parse_student_detail(&page(&sections), NOW).is_err());
}

#[test]
fn unknown_or_payment_tab_is_drift_and_title_not_echoed() {
    for bad_title in [
        "Fees Details",
        "Online Payment",
        "Mentor-Mentee",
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
        section("student info", "Name=Mock Student"),
        section("PERSONAL", "Blood Group=Mock"),
        section("Address", "City=Mock City"),
        section("Qualification", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("case variants parse");
    assert_eq!(data.sections[0].title, "student info");
    assert_eq!(data.sections[1].title, "PERSONAL");
}

#[test]
fn absent_blank_and_conflicting_fields_are_none() {
    let sections = vec![
        section(
            "Student Info",
            "Name=Mock Student;Nickname=;PRN=MOCK1;PRN=MOCK2",
        ),
        section("Personal", "Blood Group=Mock;Blood Group=Mock"),
        section("Address", "City=Mock City"),
        section("Qualification", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    let info = &data.sections[0];
    assert_eq!(info.get("Name"), Some("Mock Student"));
    assert_eq!(
        info.get("Nickname"),
        None,
        "blank is absent, not Some(\"\")"
    );
    assert_eq!(info.get("Missing Label"), None);
    assert_eq!(info.get("PRN"), None, "conflicting duplicates withheld");
    assert_eq!(
        data.sections[1].get("Blood Group"),
        Some("Mock"),
        "agreeing duplicates yield the value"
    );
}

#[test]
fn values_keep_equals_and_padding_is_trimmed() {
    let sections = vec![
        section("Student Info", "  Name  =  Mock Student  ;Note=a=b"),
        section("Personal", "Blood Group=Mock"),
        section("Address", "City=Mock City"),
        section("Qualification", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("page parses");
    assert_eq!(data.sections[0].get("Name"), Some("Mock Student"));
    assert_eq!(data.sections[0].get("Note"), Some("a=b"));
}

#[test]
fn debug_output_redacts_personal_values() {
    let sections = vec![
        section("Student Info", "Name=MockSecretName;PRN=MOCKSECRET1"),
        section("Personal", "Date of Birth=2006-01-01"),
        section("Address", "City=MockSecretCity"),
        section("Qualification", "Exam=Mock HSC"),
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
            "<div data-mock-row=\"detail-section\" data-title=\"Student Info\"></div>".to_string(),
        ]),
        // Every value blank.
        page(&[section("Student Info", "Name=;PRN=  ")]),
        // Field without '='.
        page(&[section("Student Info", "NameMock")]),
        // Empty label.
        page(&[section("Student Info", "=Mock")]),
        // Control character smuggled into a tab title.
        page(&[section("Student Info\u{1}", "Name=Mock")]),
        // Truncated / unbalanced markup.
        "<!-- MOCK FIXTURE --><div data-mock-row=\"detail-section\" data-title=\"Student"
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
        section("Student Info", "Name=Mock विद्यार्थी"),
        section("Personal", "Blood Group=Mock"),
        section("Address", "City=Mock City"),
        section("Qualification", "Exam=Mock HSC"),
    ];
    let data = parse_student_detail(&page(&sections), NOW).expect("unicode parses");
    assert_eq!(data.sections[0].get("Name"), Some("Mock विद्यार्थी"));
}
