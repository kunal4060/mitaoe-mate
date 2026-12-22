//! Contacts hub — student support directory (PLAN.md P7).
//!
//! Only **published** contacts are listed. There is no public faculty
//! directory (verified absence, second pass 21 Dec 2026), so this module
//! has no faculty/cabin shape to invent one with. Two link guards are
//! encoded as warnings the UI must surface: no MITAOE YourDost URL was
//! found, so a YourDost link is never guessed (a feed carrying one is
//! flagged, not trusted); the library OPAC is IP-only HTTP, so an
//! `http://` link is flagged insecure and must never be embedded
//! (PLAN.md P11).
//!
//! Line format (see [`crate::common`]): headers `Source:`,
//! `Published:`, then rows
//! `name | kind | email | phone | url | note` (all but name/kind
//! optional; kinds: `college-office`, `department`, `student-support`,
//! `scholarships`, `learning-platform`, anything else kept verbatim).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, bounded_name, check_row_width, duplicate_key, duplicate_url_key,
    is_safe_https_url, opt_cell, require_cell, source_stamp, split_feed,
};
use crate::error::{PublicError, PublicResult};

pub const FEED: &str = "contacts";

/// What a published contact is for. Deliberately no `Faculty` variant:
/// no public faculty directory exists to populate one from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ContactKind {
    CollegeOffice,
    Department,
    StudentSupport,
    Scholarships,
    LearningPlatform,
    Other(String),
}

impl ContactKind {
    pub fn parse(raw: &str) -> Self {
        // Hyphen/space and whitespace-run shapes of one label
        // compare equal, as the calendar/exam kind parsers already
        // read them: `student  support` (extraction double-spacing)
        // was an `Other` kind `by_kind(StudentSupport)` never found.
        let normalised = raw
            .trim()
            .to_ascii_lowercase()
            .replace('-', " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        match normalised.as_str() {
            "college office" | "office" => ContactKind::CollegeOffice,
            "department" => ContactKind::Department,
            "student support" | "support" => ContactKind::StudentSupport,
            "scholarships" | "scholarship" => ContactKind::Scholarships,
            "learning platform" | "moodle" => ContactKind::LearningPlatform,
            _ => ContactKind::Other(raw.trim().to_string()),
        }
    }

    pub fn label(&self) -> &str {
        match self {
            ContactKind::CollegeOffice => "College office",
            ContactKind::Department => "Department",
            ContactKind::StudentSupport => "Student support",
            ContactKind::Scholarships => "Scholarships",
            ContactKind::LearningPlatform => "Learning platform",
            ContactKind::Other(label) => label,
        }
    }
}

/// One published contact, exactly as published. Every channel is
/// optional because a published row may carry only some of them —
/// missing channels stay missing, never filled in from elsewhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SupportContact {
    pub name: String,
    pub kind: ContactKind,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub url: Option<String>,
    pub note: Option<String>,
}

impl SupportContact {
    /// Guard warnings for this contact's link, if any. The UI shows
    /// these instead of silently linking out (PLAN.md P7/P11).
    pub fn link_warnings(&self) -> Vec<String> {
        let mut warnings = Vec::new();
        if let Some(url) = &self.url {
            let lower = url.to_ascii_lowercase();
            if mentions_yourdost(url) {
                warnings.push(format!(
                    "{}: no published MITAOE YourDost URL is known — do not link a guessed URL",
                    bounded_name(&self.name)
                ));
            }
            // The parser refuses refused schemes, but a deserialised
            // or hand-built contact never passed it: warnings must
            // apply the same allowlist, or a credential-bearing
            // `http://user:pw@host` got only the mild "link out with
            // a warning" note and a `mailto:` with a query payload
            // got no warning at all.
            if lower.starts_with("http://") && is_allowed_contact_url(url) {
                warnings.push(format!(
                    "{}: insecure http:// link — link out with a warning, never embed",
                    bounded_name(&self.name)
                ));
            } else if !is_allowed_contact_url(url) {
                warnings.push(format!(
                    "{}: link is not a safe https URL — do not open it",
                    bounded_name(&self.name)
                ));
            }
        }
        warnings
    }
}

/// A parsed contacts hub feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactsHub {
    pub source: SourceStamp,
    pub contacts: Vec<SupportContact>,
    pub fetched_at_unix: u64,
}

impl ContactsHub {
    pub fn by_kind(&self, kind: &ContactKind) -> Vec<&SupportContact> {
        self.contacts.iter().filter(|c| &c.kind == kind).collect()
    }

    /// Case-insensitive substring search over name/kind/note.
    pub fn search(&self, query: &str) -> Vec<&SupportContact> {
        // A search needle longer than any printed name/note prefix a
        // user would type matches nothing; don't lower-case megabytes
        // of pasted text and scan every contact with it.
        if query.trim().len() > 256 {
            return Vec::new();
        }
        // Unicode lower-casing: an ASCII-only needle never matched
        // a non-ASCII name printed in another case (`CAFÉ`).
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return self.contacts.iter().collect();
        }
        self.contacts
            .iter()
            .filter(|c| {
                c.name.to_lowercase().contains(&needle)
                    || c.kind.label().to_lowercase().contains(&needle)
                    || c.note
                        .as_deref()
                        .is_some_and(|n| n.to_lowercase().contains(&needle))
            })
            .collect()
    }

    /// Every link-guard warning in the hub (YourDost guess, insecure
    /// http). Empty is the healthy state.
    pub fn warnings(&self) -> Vec<String> {
        self.contacts
            .iter()
            .flat_map(|c| c.link_warnings())
            .collect()
    }
}

/// Parses a contacts feed. A contact with no channel at all (no email,
/// phone or URL) is a layout failure — a directory row nobody can reach
/// is worse than no row.
pub fn parse_contacts(text: &str, fetched_at_unix: u64) -> PublicResult<ContactsHub> {
    let (headers, rows) = split_feed(FEED, text)?;
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no contact rows found"));
    }
    let mut contacts = Vec::new();
    // (name, kind, email, phone, url, note).
    type ContactKey = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
    );
    let mut seen_contacts: HashSet<ContactKey> = HashSet::new();
    for row in &rows {
        check_row_width(FEED, row, 6)?;
        let contact = SupportContact {
            name: require_cell(FEED, row, 0, "name")?.to_string(),
            kind: ContactKind::parse(require_cell(FEED, row, 1, "kind")?),
            email: opt_cell(row, 2),
            phone: opt_cell(row, 3),
            url: opt_cell(row, 4),
            note: opt_cell(row, 5),
        };
        if contact.email.is_none() && contact.phone.is_none() && contact.url.is_none() {
            return Err(PublicError::validation(
                FEED,
                format!(
                    "contact {:?} publishes no email, phone or URL",
                    bounded_name(&contact.name)
                ),
            ));
        }
        if let Some(url) = &contact.url
            && !is_allowed_contact_url(url)
        {
            // Allowlist, not blocklist: tab/control-smuggled schemes
            // (`java\tscript:`), unknown schemes and credential URLs
            // are refused, while the documented http-OPAC case stays
            // a warning (see `link_warnings`), not a parse failure.
            return Err(PublicError::validation(
                FEED,
                format!(
                    "contact {:?} URL uses a refused scheme",
                    bounded_name(&contact.name)
                ),
            ));
        }
        if let Some(phone) = &contact.phone
            && !is_plausible_phone(phone)
        {
            return Err(PublicError::layout(
                FEED,
                format!(
                    "contact {:?} phone is not a phone number",
                    bounded_name(&contact.name)
                ),
            ));
        }
        if let Some(email) = &contact.email
            && !is_plausible_email(email)
        {
            return Err(PublicError::layout(
                FEED,
                format!(
                    "contact {:?} email is not an email: {:?}",
                    bounded_name(&contact.name),
                    bounded_name(email)
                ),
            ));
        }
        // The same directory row printed twice is extraction drift:
        // it renders (and searches) twice. The same name with a
        // different channel/kind is a different row and stays. The
        // phone keys on its digits: `+91 00000 00001` and
        // `+91-00000-00001` are one channel printed two ways, and
        // an exact-text key let both copies through.
        if !seen_contacts.insert((
            duplicate_key(&contact.name),
            // Canonical kind key: `Other("Student Support")` in
            // another case/spacing is the same kind.
            duplicate_key(contact.kind.label()),
            contact.email.as_deref().map(str::to_ascii_lowercase),
            contact.phone.as_deref().map(|phone| {
                // Digits only, international prefix normalised:
                // `+91 …`, `91 …` and `0091 …` are one channel;
                // keeping the `+` let the same row through twice.
                let digits: String = phone.chars().filter(char::is_ascii_digit).collect();
                digits
                    .strip_prefix("00")
                    .map(str::to_string)
                    .unwrap_or(digits)
            }),
            contact.url.as_deref().map(duplicate_url_key),
            contact.note.as_deref().map(duplicate_key),
        )) {
            return Err(PublicError::validation(
                FEED,
                format!("duplicate contact row: {:?}", bounded_name(&contact.name)),
            ));
        }
        contacts.push(contact);
    }
    Ok(ContactsHub {
        source,
        contacts,
        fetched_at_unix,
    })
}

/// One `@`, plain local part, dotted domain of plain labels. No
/// `%` in the local part: a percent-encoded `@`/`?` there is how
/// a second destination or a mail header gets smuggled past a
/// client that decodes before it splits (Kotlin's
/// `isSafeContactUrl` refuses it for the same reason), and the
/// usual length bounds apply so a feed cannot store a kilobyte
/// "address" as a reachable channel.
fn is_plausible_email(email: &str) -> bool {
    if email.len() > 254 || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    (1..=64).contains(&local.len())
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '+'))
        && domain.len() <= 253
        && domain.contains('.')
        && domain.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        && domain.rsplit('.').next().is_some_and(|tld| {
            // A real TLD is at least two letters (punycode
            // `xn--…` starts with letters and may carry digits):
            // `a@example.c` and `a@example.123abc` are not
            // reachable published channels.
            tld.len() >= 2
                && tld.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
                && tld
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
                && !tld.chars().all(|c| c.is_ascii_digit())
        })
}

/// True when a URL names YourDost in any print shape: percent-encoded
/// (`%79ourdost`), separated (`your-dost`, `your.dost`) or plain. A
/// raw substring check let the encoded/separated shapes through
/// unwarned, and the UI would link a guessed URL the guard exists
/// to flag. Decoding is bounded (three passes, printable ASCII
/// only) and the compare squashes separators, mirroring the
/// payment-URL guard in `common`.
fn mentions_yourdost(url: &str) -> bool {
    fn percent_decoded(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = String::with_capacity(text.len());
        let mut i = 0;
        while i < bytes.len() {
            let hex = match (bytes.get(i), bytes.get(i + 1), bytes.get(i + 2)) {
                (Some(b'%'), Some(&hi), Some(&lo)) => {
                    let digit = |byte: u8| (byte as char).to_digit(16);
                    match (digit(hi), digit(lo)) {
                        (Some(hi), Some(lo)) => u8::try_from(hi * 16 + lo).ok(),
                        _ => None,
                    }
                }
                _ => None,
            }
            .filter(|byte| (0x20..=0x7e).contains(byte));
            match hex {
                Some(byte) => {
                    out.push(byte as char);
                    i += 3;
                }
                None => {
                    let ch = text
                        .get(i..)
                        .and_then(|rest| rest.chars().next())
                        .unwrap_or_default();
                    out.push(ch);
                    i += ch.len_utf8().max(1);
                }
            }
        }
        out
    }
    let mut decoded = url.to_string();
    for _ in 0..3 {
        let next = percent_decoded(&decoded);
        if next == decoded {
            break;
        }
        decoded = next;
    }
    let squashed: String = decoded
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    squashed.contains("yourdost")
}

/// Contact links may be https, the documented insecure-http OPAC
/// (warning, never embed), or a plain `mailto:`/`tel:` with no query
/// payload. Everything else — unknown/dangerous schemes, embedded
/// credentials, whitespace/control smuggling — is refused.
fn is_allowed_contact_url(url: &str) -> bool {
    if url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return false;
    }
    let lower = url.to_ascii_lowercase();
    if is_safe_https_url(url) {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("http://") {
        // Reuse the https shape check on the authority.
        return is_safe_https_url(&format!("https://{rest}"));
    }
    if let Some(address) = url.get(7..).filter(|_| lower.starts_with("mailto:")) {
        return is_plausible_email(address);
    }
    if let Some(number) = url.get(4..).filter(|_| lower.starts_with("tel:")) {
        return is_plausible_phone(number);
    }
    false
}

/// Digits with spaces, `-`, parentheses and one optional leading
/// `+`; 7–15 digits (ITU E.164 bounds). Letters make it not a phone
/// number — and so do a `+` between digits (`91+00000`), unbalanced
/// parentheses, or separator-only edges (`---1234567---`), which a
/// character allowlist alone waved through as a reachable channel.
fn is_plausible_phone(phone: &str) -> bool {
    // Length bound like the email guard's: 7 digits spread over
    // thousands of separators is not a printed phone number, and
    // a corrupt copy is not capped by the parser's cell limit.
    if phone.len() > 32 {
        return false;
    }
    let digits = phone.chars().filter(char::is_ascii_digit).count();
    if !(7..=15).contains(&digits) {
        return false;
    }
    let body = phone.strip_prefix('+').unwrap_or(phone);
    if body.is_empty()
        || body.contains('+')
        || !body
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | ' ' | '(' | ')'))
        || !body
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '(')
        || !body
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_digit() || c == ')')
    {
        return false;
    }
    let mut depth = 0i32;
    for c in body.chars() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encoded_or_separated_yourdost_url_is_still_flagged() {
        // A raw `contains("yourdost")` missed the percent-encoded
        // and separated print shapes, so a guessed YourDost link
        // reached the UI with no warning at all.
        for url in [
            "https://example.invalid/yourdost",
            "https://example.invalid/%79ourdost",
            "https://example.invalid/your-dost",
            "https://your.dost.example.invalid/",
        ] {
            let contact = SupportContact {
                name: "Mock Counselling".to_string(),
                kind: ContactKind::StudentSupport,
                email: None,
                phone: None,
                url: Some(url.to_string()),
                note: None,
            };
            assert!(
                contact
                    .link_warnings()
                    .iter()
                    .any(|warning| warning.contains("YourDost")),
                "{url}"
            );
        }
    }

    #[test]
    fn kind_spacing_url_case_and_channel_shapes_are_read_honestly() {
        assert_eq!(
            ContactKind::parse("student  support"),
            ContactKind::StudentSupport
        );
        assert_eq!(
            ContactKind::parse("College - Office"),
            ContactKind::CollegeOffice
        );
        // Host case / default port do not duplicate a contact row.
        let duplicate = parse_contacts(
            "Source: Mock [MOCK]\nPublished: 2099-07-01\n\
             Mock Office | college-office | | | https://EXAMPLE.invalid:443/office |\n\
             Mock Office | college-office | | | https://example.invalid/office |\n",
            0,
        );
        assert!(duplicate.is_err(), "url-case duplicate refused");
        // Channel shapes: separator-stuffed phone, one-letter and
        // digit-led TLDs are not reachable published channels.
        assert!(!is_plausible_phone(&format!("1{}234567", "-".repeat(100))));
        assert!(!is_plausible_email("mock@example.c"));
        assert!(!is_plausible_email("mock@example.123abc"));
        assert!(is_plausible_email("mock@example.invalid"));
        // A corrupt name must not inject lines into a warning.
        let contact = SupportContact {
            name: "Mock\n\u{202e}evil".to_string(),
            kind: ContactKind::StudentSupport,
            email: None,
            phone: None,
            url: Some("javascript:alert(1)".to_string()),
            note: None,
        };
        let warnings = contact.link_warnings();
        assert!(
            warnings
                .iter()
                .all(|w| !w.contains('\n') && !w.contains('\u{202e}')),
            "{warnings:?}"
        );
    }

    #[test]
    fn phone_print_shape_does_not_duplicate_a_contact() {
        let duplicate = parse_contacts(
            "Source: Mock [MOCK]\nPublished: 2099-07-01\n\
             Mock Office | college-office | | +91 00000 00001 | |\n\
             Mock Office | college-office | | +91-00000-00001 | |\n",
            0,
        );
        assert!(duplicate.is_err(), "phone-format duplicate refused");
        // `+91` / `0091` / bare country code are one channel.
        let duplicate = parse_contacts(
            "Source: Mock [MOCK]\nPublished: 2099-07-01\n\
             Mock Office | college-office | | +91 00000 00001 | |\n\
             Mock Office | college-office | | 0091 00000 00001 | |\n",
            0,
        );
        assert!(duplicate.is_err(), "country-prefix duplicate refused");
    }
}
