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
    SourceStamp, check_row_width, is_safe_https_url, opt_cell, require_cell, source_stamp,
    split_feed,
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
        match raw.trim().to_ascii_lowercase().as_str() {
            "college-office" | "college office" | "office" => ContactKind::CollegeOffice,
            "department" => ContactKind::Department,
            "student-support" | "student support" | "support" => ContactKind::StudentSupport,
            "scholarships" | "scholarship" => ContactKind::Scholarships,
            "learning-platform" | "learning platform" | "moodle" => ContactKind::LearningPlatform,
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
            if lower.contains("yourdost") {
                warnings.push(format!(
                    "{}: no published MITAOE YourDost URL is known — do not link a guessed URL",
                    self.name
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
                    self.name
                ));
            } else if !is_allowed_contact_url(url) {
                warnings.push(format!(
                    "{}: link is not a safe https URL — do not open it",
                    self.name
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
        let needle = query.trim().to_ascii_lowercase();
        if needle.is_empty() {
            return self.contacts.iter().collect();
        }
        self.contacts
            .iter()
            .filter(|c| {
                c.name.to_ascii_lowercase().contains(&needle)
                    || c.kind.label().to_ascii_lowercase().contains(&needle)
                    || c.note
                        .as_deref()
                        .is_some_and(|n| n.to_ascii_lowercase().contains(&needle))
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
        ContactKind,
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
                    contact.name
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
                format!("contact {:?} URL uses a refused scheme", contact.name),
            ));
        }
        if let Some(phone) = &contact.phone
            && !is_plausible_phone(phone)
        {
            return Err(PublicError::layout(
                FEED,
                format!("contact {:?} phone is not a phone number", contact.name),
            ));
        }
        if let Some(email) = &contact.email
            && !is_plausible_email(email)
        {
            return Err(PublicError::layout(
                FEED,
                format!(
                    "contact {:?} email is not an email: {email:?}",
                    contact.name
                ),
            ));
        }
        // The same directory row printed twice is extraction drift:
        // it renders (and searches) twice. The same name with a
        // different channel/kind is a different row and stays.
        if !seen_contacts.insert((
            contact.name.to_ascii_lowercase(),
            contact.kind.clone(),
            contact.email.as_deref().map(str::to_ascii_lowercase),
            contact.phone.clone(),
            contact.url.clone(),
            contact.note.as_deref().map(str::to_ascii_lowercase),
        )) {
            return Err(PublicError::validation(
                FEED,
                format!("duplicate contact row: {:?}", contact.name),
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
        && domain
            .rsplit('.')
            .next()
            .is_some_and(|tld| !tld.chars().all(|c| c.is_ascii_digit()))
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
