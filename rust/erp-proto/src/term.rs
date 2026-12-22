//! Term identity and archive-not-delete rollover (RED-TEAM-2 P0-5).
//!
//! A semester label alone is not an identity: MasterSoft may reuse
//! "Sem 5" across sessions (repeat year, backlog), and a cache keyed by
//! semester only would overwrite the previous term's archive in place.
//! [`TermKey`] is therefore the pair *(session label, semester label)*,
//! both verbatim ERP text — opaque, never parsed into numbers, because
//! MITAOE label shapes are only single-sample verified.
//!
//! Rollover semantics are archive-not-delete: when a new term becomes
//! current, the old term's record (and its cache directory) is marked
//! archived and kept. There is deliberately no delete/remove operation
//! in this module; graduation and account switch are host-level wipes
//! with their own confirmation, never a side effect of sync. Cached
//! data must also never require a fresh login to read (graduated
//! students keep their archive).
//!
//! Ordering is never assumed: nothing here treats the first item of an
//! ERP list as the newest. The caller passes the explicitly discovered
//! current term to [`plan_rollover`]/[`apply_rollover`].

use serde::{Deserialize, Serialize};

use crate::auth::FailureKind;

/// A term's identity: session label + semester label, verbatim.
/// Construct via [`TermKey::new`] (validates); fields are private so a
/// key cannot be assembled from unvalidated or half-empty labels.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "TermKeyWire")]
pub struct TermKey {
    session: String,
    semester: String,
}

/// Wire shape for [`TermKey`]: deserialisation goes through
/// [`TermKey::new`], so a corrupt/hand-edited cache cannot smuggle in an
/// empty or control-character label the constructor would refuse.
#[derive(Deserialize)]
struct TermKeyWire {
    session: String,
    semester: String,
}

impl TryFrom<TermKeyWire> for TermKey {
    type Error = TermKeyError;

    fn try_from(wire: TermKeyWire) -> Result<Self, Self::Error> {
        TermKey::new(wire.session, wire.semester)
    }
}

/// Why a [`TermKey`] could not be built. Empty labels are a discovery
/// failure to surface, never a key to file cache under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TermKeyError {
    #[error("session label is empty")]
    EmptySession,
    #[error("semester label is empty")]
    EmptySemester,
    #[error("term label contains control characters")]
    ControlCharacter,
    #[error("term label is too long")]
    TooLong,
}

/// Longest accepted session/semester label. Real labels are a handful of
/// characters; an unbounded label becomes an unbounded cache path
/// segment (percent-escaping triples it), so refuse it at construction.
pub const MAX_TERM_LABEL_CHARS: usize = 128;

impl TermKey {
    /// Builds a key from verbatim ERP labels. Surrounding whitespace is
    /// trimmed (menu text artefact); interior text and case are kept
    /// exactly, so "Sem 5" and "SEM 5" remain distinct until recon
    /// proves the ERP treats them as one.
    pub fn new(
        session: impl Into<String>,
        semester: impl Into<String>,
    ) -> Result<Self, TermKeyError> {
        let session = session.into();
        let semester = semester.into();
        let session = session.trim();
        let semester = semester.trim();
        if session.is_empty() {
            return Err(TermKeyError::EmptySession);
        }
        if semester.is_empty() {
            return Err(TermKeyError::EmptySemester);
        }
        // Bidi overrides / zero-width format characters are not
        // `is_control`, but a label carrying one can spoof the term
        // it names in the UI while keying a different cache dir.
        let spoofing = |c: char| {
            c.is_control()
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        };
        if session.chars().any(spoofing) || semester.chars().any(spoofing) {
            return Err(TermKeyError::ControlCharacter);
        }
        if session.chars().count() > MAX_TERM_LABEL_CHARS
            || semester.chars().count() > MAX_TERM_LABEL_CHARS
        {
            return Err(TermKeyError::TooLong);
        }
        Ok(Self {
            session: session.to_string(),
            semester: semester.to_string(),
        })
    }

    pub fn session(&self) -> &str {
        &self.session
    }

    pub fn semester(&self) -> &str {
        &self.semester
    }

    /// True when the semester labels match but the sessions differ —
    /// the repeat-year/backlog case a semester-only cache key would
    /// silently merge.
    pub fn same_semester_other_session(&self, other: &TermKey) -> bool {
        self.semester == other.semester && self.session != other.session
    }

    /// Cache directory for this term: `pages/<session>/<semester>/`
    /// with each label escaped to one safe path segment. Two terms
    /// never share a directory; rollover writes the new term beside
    /// the archived one, never over it.
    pub fn cache_dir(&self) -> String {
        format!(
            "pages/{}/{}",
            escape_cache_segment(&self.session),
            escape_cache_segment(&self.semester)
        )
    }
}

/// Escapes one label into a single safe cache path segment:
/// `[A-Za-z0-9_-]` pass through, every other byte is percent-encoded
/// (UTF-8 aware). A dot passes only between two non-dot bytes, so
/// `.`, `..`, `../x`, `a..b` and a trailing dot can never form a
/// traversal (or Windows-trimmed) segment — encoding just the whole
/// label "." / ".." would leave `../2026-27` carrying a literal `..`.
/// Also used for popup argument segments (course codes) in `pagespec`
/// cache paths.
pub fn escape_cache_segment(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    for (index, &byte) in bytes.iter().enumerate() {
        let interior_dot = byte == b'.'
            && index > 0
            && bytes.get(index - 1) != Some(&b'.')
            && index + 1 < bytes.len()
            && bytes.get(index + 1) != Some(&b'.');
        let safe = byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_' || interior_dot;
        if safe {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    if out.is_empty() {
        // Callers validate non-empty labels; an empty segment must
        // still never collapse two path levels into one, and must not
        // collide with an escaped real label (`"\0"` escapes to
        // `"%00"`). A bare `%` is unreachable from any non-empty input:
        // a literal `%` byte escapes to `%25`.
        out.push('%');
    }
    // Windows device names stay devices with any extension, and a
    // segment that is exactly one would not be a plain directory if a
    // cache ever lands on a Windows filesystem. Encode the first byte.
    let stem = out.split('.').next().unwrap_or_default();
    if matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
    ) || (stem.len() == 4
        && stem
            .get(..3)
            .is_some_and(|p| p.eq_ignore_ascii_case("COM") || p.eq_ignore_ascii_case("LPT"))
        && stem.as_bytes().get(3).is_some_and(u8::is_ascii_digit))
    {
        let first = out.as_bytes().first().copied().unwrap_or_default();
        out = format!("%{first:02X}{}", out.get(1..).unwrap_or_default());
    }
    out
}

/// Whether a term is the live one or kept history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TermDisposition {
    Active,
    Archived { archived_at_unix: u64 },
}

/// One known term and its disposition. Records are only ever added,
/// archived, or reactivated — see module docs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermRecord {
    pub key: TermKey,
    pub disposition: TermDisposition,
}

impl TermRecord {
    pub fn active(key: TermKey) -> Self {
        Self {
            key,
            disposition: TermDisposition::Active,
        }
    }

    pub fn is_active(&self) -> bool {
        self.disposition == TermDisposition::Active
    }

    /// Archives the term, keeping its cache. Idempotent: re-archiving
    /// keeps the first stamp (when it stopped being current).
    pub fn archive(&mut self, now_unix: u64) {
        if self.is_active() {
            self.disposition = TermDisposition::Archived {
                archived_at_unix: now_unix,
            };
        }
    }

    /// Makes an archived term current again (the student returns to a
    /// term — backlog/repeat). Its cache is still there; nothing was
    /// deleted while it was archived.
    pub fn reactivate(&mut self) {
        self.disposition = TermDisposition::Active;
    }
}

/// What a rollover to a newly discovered current term will do, computed
/// before anything is written so the host can log/confirm it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RolloverPlan {
    /// The term that becomes (or stays) current.
    pub activate: TermKey,
    /// Currently-active terms that will be archived — kept, not deleted.
    pub archive: Vec<TermKey>,
    /// True when `activate` was previously archived and is returning.
    pub reactivated_from_archive: bool,
    /// True when `activate` is already the sole active term: no writes.
    pub unchanged: bool,
}

/// Plans rollover to `discovered` (the explicitly discovered current
/// term — never "first item of a list"). Pure; pair with
/// [`apply_rollover`] to mutate records.
pub fn plan_rollover(existing: &[TermRecord], discovered: &TermKey) -> RolloverPlan {
    // Duplicate records for one term are cache corruption: plan over the
    // distinct keys, and never call a duplicated list "unchanged".
    let mut archive: Vec<TermKey> = Vec::new();
    for record in existing {
        if record.is_active() && &record.key != discovered && !archive.contains(&record.key) {
            archive.push(record.key.clone());
        }
    }
    let has_duplicates = existing.iter().enumerate().any(|(index, record)| {
        existing
            .iter()
            .take(index)
            .any(|earlier| earlier.key == record.key)
    });
    let discovered_record = existing.iter().find(|record| &record.key == discovered);
    // Duplicate records (corruption): an archived copy beside an
    // active copy is not a return from archive — Active wins in
    // `apply_rollover`'s merge, and the plan must say so.
    let reactivated_from_archive = existing
        .iter()
        .any(|record| &record.key == discovered && !record.is_active())
        && !existing
            .iter()
            .any(|record| &record.key == discovered && record.is_active());
    let unchanged = !has_duplicates
        && archive.is_empty()
        && matches!(discovered_record, Some(record) if record.is_active());
    RolloverPlan {
        activate: discovered.clone(),
        archive,
        reactivated_from_archive,
        unchanged,
    }
}

/// Applies rollover to the record list and returns the plan that was
/// executed. Records are archived/reactivated/inserted only; the list
/// never shrinks.
pub fn apply_rollover(
    existing: &mut Vec<TermRecord>,
    discovered: &TermKey,
    now_unix: u64,
) -> RolloverPlan {
    let plan = plan_rollover(existing, discovered);
    // Merge duplicate records for the same term (corruption, not history):
    // keep the first, with Active winning so no live term is lost.
    let mut index = 0;
    while index < existing.len() {
        let duplicate_of = existing.get(index).and_then(|record| {
            existing
                .iter()
                .take(index)
                .position(|earlier| earlier.key == record.key)
                .map(|first| (first, record.is_active()))
        });
        if let Some((first, was_active)) = duplicate_of {
            if was_active && let Some(first_record) = existing.get_mut(first) {
                first_record.reactivate();
            }
            existing.remove(index);
        } else {
            index += 1;
        }
    }
    for record in existing.iter_mut() {
        if record.key == *discovered {
            record.reactivate();
        } else if record.is_active() {
            record.archive(now_unix);
        }
    }
    if !existing.iter().any(|record| &record.key == discovered) {
        existing.push(TermRecord::active(discovered.clone()));
    }
    plan
}

/// Terminal states of semester/term selection. There is deliberately
/// no `Loading` variant: an empty discovery result is a state with
/// exits (sign out, open ERP, retry discovery), never an infinite
/// spinner (RED-TEAM-2 P0-5 choose-semester dead-end).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermSelection {
    /// Exactly one term discovered; proceed with it.
    Ready(TermKey),
    /// Several terms; the student chooses. Order is the ERP's order,
    /// preserved verbatim — newest-first is not assumed.
    ChooseFrom(Vec<TermKey>),
    /// Authenticated but no term provisioned (first-year before
    /// provisioning, between sessions, graduated). UI must offer
    /// sign-out / open-ERP escapes, not a disabled Continue.
    NoTermsProvisioned,
    /// Discovery itself failed; the kind picks the copy/exit.
    DiscoveryFailed(FailureKind),
}

/// Classifies a term-discovery outcome. A failure wins over any stale
/// list; empty-without-failure is [`TermSelection::NoTermsProvisioned`],
/// a terminal state, not "still loading".
pub fn term_selection(discovered: &[TermKey], failure: Option<FailureKind>) -> TermSelection {
    if let Some(kind) = failure {
        return TermSelection::DiscoveryFailed(kind);
    }
    // The same term listed twice is one term, not a choice.
    let mut distinct: Vec<TermKey> = Vec::new();
    for key in discovered {
        if !distinct.contains(key) {
            distinct.push(key.clone());
        }
    }
    match distinct.as_slice() {
        [] => TermSelection::NoTermsProvisioned,
        [only] => TermSelection::Ready(only.clone()),
        many => TermSelection::ChooseFrom(many.to_vec()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(session: &str, semester: &str) -> TermKey {
        TermKey::new(session, semester).expect("valid labels")
    }

    #[test]
    fn term_key_requires_both_labels() {
        assert_eq!(TermKey::new("", "Sem 5"), Err(TermKeyError::EmptySession));
        assert_eq!(
            TermKey::new("2026-27", "  "),
            Err(TermKeyError::EmptySemester)
        );
        assert_eq!(
            TermKey::new("2026-27", "Sem\n5"),
            Err(TermKeyError::ControlCharacter)
        );
        assert_eq!(
            TermKey::new("2026-27", "Sem\u{202e}5"),
            Err(TermKeyError::ControlCharacter)
        );
        let trimmed = key(" 2026-27 ", " Sem 5 ");
        assert_eq!(trimmed.session(), "2026-27");
        assert_eq!(trimmed.semester(), "Sem 5");
    }

    #[test]
    fn same_semester_different_session_is_a_different_term() {
        let first = key("2026-27", "Sem 5");
        let repeat = key("2027-28", "Sem 5");
        assert_ne!(first, repeat);
        assert!(first.same_semester_other_session(&repeat));
        assert!(!first.same_semester_other_session(&first.clone()));
        assert_ne!(first.cache_dir(), repeat.cache_dir());
        assert_eq!(first.cache_dir(), "pages/2026-27/Sem%205");
        assert_eq!(repeat.cache_dir(), "pages/2027-28/Sem%205");
    }

    #[test]
    fn cache_segments_cannot_traverse() {
        assert_eq!(escape_cache_segment(".."), "%2E%2E");
        assert_eq!(escape_cache_segment("."), "%2E");
        assert_eq!(escape_cache_segment("a/b"), "a%2Fb");
        assert_eq!(escape_cache_segment("a\\b"), "a%5Cb");
        assert_eq!(escape_cache_segment("Sem 5"), "Sem%205");
        assert_eq!(escape_cache_segment("2026-27"), "2026-27");
        assert_eq!(escape_cache_segment(""), "%");
        // ...and never collides with an escaped NUL label.
        assert_eq!(escape_cache_segment("\0"), "%00");
        // Windows device names are not plain segments.
        assert_eq!(escape_cache_segment("CON"), "%43ON");
        assert_eq!(escape_cache_segment("com1.txt"), "%63om1.txt");
        assert_eq!(escape_cache_segment("console"), "console");
        // Non-ASCII labels percent-encode per UTF-8 byte, reversibly.
        assert_eq!(escape_cache_segment("सेम"), "%E0%A4%B8%E0%A5%87%E0%A4%AE");
        let hostile = key("../2026-27", "../../etc");
        assert!(!hostile.cache_dir().contains(".."));
        assert_eq!(hostile.cache_dir().matches('/').count(), 2);
    }

    #[test]
    fn term_key_deserialize_validates_and_duplicates_merge() {
        let bad: Result<TermKey, _> = serde_json::from_str(r#"{"session":"","semester":"Sem 5"}"#);
        assert!(bad.is_err());
        let bad: Result<TermKey, _> =
            serde_json::from_str(r#"{"session":"2026-27","semester":"Sem\n5"}"#);
        assert!(bad.is_err());
        let sem5 = key("2026-27", "Sem 5");
        assert_eq!(
            term_selection(&[sem5.clone(), sem5.clone()], None),
            TermSelection::Ready(sem5.clone())
        );
        let mut records = vec![
            TermRecord::active(sem5.clone()),
            TermRecord::active(sem5.clone()),
        ];
        assert!(!plan_rollover(&records, &sem5).unchanged);
        apply_rollover(&mut records, &sem5, 1_000);
        assert_eq!(records.len(), 1);
        assert!(records[0].is_active());
    }

    #[test]
    fn rollover_archives_never_deletes() {
        let sem5 = key("2026-27", "Sem 5");
        let sem6 = key("2026-27", "Sem 6");
        let mut records = vec![TermRecord::active(sem5.clone())];

        let plan = apply_rollover(&mut records, &sem6, 1_000);
        assert_eq!(plan.activate, sem6);
        assert_eq!(plan.archive, vec![sem5.clone()]);
        assert!(!plan.unchanged);
        assert!(!plan.reactivated_from_archive);
        assert_eq!(records.len(), 2, "old term kept, not deleted");
        assert_eq!(
            records[0].disposition,
            TermDisposition::Archived {
                archived_at_unix: 1_000
            }
        );
        assert!(records[1].is_active());

        // Rolling to the already-current term writes nothing.
        let plan = apply_rollover(&mut records, &sem6, 2_000);
        assert!(plan.unchanged);
        assert!(plan.archive.is_empty());
        assert_eq!(records.len(), 2);
        assert_eq!(
            records[0].disposition,
            TermDisposition::Archived {
                archived_at_unix: 1_000
            },
            "archive stamp is the first one, not refreshed"
        );
    }

    #[test]
    fn returning_to_an_archived_term_reactivates_it() {
        // Backlog/repeat: Sem 5 again next session is a new key, but
        // returning to the exact archived term reactivates its cache.
        let sem5 = key("2026-27", "Sem 5");
        let sem6 = key("2026-27", "Sem 6");
        let mut records = vec![TermRecord::active(sem5.clone())];
        apply_rollover(&mut records, &sem6, 1_000);
        let plan = apply_rollover(&mut records, &sem5, 2_000);
        assert!(plan.reactivated_from_archive);
        assert_eq!(plan.archive, vec![sem6]);
        assert_eq!(records.len(), 2);
        assert!(records[0].is_active());
        assert!(!records[1].is_active());
    }

    #[test]
    fn first_sync_and_multiple_active_terms() {
        let sem5 = key("2026-27", "Sem 5");
        let mut records: Vec<TermRecord> = Vec::new();
        let plan = apply_rollover(&mut records, &sem5, 1_000);
        assert!(plan.archive.is_empty());
        assert!(!plan.unchanged);
        assert_eq!(records, vec![TermRecord::active(sem5.clone())]);

        // Corrupt/legacy state with two actives: rollover archives the
        // other one instead of picking by list position.
        let sem6 = key("2026-27", "Sem 6");
        records.push(TermRecord::active(sem6.clone()));
        let plan = plan_rollover(&records, &sem6);
        assert_eq!(plan.archive, vec![sem5]);
        assert!(!plan.unchanged);
    }

    #[test]
    fn term_selection_empty_is_terminal_not_loading() {
        assert_eq!(term_selection(&[], None), TermSelection::NoTermsProvisioned);
        assert_eq!(
            term_selection(&[], Some(FailureKind::Network)),
            TermSelection::DiscoveryFailed(FailureKind::Network)
        );
        let sem5 = key("2026-27", "Sem 5");
        let sem6 = key("2026-27", "Sem 6");
        assert_eq!(
            term_selection(std::slice::from_ref(&sem5), None),
            TermSelection::Ready(sem5.clone())
        );
        // Order preserved as discovered; no newest-first assumption.
        assert_eq!(
            term_selection(&[sem5.clone(), sem6.clone()], None),
            TermSelection::ChooseFrom(vec![sem5, sem6])
        );
        // Failure wins over a stale non-empty list.
        assert_eq!(
            term_selection(
                &[key("2026-27", "Sem 5")],
                Some(FailureKind::SessionExpired)
            ),
            TermSelection::DiscoveryFailed(FailureKind::SessionExpired)
        );
    }

    #[test]
    fn term_records_round_trip_through_json() {
        let mut record = TermRecord::active(key("2026-27", "Sem 5"));
        record.archive(1_234);
        let json = serde_json::to_string(&record).expect("serializes");
        let back: TermRecord = serde_json::from_str(&json).expect("deserializes");
        assert_eq!(back, record);
    }
}
