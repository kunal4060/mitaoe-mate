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

use serde::{Deserialize, Serialize};

use crate::common::{
    SourceStamp, is_safe_https_url, opt_cell, require_cell, source_stamp, split_feed,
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
            if lower.starts_with("http://") {
                warnings.push(format!(
                    "{}: insecure http:// link — link out with a warning, never embed",
                    self.name
                ));
            } else if !is_safe_https_url(url)
                && !lower.starts_with("mailto:")
                && !lower.starts_with("tel:")
            {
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
    let (headers, rows) = split_feed(text);
    let source = source_stamp(FEED, &headers, fetched_at_unix, false)?;
    if rows.is_empty() {
        return Err(PublicError::layout(FEED, "no contact rows found"));
    }
    let mut contacts = Vec::new();
    for row in &rows {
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
        if let Some(url) = &contact.url {
            let lower = url.to_ascii_lowercase();
            if ["javascript:", "data:", "file:", "vbscript:"]
                .iter()
                .any(|scheme| lower.starts_with(scheme))
            {
                return Err(PublicError::validation(
                    FEED,
                    format!("contact {:?} URL uses a refused scheme", contact.name),
                ));
            }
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
        contacts.push(contact);
    }
    Ok(ContactsHub {
        source,
        contacts,
        fetched_at_unix,
    })
}

/// One `@`, non-empty local part, dotted domain, no whitespace.
fn is_plausible_email(email: &str) -> bool {
    if email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain.contains('.')
        && !domain.starts_with(['.', '-'])
        && !domain.ends_with(['.', '-'])
        && domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}
