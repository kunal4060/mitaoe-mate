use super::*;

fn field(label: &str, value: &str) -> ProfileField {
    ProfileField {
        label: label.into(),
        value: value.into(),
    }
}

fn group(title: &str, fields: Vec<ProfileField>) -> ProfileGroup {
    ProfileGroup {
        title: title.into(),
        fields,
    }
}

fn profile() -> StudentProfile {
    use vtop_proto::types::ProfileSection;
    StudentProfile {
        name: "PRIYA SHARMA".into(),
        registration_number: "22BCE0001".into(),
        vit_email: "a.b@vitapstudent.ac.in".into(),
        program: "B.Tech".into(),
        school: "SCOPE".into(),
        photo: String::new(),
        sections: vec![
            ProfileSection {
                title: "PERSONAL INFORMATION".into(),
                groups: vec![
                    group(
                        "",
                        vec![
                            field("STUDENT NAME", "PRIYA SHARMA"),
                            field("DATE OF BIRTH", "01-JAN-2000"),
                            field("MOBILE NUMBER", "9876543210"),
                            field("AADHAR NUMBER", "123412341234"),
                            field("NATIVE LANGUAGE", "-"),
                        ],
                    ),
                    group(
                        "CURRENT ADDRESS",
                        vec![
                            field("STREET", "2ND FLOOR,SAMPLE APARTMENTS"),
                            field("CITY", "AMARAVATI"),
                            field("STATE", "ANDHRA PRADESH"),
                            field("PINCODE", "522000"),
                            field("COUNTRY", "INDIA"),
                            field("EMAIL", "me@example.com"),
                        ],
                    ),
                ],
            },
            ProfileSection {
                title: "FAMILY INFORMATION".into(),
                groups: vec![group(
                    "FATHER DETAILS",
                    vec![
                        field("FATHER NAME", "RAVI SHARMA"),
                        field("OCCUPATION", "BUSINESS"),
                        field("MOBILE NUMBER", "9000000000"),
                        field("ANNUAL INCOME", "500000"),
                    ],
                )],
            },
            ProfileSection {
                title: "PROCTOR INFORMATION".into(),
                groups: vec![group("", vec![field("FACULTY NAME", "X")])],
            },
            ProfileSection {
                title: "HOSTEL INFORMATION".into(),
                groups: vec![group(
                    "",
                    vec![
                        field("BLOCK NAME", "MH-2 (MH-2) (MH-2 - Block )"),
                        field("ROOM NO.", "101"),
                        field("BED TYPE", "4- BED -AC"),
                        field("MESS INFORMATION", "Non-Veg Mess Fee - "),
                    ],
                )],
            },
        ],
        update_time: 7,
    }
}

#[test]
fn the_layout_picks_cards_and_keeps_the_rest() {
    let p = Profile::new(profile(), None);
    assert_eq!(
        (p.name.as_str(), p.initials.as_str()),
        ("Priya Sharma", "PS")
    );
    assert_eq!(
        p.hostel,
        Some(Hostel {
            title: "MH-2 · Room 101".into(),
            line: Some("4 Bed AC · Non-Veg Mess".into())
        })
    );
    let contacts: Vec<_> = p
        .contacts
        .iter()
        .map(|c| (c.label.as_str(), c.kind))
        .collect();
    assert_eq!(
        contacts,
        [
            ("VIT email", ContactKind::Email),
            ("Mobile", ContactKind::Phone),
            ("Personal email", ContactKind::Email)
        ]
    );
    assert_eq!(p.addresses[0].title, "Current");
    assert_eq!(
        p.addresses[0].text,
        "2nd Floor, Sample Apartments, Amaravati, Andhra Pradesh 522000, India"
    );
    let father = &p.parents[0];
    assert_eq!(
        (father.relation.as_str(), father.name.as_deref()),
        ("Father", Some("Ravi Sharma"))
    );
    assert_eq!(father.more.len(), 1);
    // Personal details lose the name and mobile and the empty field;
    // the proctor and hostel sections are not details.
    let personal = &p.details[0];
    assert_eq!(
        (personal.title.as_str(), personal.count),
        ("Personal details", 2)
    );
    assert!(personal.groups[0].fields[1].secret);
    assert_eq!(p.details.len(), 1, "family keeps only its parents");
}

#[test]
fn mentor_and_messages() {
    let data = MentorData {
        details: vec![
            field("Faculty Name", "Dr. A B"),
            field("Faculty Designation", "Assistant Professor"),
            field("Cabin", "AB1-201"),
            field("Faculty Email", "ab@vitap.ac.in"),
            field("Faculty Intercom", "1234"),
        ],
        messages: vec![vtop_proto::types::MentorMessage {
            fields: vec![
                field("Sl.No.", "1"),
                field("Date", "01-Nov-2026"),
                field("Message", "Meet me"),
            ],
        }],
        update_time: 3,
    };
    let m = Mentor::of(data);
    assert_eq!(
        (m.name.as_deref(), m.initials.as_str()),
        (Some("Dr. A B"), "DA")
    );
    assert_eq!(m.cabin.as_deref(), Some("AB1-201"));
    assert_eq!(m.more.len(), 1);
    assert_eq!(m.messages[0].body, "Meet me");
    assert_eq!(m.messages[0].meta, ["Date: 01-Nov-2026"]);
}

#[test]
fn text() {
    assert_eq!(
        nice_case("BOARD OF INTERMEDIATE EDUCATION"),
        "Board of Intermediate Education"
    );
    assert_eq!(nice_case("OC"), "OC");
    assert_eq!(nice_case("Mixed Case"), "Mixed Case");
    assert_eq!(
        nice_label("EMP.ID(IF EMPLOYED IN VIT)"),
        "Emp. ID (if employed in VIT)"
    );
    assert_eq!(details_title("EDUCATIONAL INFORMATION"), "Education");
    assert!(!has_value(" n/a ") && has_value("0"));
    assert!(is_serial("Sl.No.") && !is_serial("Name"));
}

#[test]
fn mess_fee_word_boundary_and_pincode_only_address() {
    let mut p = profile();
    for section in &mut p.sections {
        for group in &mut section.groups {
            for f in &mut group.fields {
                if f.label == "MESS INFORMATION" {
                    f.value = "Coffee".into();
                }
                if group.title == "CURRENT ADDRESS" && f.label != "PINCODE" && f.label != "COUNTRY"
                {
                    f.value = "-".into();
                }
            }
        }
    }
    let p = Profile::new(p, None);
    assert_eq!(
        p.hostel.as_ref().and_then(|h| h.line.as_deref()),
        Some("4 Bed AC · Coffee")
    );
    assert_eq!(p.addresses[0].text, "522000, India");
}

#[test]
fn secret_labels_and_debug_redaction() {
    for label in [
        "AADHAR NUMBER",
        "PAN Card",
        "Passport No",
        "Bank Account Number",
        "DATE OF BIRTH",
        "IFSC Code",
        // Spelling variants of the same identifiers.
        "D.O.B",
        "D.O.B. No",
        "Birth Date",
        "Voter ID No",
        "Driving Licence Number",
        "Driving License No",
        "UID Number",
        "Unique Identification Number",
        "Bank A/C No",
        "Bank Details",
        "IBAN",
        "SWIFT Code",
        "GSTIN",
        "Tax ID No",
    ] {
        assert!(is_secret(label), "{label}");
    }
    for label in ["COMPANY NAME", "NATIVE LANGUAGE", "PANEL", "DOBSON HALL"] {
        assert!(!is_secret(label), "{label}");
    }
    let field = Field {
        label: "Aadhar number".into(),
        value: "123412341234".into(),
        raw: "123412341234".into(),
        secret: true,
    };
    assert!(!format!("{field:?}").contains("123412341234"));
    let contact = Contact {
        label: "Mobile".into(),
        value: "9876543210".into(),
        kind: ContactKind::Phone,
    };
    assert!(!format!("{contact:?}").contains("9876543210"));
    // The sub-records redact too: a derived Debug printed the room,
    // the address text, a parent's name and a mentor message body.
    let p = Profile::new(profile(), None);
    let hostel = format!("{:?}", p.hostel);
    assert!(
        !hostel.contains("101") && !hostel.contains("MH-2"),
        "{hostel}"
    );
    let address = format!("{:?}", p.addresses[0]);
    assert!(!address.contains("522000"), "{address}");
    let parent = format!("{:?}", p.parents[0]);
    assert!(
        !parent.contains("Ravi") && !parent.contains("9000000000"),
        "{parent}"
    );
    let message = MentorMessage {
        body: "Meet me".into(),
        meta: vec!["Date: 01-Nov-2026".into()],
    };
    assert!(!format!("{message:?}").contains("Meet me"));
}

#[test]
fn label_words_not_substrings_and_duplicates_kept() {
    // "Username"/"Surname" contain "name" but are not the mentor's name;
    // a second email stays in `more`; "Message Date" is not the body.
    let m = Mentor::of(MentorData {
        details: vec![
            field("Username", "prof.x"),
            field("Faculty Name", "Dr. A B"),
            field("Faculty Email", "a@vitap.ac.in"),
            field("Email", "b@vitap.ac.in"),
        ],
        messages: vec![vtop_proto::types::MentorMessage {
            fields: vec![
                field("Message Date", "01-Nov-2026"),
                field("Message", "Meet me"),
            ],
        }],
        update_time: 3,
    });
    assert_eq!(m.name.as_deref(), Some("Dr. A B"));
    assert_eq!(m.more.len(), 2, "username and the second email");
    assert_eq!(m.messages[0].body, "Meet me");
    assert_eq!(m.messages[0].meta, ["Message Date: 01-Nov-2026"]);

    // "Surname" is not the parent's name, and a second mobile is kept.
    let father = Parent::of(&group(
        "FATHER DETAILS",
        vec![
            field("SURNAME", "SHARMA"),
            field("FATHER NAME", "RAVI SHARMA"),
            field("MOBILE NUMBER", "9000000000"),
            field("MOBILE NUMBER", "9000000001"),
        ],
    ));
    assert_eq!(father.name.as_deref(), Some("Ravi Sharma"));
    assert_eq!(father.more.len(), 2, "surname and the second mobile");

    // "Shipping" contains "PIN" but is an address line; a second pincode
    // field is kept as a line instead of replacing the first.
    let text = address(&group(
        "CURRENT ADDRESS",
        vec![
            field("SHIPPING ADDRESS", "SAMPLE STREET"),
            field("PINCODE", "522000"),
            field("PIN CODE", "522001"),
        ],
    ));
    assert!(text.contains("Sample Street"), "{text}");
    assert!(text.contains("522000") && text.contains("522001"), "{text}");

    assert!(is_secret("PANNo") && is_secret("IFSCCode") && is_secret("UIDNumber"));
    assert!(!is_secret("Panchayat"));
    assert_eq!(nice_case("ÉLODIE"), "Élodie");
    assert_eq!(details_title("INFORMATION"), "More details");
}

#[test]
fn shard82_regressions() {
    // One-word spellings of the same identifiers stay masked.
    for label in [
        "Birthdate",
        "DateofBirth",
        "AccountNumber",
        "DrivingLicence Number",
        "SocialSecurity Number",
    ] {
        assert!(is_secret(label), "{label}");
    }
    // "Department Name" is not the mentor's name.
    let m = Mentor::of(MentorData {
        details: vec![
            field("Department Name", "Computer Science"),
            field("Faculty Name", "Dr. A B"),
        ],
        messages: Vec::new(),
        update_time: 3,
    });
    assert_eq!(m.name.as_deref(), Some("Dr. A B"));
    assert_eq!(m.lines, ["Computer Science"]);
    assert!(m.more.is_empty());
}

#[test]
fn shard82_round2_regressions() {
    // One-word / variant spellings of the same identifiers stay masked.
    for label in ["Birthday", "Birth Day", "TaxID", "SSNNumber", "SSNNo"] {
        assert!(is_secret(label), "{label}");
    }
    assert!(!is_secret("SSNAGAR"));
    assert_eq!(details_title("MISINFORMATION"), "Misinformation details");
    assert_eq!(nice_label("FACULTY (VIT) ID)"), "Faculty (VIT) ID)");
    assert_eq!(initials("(Kunal) Ugale"), "KU");

    // A family bank-details group is not a parent; an address group's
    // mobile is a contact, not an address line or dropped; a personal
    // email is a contact wherever it is filed.
    let mut p = profile();
    for section in &mut p.sections {
        if section.title.contains("FAMILY") {
            section.groups.push(group(
                "BANK DETAILS",
                vec![field("BANK NAME", "SAMPLE BANK")],
            ));
        }
        for group in &mut section.groups {
            if group.title == "CURRENT ADDRESS" {
                group.fields.push(field("MOBILE NUMBER", "9111111111"));
            }
            if group.title.is_empty() && section.title.contains("PERSONAL") {
                group.fields.push(field("EMAIL", "personal@example.com"));
            }
        }
    }
    let p = Profile::new(p, None);
    assert_eq!(p.parents.len(), 1);
    assert!(
        p.details
            .iter()
            .flat_map(|s| &s.groups)
            .flat_map(|g| &g.fields)
            .any(|f| f.value == "Sample Bank"),
        "bank details stay in details"
    );
    assert!(
        !p.addresses[0].text.contains("9111111111"),
        "{}",
        p.addresses[0].text
    );
    assert!(
        p.contacts.iter().any(|c| c.value == "9111111111"),
        "{:?}",
        p.contacts.iter().map(|c| &c.label).collect::<Vec<_>>()
    );
    assert!(p.contacts.iter().any(|c| c.value == "personal@example.com"));

    // Mentor name/designation in caps read like the parent's.
    let m = Mentor::of(MentorData {
        details: vec![
            field("Faculty Name", "PRASHANTH KUMAR"),
            field("Faculty Designation", "ASSISTANT PROFESSOR"),
        ],
        messages: Vec::new(),
        update_time: 3,
    });
    assert_eq!(m.name.as_deref(), Some("Prashanth Kumar"));
    assert_eq!(m.lines, ["Assistant Professor"]);

    // Label punctuation variants still match.
    assert_eq!(
        field_value(&[group("", vec![field("ROOM NO", "101")])], "ROOM NO.").as_deref(),
        Some("101")
    );
}

#[test]
fn shard82_round3_regressions() {
    // Credentials are secret fields: shown masked, never copyable.
    for label in [
        "Password",
        "Pass Word",
        "Passcode",
        "OTP",
        "OTPNo",
        "CVV",
        "Secret Key",
    ] {
        assert!(is_secret(label), "{label}");
    }
    assert!(!is_secret("Secretary Name"));

    // A secret field filed in the address group is not printed as an
    // address line, and one in a mentor message is not its meta/body.
    let text = address(&group(
        "CURRENT ADDRESS",
        vec![
            field("STREET", "SAMPLE STREET"),
            field("AADHAR NUMBER", "123412341234"),
            field("DATE OF BIRTH", "01-JAN-2000"),
        ],
    ));
    assert!(text.contains("Sample Street"), "{text}");
    assert!(!text.contains("123412341234") && !text.contains("2000"), "{text}");
    let m = Mentor::of(MentorData {
        details: vec![field("Faculty Name", "Dr. A B")],
        messages: vec![vtop_proto::types::MentorMessage {
            fields: vec![
                field("Message", "Meet me"),
                field("PAN Card", "ABCDE1234F"),
            ],
        }],
        update_time: 3,
    });
    assert_eq!(m.messages[0].body, "Meet me");
    assert!(m.messages[0].meta.is_empty(), "{:?}", m.messages[0].meta);

    // An organisation's name is not the parent's name.
    let father = Parent::of(&group(
        "FATHER DETAILS",
        vec![
            field("COMPANY NAME", "SAMPLE LTD"),
            field("FATHER NAME", "RAVI SHARMA"),
        ],
    ));
    assert_eq!(father.name.as_deref(), Some("Ravi Sharma"));
    assert_eq!(father.more.len(), 1, "company name stays in more");
}
