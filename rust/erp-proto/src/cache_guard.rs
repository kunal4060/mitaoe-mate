//! Drift-vs-empty cache guard (RED-TEAM-2 P0-6).
//!
//! `is_empty` alone cannot distinguish legitimately-empty (results not
//! published yet) from drift (layout changed, login-page bounce,
//! not-provisioned term). This module is the one place that decides
//! whether a fetch outcome may replace the cache:
//!
//! - A parse failure (drift, session-expired mid-sync, network) never
//!   overwrites an existing cache, empty or not. Stale-but-good beats
//!   blank; the warning kind says why.
//! - An empty parse never overwrites a non-empty cache — even on pages
//!   that are legitimately empty when first fetched. Once results have
//!   been seen, their sudden disappearance is drift until proven
//!   otherwise.
//! - A first-fetch empty parse is stored. On pages expected to have
//!   data it is stored as *suspect* so the UI can say "nothing here
//!   yet — check the term / try again" instead of presenting blank as
//!   truth.
//! - Only a non-empty parse, or a legitimately-empty first fetch,
//!   stores unconditionally.
//!
//! The guard is pure: the host reads the existing cache state, runs the
//! fetch+parse, asks [`decide`]/[`decide_for_spec`], and only then
//! writes (atomically, temp + rename, per docs/ERP-MECHANICS.md §4).

use serde::{Deserialize, Serialize};

use crate::auth::{FailureKind, classify};
use crate::error::ErpError;
use crate::pagespec::PageSpec;
use crate::term::TermKey;

/// Whether an empty first fetch is a normal state for a page.
/// Declared per page in the `pagespec` registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EmptyPolicy {
    /// Empty is a legitimate current state (results/marks/admit-card/
    /// disciplinary were empty at recon; the dashboard timetable
    /// widgets were headers-only at the 22 Dec 2026 real check;
    /// OD/grievance/placement lists can genuinely be empty).
    /// First-fetch empty stores cleanly.
    LegitimatelyEmpty,
    /// The page should carry data for a provisioned student
    /// (attendance, profile, …). First-fetch empty stores
    /// as suspect: possibly unprovisioned, wrong term, or drift that
    /// still matched the layout marker.
    ExpectedNonEmpty,
}

/// What the cache currently holds for a page, as the host observed it
/// before the fetch. `Empty` means a stored payload that itself parses
/// empty (a legitimate-empty state with a freshness stamp).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExistingCache {
    Absent,
    Empty,
    NonEmpty,
}

/// Why an existing cache was kept instead of replaced. The UI warning
/// and the sync log key off this; each reason has distinct copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepReason {
    /// Layout drift: body did not match the known layout.
    Drift,
    /// Parsed empty over a non-empty cache.
    EmptyOverNonEmpty,
    /// Session expired mid-sync; sign-in nudge, cache untouched.
    SessionExpired,
    /// Any other failure kind (network, server, auth, …).
    Failed(FailureKind),
}

/// The guard's verdict for one fetch outcome.
#[derive(Clone, PartialEq, Eq)]
pub enum CacheDecision<T> {
    /// Replace the cache with this payload.
    Store(T),
    /// Store, but flag suspect-empty (first fetch, expected data).
    /// The payload is kept so offline rendering has a stamp; the UI
    /// must not present it as confirmed-empty.
    StoreSuspectEmpty(T),
    /// Keep the existing cache exactly as-is; surface the reason.
    KeepExisting(KeepReason),
    /// No cache exists and the fetch failed: surface the error itself.
    /// Nothing is stored, so a later retry starts clean.
    Reject(ErpError),
}

impl<T> core::fmt::Debug for CacheDecision<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        // Variant (and keep-reason) only: the payload is the student's
        // ERP data (profile/fees/marks) and the rejected error can
        // carry ERP wording — a derived Debug would log both.
        match self {
            CacheDecision::Store(_) => f.write_str("Store(..)"),
            CacheDecision::StoreSuspectEmpty(_) => f.write_str("StoreSuspectEmpty(..)"),
            CacheDecision::KeepExisting(reason) => {
                f.debug_tuple("KeepExisting").field(reason).finish()
            }
            CacheDecision::Reject(_) => f.write_str("Reject(..)"),
        }
    }
}

impl<T> CacheDecision<T> {
    /// True when the host should write the payload to cache.
    pub fn stores(&self) -> bool {
        matches!(
            self,
            CacheDecision::Store(_) | CacheDecision::StoreSuspectEmpty(_)
        )
    }
}

/// Decides one fetch outcome. `is_empty` is the page's empty check
/// (usually `PageSpec::is_empty` via [`decide_for_spec`]).
pub fn decide<T>(
    policy: EmptyPolicy,
    existing: ExistingCache,
    is_empty: impl Fn(&T) -> bool,
    outcome: Result<T, ErpError>,
) -> CacheDecision<T> {
    match outcome {
        Err(error) => {
            if existing == ExistingCache::Absent {
                CacheDecision::Reject(error)
            } else {
                let reason = match classify(&error) {
                    FailureKind::Drift => KeepReason::Drift,
                    FailureKind::SessionExpired => KeepReason::SessionExpired,
                    kind => KeepReason::Failed(kind),
                };
                CacheDecision::KeepExisting(reason)
            }
        }
        Ok(data) => {
            if !is_empty(&data) {
                CacheDecision::Store(data)
            } else if existing == ExistingCache::NonEmpty {
                // The core P0-6 rule, policy-independent: empty never
                // overwrites good data.
                CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty)
            } else {
                match policy {
                    EmptyPolicy::LegitimatelyEmpty => CacheDecision::Store(data),
                    EmptyPolicy::ExpectedNonEmpty => CacheDecision::StoreSuspectEmpty(data),
                }
            }
        }
    }
}

/// [`decide`] with the page's declared policy and empty check.
pub fn decide_for_spec<T>(
    spec: &PageSpec<T>,
    existing: ExistingCache,
    outcome: Result<T, ErpError>,
) -> CacheDecision<T> {
    decide(
        spec.empty_policy,
        existing,
        |data| spec.is_empty(data),
        outcome,
    )
}

/// One sync sweep's identity. Pages fetched in the same sweep share a
/// generation; a partial sync (some pages refreshed, then drift/auth
/// stopped the sweep) leaves mixed generations, which the UI must not
/// present as one coherent "now".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SyncGeneration(pub u64);

impl SyncGeneration {
    pub fn next(self) -> Self {
        SyncGeneration(self.0.saturating_add(1))
    }
}

/// Provenance stamp stored beside each cached payload: which term it
/// belongs to, which sweep fetched it, when, and under which parser
/// schema version. A stamp whose term/schema does not match the
/// current expectation is stale evidence, not current data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageStamp {
    /// Term the payload was fetched for; `None` for global pages.
    pub term: Option<TermKey>,
    pub generation: SyncGeneration,
    pub fetched_at_unix: u64,
    /// `PageSpec::schema_version` at fetch time.
    pub schema_version: u32,
}

impl PageStamp {
    /// True when the payload was parsed by an older/newer parser schema
    /// than the running code expects — refetch before trusting shape.
    pub fn schema_mismatch(&self, current_schema_version: u32) -> bool {
        self.schema_version != current_schema_version
    }
}

/// True when stamps span more than one sync generation (partial sync).
/// Empty/singleton sets are coherent by definition.
pub fn mixed_generation(stamps: &[PageStamp]) -> bool {
    let mut generations = stamps.iter().map(|stamp| stamp.generation);
    match generations.next() {
        None => false,
        Some(first) => generations.any(|generation| generation != first),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drift() -> ErpError {
        ErpError::layout("attendance", "layout changed")
    }

    #[test]
    fn empty_parse_never_overwrites_non_empty_cache() {
        for policy in [
            EmptyPolicy::LegitimatelyEmpty,
            EmptyPolicy::ExpectedNonEmpty,
        ] {
            let decision = decide(
                policy,
                ExistingCache::NonEmpty,
                |v: &Vec<u8>| v.is_empty(),
                Ok(vec![]),
            );
            assert_eq!(
                decision,
                CacheDecision::KeepExisting(KeepReason::EmptyOverNonEmpty),
                "{policy:?}: even legitimately-empty pages keep seen data"
            );
            assert!(!decision.stores());
        }
    }

    #[test]
    fn first_fetch_empty_depends_on_policy() {
        let legit = decide(
            EmptyPolicy::LegitimatelyEmpty,
            ExistingCache::Absent,
            |v: &Vec<u8>| v.is_empty(),
            Ok(vec![]),
        );
        assert_eq!(legit, CacheDecision::Store(vec![]));

        let suspect = decide(
            EmptyPolicy::ExpectedNonEmpty,
            ExistingCache::Absent,
            |v: &Vec<u8>| v.is_empty(),
            Ok(vec![]),
        );
        assert_eq!(suspect, CacheDecision::StoreSuspectEmpty(vec![]));
        assert!(suspect.stores(), "suspect empty still stamps the cache");
    }

    #[test]
    fn non_empty_parse_always_stores() {
        for existing in [
            ExistingCache::Absent,
            ExistingCache::Empty,
            ExistingCache::NonEmpty,
        ] {
            let decision = decide(
                EmptyPolicy::ExpectedNonEmpty,
                existing,
                |v: &Vec<u8>| v.is_empty(),
                Ok(vec![1]),
            );
            assert_eq!(decision, CacheDecision::Store(vec![1]));
        }
    }

    #[test]
    fn failures_keep_existing_cache_with_distinct_reasons() {
        let cases: [(ErpError, KeepReason); 4] = [
            (drift(), KeepReason::Drift),
            (ErpError::SessionExpired, KeepReason::SessionExpired),
            (
                ErpError::NetworkError,
                KeepReason::Failed(FailureKind::Network),
            ),
            (
                ErpError::LockedOut {
                    retry_after_secs: None,
                },
                KeepReason::Failed(FailureKind::LockedOut),
            ),
        ];
        for (error, reason) in cases {
            for existing in [ExistingCache::Empty, ExistingCache::NonEmpty] {
                let decision: CacheDecision<Vec<u8>> = decide(
                    EmptyPolicy::ExpectedNonEmpty,
                    existing,
                    |v: &Vec<u8>| v.is_empty(),
                    Err(error.clone()),
                );
                assert_eq!(decision, CacheDecision::KeepExisting(reason));
            }
            // With no cache to protect, the error itself surfaces.
            let decision: CacheDecision<Vec<u8>> = decide(
                EmptyPolicy::ExpectedNonEmpty,
                ExistingCache::Absent,
                |v: &Vec<u8>| v.is_empty(),
                Err(error.clone()),
            );
            assert_eq!(decision, CacheDecision::Reject(error));
        }
    }

    #[test]
    fn empty_over_empty_refreshes_the_stamp() {
        // Legitimately-empty page still empty on refresh: store, so the
        // freshness stamp moves and "checked recently" stays honest.
        let decision = decide(
            EmptyPolicy::LegitimatelyEmpty,
            ExistingCache::Empty,
            |v: &Vec<u8>| v.is_empty(),
            Ok(vec![]),
        );
        assert_eq!(decision, CacheDecision::Store(vec![]));
    }

    #[test]
    fn decision_debug_never_prints_the_payload() {
        let decision = CacheDecision::Store("student-personal-data".to_string());
        let shown = format!("{decision:?}");
        assert_eq!(shown, "Store(..)");
        assert!(!shown.contains("student-personal-data"));
        let rejected: CacheDecision<String> =
            CacheDecision::Reject(ErpError::AuthenticationFailed("erp wording".into()));
        assert_eq!(format!("{rejected:?}"), "Reject(..)");
    }

    #[test]
    fn mixed_generation_detects_partial_sync() {
        let stamp = |generation: u64| PageStamp {
            term: None,
            generation: SyncGeneration(generation),
            fetched_at_unix: 1_000,
            schema_version: 1,
        };
        assert!(!mixed_generation(&[]));
        assert!(!mixed_generation(&[stamp(3)]));
        assert!(!mixed_generation(&[stamp(3), stamp(3)]));
        assert!(mixed_generation(&[stamp(3), stamp(4)]));
        assert_eq!(SyncGeneration(3).next(), SyncGeneration(4));
        assert!(stamp(3).schema_mismatch(2));
        assert!(!stamp(3).schema_mismatch(1));
    }
}
