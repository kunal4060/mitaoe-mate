//! Ready-to-draw student profile and mentor view records. Zero I/O.

use vtop_proto::types::{MentorData, ProfileField, ProfileGroup, StudentProfile};

/// The signed-in student's profile and mentor, ready to draw.
/// `Debug` is manual and counts-only: a derived one would print the name,
/// regno, photo, contacts, addresses and every detail field into any log
/// or panic message that formats it.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Profile {
    /// In title case.
    pub name: String,
    /// Up to two letters.
    pub initials: String,
    pub registration_number: String,
    pub program: String,
    pub school: String,
    /// VTOP's photo as base64 JPEG; empty without one.
    pub photo: String,
    pub hostel: Option<Hostel>,
    /// VIT email, mobile, parent WhatsApp, personal email.
    pub contacts: Vec<Contact>,
    pub addresses: Vec<Address>,
    pub parents: Vec<Parent>,
    /// Every field the cards above do not show, by VTOP's section.
    pub details: Vec<DetailSection>,
    pub mentor: Option<Mentor>,
    /// Unix seconds.
    pub updated_at: i64,
}

/// "MH-2 · Room 101" over "4 Bed AC · Non-Veg Mess".
/// `Debug` is manual and empty, as [`Profile`]'s: the derived one printed
/// the block and room into any log that formatted it.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Hostel {
    pub title: String,
    pub line: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ContactKind {
    Phone,
    Email,
    WhatsApp,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Contact {
    pub label: String,
    pub value: String,
    pub kind: ContactKind,
}

impl std::fmt::Debug for Contact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Contact")
            .field("label", &self.label)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// One address as a line of text. `Debug` shows the title only, never
/// the address text (see [`Profile`]).
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Address {
    pub title: String,
    pub text: String,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Parent {
    /// "Father", "Mother", "Guardian".
    pub relation: String,
    pub name: Option<String>,
    pub initials: String,
    pub occupation: Option<String>,
    pub contacts: Vec<Contact>,
    /// The other fields with a value.
    pub more: Vec<Field>,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Field {
    /// In sentence case: "Date of birth".
    pub label: String,
    /// In title case, as shown.
    pub value: String,
    /// VTOP's value, for copying.
    pub raw: String,
    /// Aadhaar/PAN/passport/bank/DOB: shown masked until tapped, never copyable.
    pub secret: bool,
}

impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Values are profile PII even when not `secret` (income, address
        // parts, …); the label and flag are enough to debug with.
        f.debug_struct("Field")
            .field("label", &self.label)
            .field("secret", &self.secret)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct FieldGroup {
    /// VTOP's sub-heading; empty for a section's first group.
    pub title: String,
    pub fields: Vec<Field>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct DetailSection {
    /// "Personal details", "Education".
    pub title: String,
    pub groups: Vec<FieldGroup>,
    pub count: i32,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct Mentor {
    /// None when no mentor is assigned.
    pub name: Option<String>,
    pub initials: String,
    /// Designation, department.
    pub lines: Vec<String>,
    pub cabin: Option<String>,
    pub contacts: Vec<Contact>,
    pub more: Vec<Field>,
    /// VTOP drops them after a week.
    pub messages: Vec<MentorMessage>,
    pub updated_at: i64,
}

#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct MentorMessage {
    pub body: String,
    /// The other columns: "Date: 01-Nov-2026".
    pub meta: Vec<String>,
}

impl std::fmt::Debug for Hostel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Hostel")
            .field("line", &self.line.is_some())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Address {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Address")
            .field("title", &self.title)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Parent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Relation and counts only: the name, occupation and contacts
        // are family PII (see `Profile`).
        f.debug_struct("Parent")
            .field("relation", &self.relation)
            .field("name", &self.name.is_some())
            .field("contacts", &self.contacts.len())
            .field("more", &self.more.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Mentor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Mentor")
            .field("name", &self.name.is_some())
            .field("lines", &self.lines.len())
            .field("cabin", &self.cabin.is_some())
            .field("contacts", &self.contacts.len())
            .field("more", &self.more.len())
            .field("messages", &self.messages.len())
            .field("updated_at", &self.updated_at)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for MentorMessage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MentorMessage")
            .field("meta", &self.meta.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Profile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Profile")
            .field("program", &self.program)
            .field("school", &self.school)
            .field("photo_len", &self.photo.len())
            .field("hostel", &self.hostel.is_some())
            .field("contacts", &self.contacts.len())
            .field("addresses", &self.addresses.len())
            .field("parents", &self.parents.len())
            .field("details", &self.details.len())
            .field("mentor", &self.mentor.is_some())
            .field("updated_at", &self.updated_at)
            .finish_non_exhaustive()
    }
}

impl Profile {
    pub fn new(data: StudentProfile, mentor: Option<MentorData>) -> Self {
        let mut hostel = Vec::new();
        let mut addresses = Vec::new();
        let mut parents = Vec::new();
        let mut personal = Vec::new();
        let mut details = Vec::new();
        for section in &data.sections {
            let title = section.title.to_uppercase();
            if title.contains("PROCTOR") {
                continue; // The mentor has its own tab.
            }
            if title.contains("HOSTEL") {
                // A second hostel section adds to the first, not over it.
                hostel.extend(section.groups.iter().cloned());
                continue;
            }
            let mut rest = Vec::new();
            for group in &section.groups {
                // Whole words, and a parent relation for the parents
                // card: a family "BANK DETAILS" group became a parent
                // named "Bank", and "ADDRESSING ..." an address.
                let words = label_words(&group.title);
                let is_address = words.iter().any(|w| w == "address");
                let is_parent = words == ["details"]
                    || (words.iter().any(|w| w == "details")
                        && words.iter().any(|w| {
                            matches!(
                                w.as_str(),
                                "father" | "mother" | "guardian" | "parent" | "spouse"
                            )
                        }));
                if title.contains("PERSONAL") && is_address {
                    addresses.push(group.clone());
                } else if title.contains("FAMILY") && is_parent {
                    parents.push(group.clone());
                } else {
                    rest.push(group.clone());
                }
            }
            if title.contains("PERSONAL") {
                personal.extend(rest.iter().cloned());
            }
            let groups: Vec<FieldGroup> = rest
                .iter()
                .map(|group| FieldGroup {
                    title: group.title.trim().to_string(),
                    // Only the personal section's name/mobile/email
                    // are shown above; the same label in another
                    // section is that section's field, not a repeat
                    // to drop.
                    fields: fields(
                        group
                            .fields
                            .iter()
                            .filter(|f| !(title.contains("PERSONAL") && shown_above(&f.label))),
                    ),
                })
                .filter(|group| !group.fields.is_empty())
                .collect();
            let count = groups.iter().map(|g| g.fields.len()).sum::<usize>() as i32;
            if count > 0 {
                details.push(DetailSection {
                    title: details_title(&section.title),
                    groups,
                    count,
                });
            }
        }
        let mut contacts = Vec::new();
        if has_value(&data.vit_email) {
            contacts.push(contact("VIT email", &data.vit_email));
        }
        if let Some(mobile) = field_value(&personal, "MOBILE NUMBER") {
            contacts.push(contact("Mobile", &mobile));
        }
        let with_addresses: Vec<ProfileGroup> =
            personal.iter().chain(&addresses).cloned().collect();
        if let Some(whatsapp) = field_value(&with_addresses, "PARENT WHATSAPP NUMBER") {
            contacts.push(contact("Parent WhatsApp", &whatsapp));
        }
        // Personal email wherever VTOP files it (the personal groups
        // or an address group), and an address group's phone/mobile:
        // both were dropped entirely (the address line skips contact
        // fields, and only address-group email was read).
        for group in personal.iter().chain(&addresses) {
            for (label, field) in [
                ("Personal email", "EMAIL"),
                ("Phone", "PHONE NUMBER"),
                ("Phone", "PHONE"),
                ("Phone", "MOBILE NUMBER"),
                ("Phone", "MOBILE"),
            ] {
                if let Some(value) = field_value(std::slice::from_ref(group), field)
                    && !contacts
                        .iter()
                        .any(|c| c.value.eq_ignore_ascii_case(&value))
                {
                    contacts.push(contact(label, &value));
                }
            }
        }
        let name = nice_case(&data.name);
        Self {
            initials: initials(&name),
            name,
            registration_number: data.registration_number.trim().to_string(),
            program: data.program.trim().to_string(),
            school: data.school.trim().to_string(),
            photo: data.photo,
            hostel: Hostel::of(&hostel),
            contacts,
            addresses: addresses
                .iter()
                .filter_map(|group| {
                    let text = address(group);
                    (!text.is_empty()).then(|| Address {
                        // A group titled just "ADDRESS" leaves no title;
                        // the row still needs its label line.
                        title: match nice_case(strip_suffix(&group.title, "ADDRESS")) {
                            title if title.is_empty() => "Address".to_string(),
                            title => title,
                        },
                        text,
                    })
                })
                .collect(),
            parents: parents.iter().map(Parent::of).collect(),
            details,
            mentor: mentor.map(Mentor::of),
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
        }
    }
}

impl Hostel {
    /// None without a room.
    fn of(groups: &[ProfileGroup]) -> Option<Self> {
        let room = field_value(groups, "ROOM NO.")?;
        // "MH-2 (MH-2) (MH-2 - Block )" → "MH-2".
        let block = field_value(groups, "BLOCK NAME")
            .map(|b| b.split('(').next().unwrap_or_default().trim().to_string())
            .filter(|b| !b.is_empty());
        let bed = field_value(groups, "BED TYPE")
            .map(|b| bed_type(&b))
            .filter(|b| !b.is_empty());
        // "Non-Veg Mess Fee - " → "Non-Veg Mess".
        let mess = field_value(groups, "MESS INFORMATION").map(|m| {
            let trimmed = m.trim_end_matches([' ', '-']);
            let lower = trimmed.to_lowercase();
            // Only a trailing " fee" word goes: "Coffee" keeps its ending.
            lower
                .strip_suffix(" fee")
                .and_then(|_| trimmed.get(..trimmed.len().saturating_sub(4)))
                .unwrap_or(trimmed)
                .trim()
                .to_string()
        });
        let mess = mess.filter(|m| has_value(m));
        let line = [bed, mess].into_iter().flatten().collect::<Vec<_>>();
        Some(Self {
            title: block
                .into_iter()
                .chain([format!("Room {room}")])
                .collect::<Vec<_>>()
                .join(" · "),
            line: (!line.is_empty()).then(|| line.join(" · ")),
        })
    }
}

impl Parent {
    fn of(group: &ProfileGroup) -> Self {
        let relation = match nice_case(strip_suffix(&group.title, "DETAILS")) {
            relation if relation.is_empty() => "Parent".to_string(),
            relation => relation,
        };
        // The shown fields by index, not by label: a second field with the
        // same label (another mobile number) is its own field and stays in
        // `more`, and "Surname" is not the name field — `ends_with("NAME")`
        // took it as one whenever it came first.
        let shown = |label: &str| {
            group.fields.iter().position(|f| {
                f.label
                    .trim()
                    .trim_end_matches([':', '.'])
                    .trim()
                    .eq_ignore_ascii_case(label)
                    && has_value(&f.value)
            })
        };
        // The person's name, not an organisation's: "Company Name"
        // ahead of "Father Name" was read as the parent (as
        // "Department Name" was for the mentor).
        let is_name = |f: &ProfileField, plain: bool| {
            let words = label_words(&f.label);
            (words.first().is_some_and(|w| w == "name")
                || words.last().is_some_and(|w| w == "name"))
                && has_value(&f.value)
                && (!plain
                    || !words.iter().any(|w| {
                        matches!(
                            w.as_str(),
                            "company"
                                | "bank"
                                | "employer"
                                | "organisation"
                                | "organization"
                                | "school"
                                | "college"
                                | "institution"
                        )
                    }))
        };
        let name_at = group
            .fields
            .iter()
            .position(|f| is_name(f, true))
            .or_else(|| group.fields.iter().position(|f| is_name(f, false)));
        let at = |index: Option<usize>| {
            index
                .and_then(|i| group.fields.get(i))
                .map(|field| field.value.trim().to_string())
        };
        let (name, occupation, mobile, email) = (
            at(name_at),
            at(shown("OCCUPATION")),
            at(shown("MOBILE NUMBER")),
            at(shown("EMAIL")),
        );
        let shown_at = [
            name_at,
            shown("OCCUPATION"),
            shown("MOBILE NUMBER"),
            shown("EMAIL"),
        ];
        let more = fields(
            group
                .fields
                .iter()
                .enumerate()
                .filter(|(i, _)| !shown_at.contains(&Some(*i)))
                .map(|(_, f)| f),
        );
        Self {
            initials: initials(&nice_case(name.as_deref().unwrap_or(&relation))),
            name: name.as_deref().map(nice_case),
            relation,
            occupation: occupation.as_deref().map(nice_case),
            contacts: [("Mobile", mobile), ("Email", email)]
                .into_iter()
                .filter_map(|(label, value)| Some(contact(label, &value?)))
                .collect(),
            more,
        }
    }
}

impl Mentor {
    fn of(data: MentorData) -> Self {
        // Whole label words, not substrings: "Username" and "Surname" both
        // contain "name", and substring matching took the first of them as
        // the mentor's name (and hid it from `more`).
        let detail_at = |label: &str| {
            data.details.iter().position(|f| {
                label_words(&f.label).iter().any(|w| w == label) && has_value(&f.value)
            })
        };
        let at = |index: Option<usize>| {
            index
                .and_then(|i| data.details.get(i))
                .map(|field| field.value.trim().to_string())
        };
        const SHOWN: [&str; 6] = [
            "name",
            "designation",
            "email",
            "mobile",
            "cabin",
            "department",
        ];
        // Shown fields by index: a second field with a shown label (another
        // email) stays in `more` instead of vanishing with the first.
        let mut shown_at: Vec<Option<usize>> = SHOWN.iter().map(|label| detail_at(label)).collect();
        // The name field itself, not any label containing the word:
        // "Department Name" ahead of "Faculty Name" was read as the
        // mentor's name (and shown again as the department line).
        let name_at = {
            let is_name = |f: &ProfileField, plain: bool| {
                let words = label_words(&f.label);
                (words.first().is_some_and(|w| w == "name")
                    || words.last().is_some_and(|w| w == "name"))
                    && has_value(&f.value)
                    && (!plain
                        || !words.iter().any(|w| {
                            matches!(
                                w.as_str(),
                                "department" | "designation" | "cabin" | "email" | "mobile"
                            )
                        }))
            };
            data.details
                .iter()
                .position(|f| is_name(f, true))
                .or_else(|| data.details.iter().position(|f| is_name(f, false)))
        };
        let name = at(name_at).as_deref().map(nice_case);
        if let Some(slot) = shown_at.first_mut() {
            *slot = name_at;
        }
        Self {
            initials: name.as_deref().map_or_default(initials),
            lines: [at(detail_at("designation")), at(detail_at("department"))]
                .into_iter()
                .flatten()
                .map(|line| nice_case(&line))
                .collect(),
            cabin: at(detail_at("cabin")),
            contacts: [
                ("Mobile", at(detail_at("mobile"))),
                ("Email", at(detail_at("email"))),
            ]
            .into_iter()
            .filter_map(|(label, value)| Some(contact(label, &value?)))
            .collect(),
            more: fields(
                data.details
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !shown_at.contains(&Some(*i)))
                    .map(|(_, f)| f),
            ),
            messages: data
                .messages
                .iter()
                .filter_map(|message| {
                    let fields: Vec<&ProfileField> = message
                        .fields
                        .iter()
                        .filter(|f| {
                            has_value(&f.value) && !is_serial(&f.label) && !is_secret(&f.label)
                        })
                        .collect();
                    // The column headed "message" (exactly, before a
                    // "Message Date" column that merely contains the word),
                    // else the longest cell.
                    let body = fields
                        .iter()
                        .find(|f| label_words(&f.label) == ["message"])
                        .or_else(|| {
                            fields
                                .iter()
                                .find(|f| label_words(&f.label).iter().any(|w| w == "message"))
                        })
                        .or_else(|| fields.iter().max_by_key(|f| f.value.len()))?;
                    Some(MentorMessage {
                        body: body.value.trim().to_string(),
                        meta: fields
                            .iter()
                            .filter(|f| !std::ptr::eq(**f, *body))
                            .map(|f| {
                                if f.label.trim().is_empty() {
                                    f.value.trim().to_string()
                                } else {
                                    format!("{}: {}", f.label.trim(), f.value.trim())
                                }
                            })
                            .collect(),
                    })
                })
                .collect(),
            name,
            updated_at: i64::try_from(data.update_time).unwrap_or(0),
        }
    }
}

/// The fields with a value, labelled and cased for display.
fn fields<'a>(source: impl Iterator<Item = &'a ProfileField>) -> Vec<Field> {
    source
        .filter(|f| has_value(&f.value))
        .map(|f| Field {
            label: nice_label(&f.label),
            value: nice_case(&f.value),
            raw: f.value.trim().to_string(),
            secret: is_secret(&f.label),
        })
        .collect()
}

fn contact(label: &str, value: &str) -> Contact {
    Contact {
        label: label.to_string(),
        value: value.trim().to_string(),
        kind: if value.contains('@') {
            ContactKind::Email
        } else if label.to_lowercase().contains("whatsapp") {
            ContactKind::WhatsApp
        } else {
            ContactKind::Phone
        },
    }
}

/// A label's lowercase words: "Faculty Email-ID" → ["faculty", "email", "id"].
/// Label matching goes by whole words so "Username" never answers for "name"
/// and "Shipping" never for "pin".
fn label_words(label: &str) -> Vec<String> {
    label
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_string)
        .collect()
}

/// The name is in the header and the contacts have their own card.
fn shown_above(label: &str) -> bool {
    matches!(
        label
            .trim()
            .trim_end_matches([':', '.'])
            .trim()
            .to_uppercase()
            .as_str(),
        "STUDENT NAME" | "MOBILE NUMBER" | "PARENT WHATSAPP NUMBER" | "EMAIL"
    )
}

/// The address lines in VTOP's order, the pincode after the state, India last.
fn address(group: &ProfileGroup) -> String {
    let mut parts = Vec::new();
    let mut pincode = None;
    for field in &group.fields {
        // Whole words: "Shipping Address" contains "PIN" but is not
        // one, and "Phonetic" is not a phone. A mobile/telephone
        // field is a contact, not an address line (it printed in the
        // address); contacts read it from the group instead.
        let words = label_words(&field.label);
        if !has_value(&field.value)
            // A secret field filed in the address group (Aadhaar, DOB,
            // password) is not an address line: printing it here lost
            // the masked/non-copyable flag `fields` would have set.
            || is_secret(&field.label)
            || words.iter().any(|w| {
                matches!(
                    w.as_str(),
                    "phone" | "mobile" | "telephone" | "email" | "whatsapp"
                )
            })
        {
            continue;
        }
        if words
            .iter()
            .any(|w| matches!(w.as_str(), "pin" | "pincode" | "zip" | "zipcode"))
            || words.join("") == "postalcode"
        {
            // A second pincode field is an address line, not a replacement:
            // overwriting dropped the first from the address entirely.
            if pincode.is_none() {
                pincode = Some(field.value.trim().to_string());
                continue;
            }
        }
        parts.push(
            nice_case(&field.value)
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    let country = ((parts.len() > 1 || pincode.is_some())
        && parts
            .last()
            .is_some_and(|p| p.eq_ignore_ascii_case("india")))
    .then(|| parts.pop())
    .flatten();
    match (pincode, parts.last_mut()) {
        (Some(pin), Some(last)) => {
            last.push(' ');
            last.push_str(&pin);
        }
        // A pincode alone (or with only the country) is still the address.
        (Some(pin), None) => parts.push(pin),
        (None, _) => {}
    }
    parts.extend(country);
    parts.join(", ")
}

fn strip_suffix<'a>(title: &'a str, suffix: &str) -> &'a str {
    let trimmed = title.trim();
    if trimmed.to_uppercase().ends_with(suffix) {
        trimmed
            .get(..trimmed.len().saturating_sub(suffix.len()))
            .unwrap_or(trimmed)
            .trim()
    } else {
        trimmed
    }
}

/// VTOP shows "-", "NA" or nothing for fields that do not apply.
fn has_value(value: &str) -> bool {
    !matches!(
        value.trim().to_uppercase().as_str(),
        "" | "-" | "NA" | "N/A"
    )
}

/// The first shown value labelled `label` (any case) in `groups`.
fn field_value(groups: &[ProfileGroup], label: &str) -> Option<String> {
    // "ROOM NO" and "ROOM NO." / "MOBILE NUMBER:" are the same label.
    let norm = |s: &str| s.trim().trim_end_matches([':', '.']).trim().to_uppercase();
    let label = norm(label);
    groups
        .iter()
        .flat_map(|g| &g.fields)
        .find(|f| norm(&f.label) == label && has_value(&f.value))
        .map(|f| f.value.trim().to_string())
}

pub fn is_secret(label: &str) -> bool {
    // Mirrors the MCP profile masking (PAN/passport/bank) plus DOB: these
    // render masked and non-copyable in the UI, not just to agents. The
    // spelling variants matter: "D.O.B" splits into D/O/B (never the word
    // DOB), and "Birth Date", voter/driving-licence/UID and "Bank A/C No"
    // labels carried the same identifiers unmasked and copyable.
    let upper = label.to_uppercase();
    let squashed: String = upper
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    upper.contains("AADHAR")
        || upper.contains("AADHAAR")
        || upper.contains("PASSPORT")
        || upper.contains("BANK ACCOUNT")
        || upper.contains("ACCOUNT NUMBER")
        || upper.contains("ACCOUNT NO")
        || upper.contains("DATE OF BIRTH")
        || upper.contains("BIRTH DATE")
        || upper.contains("BIRTH DAY")
        || upper.contains("VOTER")
        || upper.contains("DRIVING LICEN")
        || upper.contains("UNIQUE IDENTIFICATION")
        // The same identifiers under their other labels: a bank-details
        // field carries the account number, and IBAN/SWIFT/GSTIN/SSN/
        // tax-id/social-security are account and identity numbers too.
        || upper.contains("BANK DETAIL")
        || upper.contains("SOCIAL SECURITY")
        || upper.contains("TAX ID")
        || squashed.contains("BANKAC")
        // The same labels written as one word carry no spaces for the
        // checks above: "Birthdate", "DateofBirth", "AccountNumber",
        // "DrivingLicence" rendered unmasked and copyable.
        || squashed.contains("BIRTHDATE")
        || squashed.contains("BIRTHDAY")
        || squashed.contains("TAXID")
        || squashed.contains("DATEOFBIRTH")
        || squashed.contains("ACCOUNTNUMBER")
        || squashed.contains("DRIVINGLICEN")
        || squashed.contains("SOCIALSECURITY")
        // Credentials themselves: a password/passcode field rendered
        // shown and copyable, as did an OTP/CVV field.
        || squashed.contains("PASSWORD")
        || squashed.contains("PASSCODE")
        || squashed.contains("UNIQUEIDENTIFICATION")
        || upper.split(|c: char| !c.is_ascii_alphanumeric()).any(|word| {
            matches!(
                word,
                "PAN" | "DOB" | "IFSC" | "UID" | "UIDAI" | "IBAN" | "SWIFT" | "GSTIN" | "SSN"
                | "OTP" | "CVV" | "SECRET"
            )
        })
        || squashed
            .strip_prefix("DOB")
            .is_some_and(|rest| matches!(rest, "" | "NO" | "NUMBER" | "DATE"))
        // The same identifiers written as one word ("PANNo", "IFSCCode",
        // "UIDNumber") split into no word above; the suffix bound keeps
        // "PANEL"/"Panchayat" out.
        || ["PAN", "IFSC", "UID", "SSN", "OTP", "CVV"].iter().any(|prefix| {
            squashed
                .strip_prefix(prefix)
                .is_some_and(|rest| matches!(rest, "NO" | "NUMBER" | "CARD" | "CODE"))
        })
}

fn is_serial(label: &str) -> bool {
    let letters: String = label
        .to_lowercase()
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect();
    matches!(letters.as_str(), "slno" | "sno" | "no")
}

/// "PERSONAL INFORMATION" → "Personal details"; "EDUCATIONAL INFORMATION" → "Education".
fn details_title(title: &str) -> String {
    let trimmed = title.trim();
    // Only the trailing word goes: "MISINFORMATION" is not "Mis".
    let base = trimmed
        .to_uppercase()
        .strip_suffix("INFORMATION")
        .and_then(|_| trimmed.get(..trimmed.len().saturating_sub("INFORMATION".len())))
        .filter(|head| head.is_empty() || head.ends_with(char::is_whitespace))
        .unwrap_or(trimmed);
    let name = nice_label(base);
    if name == "Educational" {
        "Education".to_string()
    } else if name.is_empty() {
        // A section titled "" or just "INFORMATION" still needs a heading,
        // not a bare " details".
        "More details".to_string()
    } else {
        format!("{name} details")
    }
}

/// "4- BED -AC" → "4 Bed AC".
fn bed_type(value: &str) -> String {
    nice_case(
        &value
            .split('-')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// VTOP's upper-case labels in sentence case, keeping the abbreviations:
/// "EMP.ID(IF EMPLOYED IN VIT)" → "Emp. ID (if employed in VIT)".
fn nice_label(label: &str) -> String {
    let words = label
        .trim()
        .to_lowercase()
        .replace("no.of.", "")
        .replace("emp.id(", "emp. id (")
        .split_whitespace()
        .map(|w| {
            // "(vit)" / "id)" keep the abbreviation upper, punctuation
            // and all.
            let core = w.trim_matches(|c: char| !c.is_alphanumeric());
            if matches!(core, "vit" | "id") {
                w.replace(core, &core.to_uppercase())
            } else {
                w.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

/// Words kept lower case inside a value: "Board of Intermediate".
const MINOR: [&str; 9] = ["and", "of", "the", "for", "to", "in", "at", "on", "by"];
/// Short words that are words, not abbreviations.
const SHORT: [&str; 9] = ["YES", "NO", "MR", "MRS", "DR", "ST", "RD", "OPP", "BED"];

/// An all-caps (or all-lowercase) value in title case: "ANDHRA PRADESH" →
/// "Andhra Pradesh". Emails and mixed case stay; short abbreviations like
/// OC, MPC or B+ stay upper case.
fn nice_case(value: &str) -> String {
    let v = value.trim().replace(',', ", ").replace(",  ", ", ");
    if v.contains('@') || (v != v.to_uppercase() && v != v.to_lowercase()) {
        return v;
    }
    let all_caps = v == v.to_uppercase();
    v.split(' ')
        .enumerate()
        .map(|(i, w)| word(w, i == 0, all_caps))
        .collect::<Vec<_>>()
        .join(" ")
}

fn word(w: &str, first: bool, all_caps: bool) -> String {
    let lower = w.to_lowercase();
    let letters: String = w
        .to_uppercase()
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    if !first && MINOR.contains(&lower.as_str()) {
        return lower;
    }
    if all_caps
        && !letters.is_empty()
        && letters.chars().count() <= 3
        && !SHORT.contains(&letters.as_str())
        && !MINOR.contains(&letters.to_lowercase().as_str())
        && !w.chars().any(|c| c.is_ascii_digit())
    {
        return w.to_uppercase();
    }
    // The first letter, not the first ASCII letter: "ÉLODIE" title-cased
    // to "éLodie" when the search skipped the accented first letter.
    let found = lower
        .char_indices()
        .find(|(_, c)| c.is_alphabetic())
        .and_then(|(i, c)| {
            Some((
                lower.get(..i)?,
                lower.get(i..i + c.len_utf8())?,
                lower.get(i + c.len_utf8()..)?,
            ))
        });
    match found {
        Some((head, letter, tail)) if !head.chars().any(|c| c.is_ascii_digit()) => {
            format!("{head}{}{tail}", letter.to_uppercase())
        }
        _ => lower,
    }
}

fn initials(name: &str) -> String {
    // The first letter of each of the first two words that has one:
    // "(Kunal) Ugale" is KU, not "(U".
    name.split_whitespace()
        .filter_map(|p| p.chars().find(|c| c.is_alphabetic()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

#[cfg(test)]
mod tests;
