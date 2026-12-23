//! The ERP sync sweep: refresh orchestration over the whole
//! [`pagespec`] registry (22 active pages; `hostel_fees` is disabled
//! and not visited by [`pagespec::each`], so it can never be planned,
//! and the executor refuses it again by name as defence in depth).
//!
//! Two halves, deliberately separate:
//!
//! - [`plan`] is pure. Given the sweep request (term, generation,
//!   clock, stale-only vs forced) and a snapshot of what the cache
//!   holds (per-page stamps + the course codes a cached popup parent
//!   already knows), it decides which pages are due, in which order,
//!   and why the rest are skipped. No I/O, no transport, no clock of
//!   its own — every input is a value, so the TTL/term/popup rules are
//!   unit-testable without a filesystem.
//! - [`run_sweep`] executes a plan against an [`ErpTransport`] and the
//!   cache. The transport is a seam: the test mock returns fixture
//!   bodies, and the real [`SessionErpTransport`] fetches through
//!   the signed-in session's ERP client (menu-label navigation
//!   inside `erp-client`) and returns the parsed payload. Neither
//!   the sweep nor its report ever sees credentials, cookies or
//!   discovered hrefs.
//!
//! Rules the orchestration enforces:
//!
//! - **Payment is never fetched.** The registry contains no payment
//!   page and no spec's nav points at an excluded menu label; the
//!   executor re-checks both before every transport call and refuses
//!   the step instead of fetching. Fees are the read-only
//!   `Fees Details` tab only.
//! - **TTL stale check.** A page is due when its cache is absent,
//!   older than its spec's `freshness_ttl_secs`, stamped under another
//!   parser schema, stamped for another term, or stamped implausibly
//!   far in the future (clock moved backwards — a future stamp must
//!   not read as fresh forever). Fresh pages are skipped, not
//!   refetched. `ForceAll` (manual refresh) makes every plannable page
//!   due but changes nothing else.
//! - **The term is a label, never a gate.** Term-scoped pages sweep
//!   with or without a [`TermKey`]: labelled, they file under that
//!   term; termless, they file under the registry's `~current`
//!   bucket (stamp term `None`) — ERP serves the current term
//!   either way, so no page waits on discovery naming it. A stamp
//!   filed under a *different known* term is stale evidence, not
//!   current data; an unlabelled stamp is never stale for lacking
//!   a label.
//! - **Popups run after their parent.** `attendance_history` and
//!   `internal_marks_detail` expand to one step per course code,
//!   ordered immediately after the parent page's slot. Codes known
//!   from the cached parent are planned up front; codes that only a
//!   freshly fetched parent reveals are inserted right behind the
//!   parent step by the executor (same TTL check), so a first-ever
//!   sweep still reaches the popups. Duplicate/blank/malformed codes
//!   never become steps.
//! - **One page failing never stops the rest** — drift, an empty parse
//!   over good cache, a network/server error, a cache I/O failure:
//!   recorded per step, sweep continues. The one exception is an
//!   auth-class failure (session expired, locked out, captcha,
//!   credentials): every later fetch would fail the same way against
//!   a dead session, and the auth taxonomy's whole point is not to
//!   replay into a lockout, so the remaining steps are marked
//!   `Aborted` unfetched.
//! - **Drift keeps the good cache.** Bodies go through
//!   [`cache_io::ErpCache::ingest_and_store`], i.e. the
//!   [`super::ingest`] parse + `cache_guard` seam: an unrecognised
//!   layout or an empty parse over a non-empty cache leaves the stored
//!   envelope byte-identical and reports `KeptExisting`.
//! - **One generation per sweep.** Every page stored by a sweep is
//!   stamped with the same [`SyncGeneration`]. The caller may supply
//!   it; when it does not, the planner derives `floor + 1`, where the
//!   floor is the newest generation the snapshot can see *and* the
//!   persisted counter floor (below), whichever is higher, so a
//!   sweep can never roll the cache back over a newer one (the cache
//!   layer also refuses older generations). Before the first fetch
//!   of a sweep that has steps, the executor reserves that
//!   generation through [`SweepStore::reserve_generation`]: a sweep
//!   that then stores nothing (all kept/failed/aborted) has still
//!   burned its number, so the next sweep can never reuse it. A
//!   no-op sweep (nothing due) reserves nothing and reports the
//!   current floor — the data vintage it found, not a new one. A
//!   caller-supplied generation is instead recorded through
//!   [`SweepStore::observe_generation`] so later derived generations
//!   stay ahead of it; a supplied generation at/below the floor is
//!   left for the cache layer's per-page refusal, exactly as before.
//!   Reservation/observation/floor-read failure fails the sweep
//!   closed before any fetch: fetching under a generation that may
//!   already have been used is worse than not fetching.
//! - **Change inbox.** A stored page is diffed against the payload it
//!   replaced: attendance percent moves (per course and summary, the
//!   ERP-printed figure) and notices that were not in the previous
//!   copy become [`InboxChange`]s. A first fetch primes silently —
//!   everything is "new" then, which is not a change. Kept/rejected
//!   pages produce no changes: drift must not manufacture inbox noise.
//!
//! Cache access goes through `cache_io` (`ErpCache::read` /
//! `ingest_and_store` and the generation-counter methods, namespace
//! passed per call); this module owns no files and duplicates no
//! envelope logic.
//!
//! # Generation counter persistence (landed in `cache_io`)
//!
//! Deriving the next generation from snapshot stamps alone is not
//! monotonic: the snapshot only sees the requested term's pages and
//! popup courses a cached parent lists (a higher generation under
//! another term is invisible), a sweep that stores nothing leaves no
//! stamp to derive from (the next sweep reuses its number), a
//! corrupt/deleted newest envelope lowers the maximum, and two
//! concurrent sweeps snapshot the same maximum and share a
//! generation (equal generations overwrite, so their stores
//! interleave). The persisted per-namespace counter in `cache_io`
//! (`erp-pages/<namespace>/sweep-generation.json`, inside the
//! namespace root so teardown deletes it with the cache it
//! describes) closes all four: the planner takes it as a floor
//! (`SweepInputs::generation_floor`), the executor reserves/observes
//! through [`SweepStore`] before fetching and fails closed on error,
//! and both store implementations delegate to `ErpCache` —
//! `CoreSweepStore` under the same identity gate + per-operation
//! `erp_cache` lock as its `op`, so a reservation can neither
//! interleave with sign-out teardown nor resurrect a torn-down
//! namespace's counter. The three [`SweepStore`] counter methods are
//! required, not defaulted: a store that silently persisted nothing
//! would reintroduce generation reuse without any sign at the call
//! site.
//!
//! # Scheduling wiring (landed)
//!
//! [`Core::erp_refresh_all`] is the production caller: the
//! open-app stale sweep (`sync::sweep::Sweep::after_fetch`, with
//! its cooldown / Auto Refresh / app-shown / quick-fetch / quiet /
//! lowest-priority-lane gates) runs it `StaleOnly` after its page
//! candidates, and a manual refresh can run it `ForceAll`. It
//! sweeps through the signed-in session's ERP client, labelled
//! with the stored current term when one is already known and
//! termless (`~current`) otherwise — discovery labels in the
//! background (admit/page fetch), it never gates the sweep
//! ([`SessionErpTransport`]: menu-label navigation inside
//! `erp-client`, hrefs in memory only, payment labels refused by
//! the executor and again by the client). An auth-class abort
//! means "do not reschedule until re-login" — the scheduler's
//! cooldown plus the manual-sign-in fetch errors keep it from
//! retrying into a lockout, and nothing ever replays credentials.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, PoisonError};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use erp_proto::auth::{FailureKind, classify};
use erp_proto::cache_guard::{KeepReason, PageStamp, SyncGeneration};
use erp_proto::error::ErpError;
use erp_proto::pagespec::{self, NavSpec, PageSpec, Query, Visit, is_excluded_menu_label};
use erp_proto::term::{TermKey, escape_cache_segment};

use super::IngestOutcome;
use super::cache_io::{CacheIoError, CacheNamespace, ErpCache};
use crate::Core;
use mmate_domain::policy::problem::CoreError;

/// How far ahead of the sweep clock a stamp may sit before it counts
/// as future-dated (clock moved backwards) rather than fresh. Small
/// skew (NTP steps, a fetch stamped by a slightly fast clock) stays
/// fresh; anything past this refetches instead of trusting a stamp
/// from the future until the clock catches up.
const FUTURE_SKEW_ALLOWANCE_SECS: u64 = 300;

/// One cache identity in the sweep: a registry page plus its declared
/// argument values (popups key by `course_code`). Argument order is
/// the spec's declared order, so keys compare and hash stably.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct PageKey {
    pub(crate) page: &'static str,
    pub(crate) args: Vec<(String, String)>,
}

impl PageKey {
    fn plain(page: &'static str) -> Self {
        Self {
            page,
            args: Vec::new(),
        }
    }

    fn popup(page: &'static str, course_code: &str) -> Self {
        Self {
            page,
            args: vec![("course_code".to_string(), course_code.to_string())],
        }
    }

    /// The `course_code` argument, for popup keys.
    #[cfg_attr(not(test), allow(dead_code, reason = "test/diagnostic accessor"))]
    pub(crate) fn course_code(&self) -> Option<&str> {
        self.args
            .iter()
            .find(|(name, _)| name == "course_code")
            .map(|(_, value)| value.as_str())
    }
}

/// Registry metadata the planner needs, snapshotted from
/// [`pagespec::each`] so planning never touches a typed payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RegistryPage {
    pub(crate) name: &'static str,
    pub(crate) args: &'static [&'static str],
    pub(crate) nav: NavSpec,
    pub(crate) freshness_ttl_secs: u64,
    pub(crate) schema_version: u32,
    pub(crate) term_scoped: bool,
}

impl RegistryPage {
    pub(crate) fn is_popup(&self) -> bool {
        self.nav.popup_of.is_some()
    }

    /// True when this page must never be fetched: a disabled spec (no
    /// route at all), an excluded (payment) menu label, or the
    /// disabled `hostel_fees` by name. No registry page trips this
    /// today; the check exists so a future registry edit that
    /// repoints a spec at a payment page fails closed in the sweep
    /// instead of fetching it.
    pub(crate) fn is_excluded(&self) -> bool {
        if self.name == "hostel_fees" {
            return true;
        }
        let nav = &self.nav;
        if nav.menu_label.is_none()
            && nav.tab_label.is_none()
            && nav.dashboard_widget.is_none()
            && nav.popup_of.is_none()
        {
            return true;
        }
        // Every label that can route the fetch is checked, not just
        // the menu label: a spec repointed at a payment tab
        // (`NavSpec::tab("Pay Now")` keeps a benign menu label) or a
        // payment dashboard widget must fail closed exactly like a
        // payment menu item. Section/subsection are headings, never
        // resolved, so they are not routes and stay unchecked.
        [
            nav.menu_label,
            nav.tab_label,
            nav.dashboard_widget,
            nav.popup_of,
        ]
        .into_iter()
        .flatten()
        .any(|label| is_excluded_menu_label("", label))
    }
}

/// The active registry, in [`pagespec::each`] order (22 pages;
/// `hostel_fees` absent by construction).
pub(crate) fn registry() -> Vec<RegistryPage> {
    struct Collect(Vec<RegistryPage>);
    impl Visit for Collect {
        fn page<T: Serialize + DeserializeOwned + Send + 'static>(
            &mut self,
            spec: &'static PageSpec<T>,
        ) {
            self.0.push(RegistryPage {
                name: spec.name,
                args: spec.args,
                nav: spec.nav,
                freshness_ttl_secs: spec.freshness_ttl_secs,
                schema_version: spec.schema_version,
                term_scoped: spec.term_scoped,
            });
        }
    }
    let mut collect = Collect(Vec::new());
    pagespec::each(&mut collect);
    collect.0
}

#[cfg(test)]
fn registry_page(name: &str) -> Option<RegistryPage> {
    registry().into_iter().find(|page| page.name == name)
}

/// Stale-only background refresh, or a manual refresh that refetches
/// every plannable page regardless of TTL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SweepMode {
    StaleOnly,
    ForceAll,
}

/// What one sweep is asked to do. `generation: None` derives the next
/// generation from the cache snapshot (see module docs); `term: None`
/// sweeps every page termless, term-scoped ones filing under
/// `~current` until discovery labels the term in the background.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SweepRequest {
    pub(crate) term: Option<TermKey>,
    pub(crate) generation: Option<SyncGeneration>,
    pub(crate) now_unix: u64,
    pub(crate) mode: SweepMode,
}

/// What the snapshot found for one page key. `Unreadable` is a genuine
/// cache I/O failure: never treated as absent (a suspect-empty fetch
/// must not overwrite a good cache that merely could not be read).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum StampState {
    Absent,
    Present(PageStamp),
    Unreadable,
}

/// The planner's view of the cache, built by the executor from
/// `cache_io` reads (or by hand in planner tests).
#[derive(Debug, Default)]
pub(crate) struct SweepInputs {
    /// Stamp per page key; a missing entry means absent.
    pub(crate) stamps: HashMap<PageKey, StampState>,
    /// Course codes the cached parent page already lists, keyed by
    /// parent page name (`attendance`, `internal_marks`). Empty/absent
    /// means the popup expansion is deferred to the executor, which
    /// expands from the freshly fetched parent.
    pub(crate) popup_courses: HashMap<&'static str, Vec<String>>,
    /// The persisted generation counter's last reserved/observed
    /// value, when the store has one. The snapshot stamps alone
    /// cannot see generations stored under another term, burned by
    /// a sweep that stored nothing, or lost with a corrupt envelope;
    /// the floor covers all three. `None` (no counter file yet)
    /// derives from the stamps alone.
    pub(crate) generation_floor: Option<SyncGeneration>,
}

impl SweepInputs {
    fn stamp(&self, key: &PageKey) -> StampState {
        self.stamps.get(key).cloned().unwrap_or(StampState::Absent)
    }

    /// The newest generation the inputs can prove exists: the highest
    /// snapshot stamp and the persisted counter floor, whichever is
    /// higher (`SyncGeneration(0)` when neither exists). A derived sweep
    /// generation is always this plus one; a no-op sweep reports this
    /// itself, the vintage it found.
    fn newest_proven_generation(&self) -> SyncGeneration {
        let max_stamp = self
            .stamps
            .values()
            .filter_map(|state| match state {
                StampState::Present(stamp) => Some(stamp.generation.0),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        SyncGeneration(max_stamp.max(self.generation_floor.map_or(0, |floor| floor.0)))
    }
}

/// Why a step is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DueReason {
    /// Nothing cached yet.
    Missing,
    /// Cached, but at/past the spec's freshness TTL.
    Expired { age_secs: u64, ttl_secs: u64 },
    /// Stamped under another parser schema; refetch before trusting.
    SchemaMismatch { stamped: u32, current: u32 },
    /// Stamped for a different known term on a term-scoped page.
    /// An unlabelled (`~current`) stamp never mismatches: the
    /// label's absence is not staleness.
    TermMismatch,
    /// Stamped implausibly far ahead of the sweep clock.
    FutureDated { fetched_at_unix: u64 },
    /// Manual refresh: due regardless of freshness.
    Forced,
}

/// Why a page was not planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SkipReason {
    /// Inside its freshness TTL.
    Fresh { age_secs: u64, ttl_secs: u64 },
    /// Cache read failed; fetching over it could destroy good data.
    CacheUnreadable,
    /// Disabled/payment page; never fetched (defence in depth — the
    /// registry holds none).
    Excluded,
    /// A popup course code from the parent payload is blank/malformed;
    /// it never becomes a fetch or a cache path.
    InvalidCourseCode { course_code: String },
}

/// One planned fetch, in execution order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SweepStep {
    pub(crate) key: PageKey,
    pub(crate) due: DueReason,
}

/// A page the planner left out, with the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SkippedPage {
    pub(crate) key: PageKey,
    pub(crate) reason: SkipReason,
}

/// The planner's verdict for one sweep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SweepPlan {
    /// The generation every store in this sweep is stamped with.
    pub(crate) generation: SyncGeneration,
    pub(crate) steps: Vec<SweepStep>,
    pub(crate) skipped: Vec<SkippedPage>,
    /// Popup pages whose course codes were not known at plan time
    /// (no cached parent); the executor expands them from the parent
    /// it fetches. Empty when every parent was cached.
    pub(crate) deferred_popups: Vec<&'static str>,
}

/// The due verdict for one page against its stamp state, shared by
/// the planner and the executor's popup expansion so both apply the
/// identical TTL/term/schema rules. `Ok(reason)` = due,
/// `Err(reason)` = skip.
fn due_verdict(
    page: &RegistryPage,
    request: &SweepRequest,
    stamp: &StampState,
) -> Result<DueReason, SkipReason> {
    if page.is_excluded() {
        return Err(SkipReason::Excluded);
    }
    // No term gate: a termless sweep plans term-scoped pages like
    // any other; they file under `~current` (registry cache path)
    // with stamp term `None` until discovery labels the term.
    let stamp = match stamp {
        StampState::Unreadable => return Err(SkipReason::CacheUnreadable),
        StampState::Absent => {
            return Ok(if request.mode == SweepMode::ForceAll {
                DueReason::Forced
            } else {
                DueReason::Missing
            });
        }
        StampState::Present(stamp) => stamp,
    };
    if request.mode == SweepMode::ForceAll {
        return Ok(DueReason::Forced);
    }
    if stamp.schema_mismatch(page.schema_version) {
        return Ok(DueReason::SchemaMismatch {
            stamped: stamp.schema_version,
            current: page.schema_version,
        });
    }
    // Only two known, different labels mismatch. Termless request
    // over a labelled stamp, or a labelled request over a
    // `~current` stamp: the label never makes fresh data stale.
    if page.term_scoped
        && let (Some(stamped), Some(requested)) = (stamp.term.as_ref(), request.term.as_ref())
        && stamped != requested
    {
        return Ok(DueReason::TermMismatch);
    }
    if stamp.fetched_at_unix > request.now_unix.saturating_add(FUTURE_SKEW_ALLOWANCE_SECS) {
        return Ok(DueReason::FutureDated {
            fetched_at_unix: stamp.fetched_at_unix,
        });
    }
    let age_secs = request.now_unix.saturating_sub(stamp.fetched_at_unix);
    if age_secs >= page.freshness_ttl_secs {
        Ok(DueReason::Expired {
            age_secs,
            ttl_secs: page.freshness_ttl_secs,
        })
    } else {
        Err(SkipReason::Fresh {
            age_secs,
            ttl_secs: page.freshness_ttl_secs,
        })
    }
}

/// A course code safe to fetch and to file cache under: the same
/// rules `Query::require_arg` + `cache_path` enforce (trimmed,
/// non-empty, bounded, no control characters, escaped segment within
/// the filename budget), checked at plan time so a malformed code
/// from a drifted parent payload is skipped, never fetched.
fn valid_course_code(raw: &str) -> Option<String> {
    let code = raw.trim();
    if code.is_empty()
        || code.chars().count() > 256
        || code.chars().any(char::is_control)
        || escape_cache_segment(code).len() > 200
    {
        None
    } else {
        Some(code.to_string())
    }
}

/// Plans one sweep over the registry. Pure: same request + inputs,
/// same plan. Popup steps sit immediately after their parent's slot
/// (whether the parent itself is due or skipped fresh), one per
/// known course code, deduplicated in parent order.
pub(crate) fn plan(request: &SweepRequest, inputs: &SweepInputs) -> SweepPlan {
    let pages = registry();
    // Provisional when derived: the executor's reservation is the
    // atomic step and may return a higher value if a concurrent
    // sweep reserved first (see `SweepStore::reserve_generation`).
    let generation = request.generation.unwrap_or_else(|| {
        SyncGeneration(inputs.newest_proven_generation().0.saturating_add(1).max(1))
    });

    let mut steps: Vec<SweepStep> = Vec::new();
    let mut skipped: Vec<SkippedPage> = Vec::new();
    let mut deferred_popups: Vec<&'static str> = Vec::new();

    // Non-popup pages in registry order; each popup's expanded steps
    // are emitted right after its parent's slot.
    for page in pages.iter().filter(|page| !page.is_popup()) {
        let key = PageKey::plain(page.name);
        match due_verdict(page, request, &inputs.stamp(&key)) {
            Ok(due) => steps.push(SweepStep { key, due }),
            Err(reason) => skipped.push(SkippedPage { key, reason }),
        }
        for popup in pages
            .iter()
            .filter(|popup| popup.nav.popup_of == Some(page.name))
        {
            plan_popup(
                popup,
                request,
                inputs,
                &mut steps,
                &mut skipped,
                &mut deferred_popups,
            );
        }
    }
    // A popup whose parent is not a plain registry page (absent, or
    // itself a popup — neither can happen today) is deferred, never
    // silently dropped or fetched blind: `plan_popup` only runs
    // behind a non-popup parent's slot above, so a popup-of-a-popup
    // would otherwise vanish from steps, skips and deferred alike.
    for popup in pages.iter().filter(|page| page.is_popup()) {
        let parent_known = popup.nav.popup_of.is_some_and(|parent| {
            pages
                .iter()
                .any(|page| page.name == parent && !page.is_popup())
        });
        if !parent_known {
            deferred_popups.push(popup.name);
        }
    }

    SweepPlan {
        generation,
        steps,
        skipped,
        deferred_popups,
    }
}

fn plan_popup(
    popup: &RegistryPage,
    request: &SweepRequest,
    inputs: &SweepInputs,
    steps: &mut Vec<SweepStep>,
    skipped: &mut Vec<SkippedPage>,
    deferred_popups: &mut Vec<&'static str>,
) {
    // Excluded popups are skipped outright, never deferred: the
    // executor's expansion applies the same verdict, so deferring
    // them would report a popup as merely postponed when this
    // sweep could never fetch it (and, with no cached parent, the
    // skip would vanish from the report entirely). A termless
    // popup is not excluded: it plans/expands like any other and
    // files under `~current`.
    if popup.is_excluded() {
        skipped.push(SkippedPage {
            key: PageKey::plain(popup.name),
            reason: SkipReason::Excluded,
        });
        return;
    }
    if popup.args != ["course_code"] {
        // A popup keyed by anything else cannot be expanded from
        // course codes; defer rather than guess its arguments.
        if !deferred_popups.contains(&popup.name) {
            deferred_popups.push(popup.name);
        }
        return;
    }
    let parent = popup.nav.popup_of.unwrap_or_default();
    let Some(courses) = inputs.popup_courses.get(parent) else {
        // No cached parent: codes are unknown until the parent is
        // fetched; the executor expands then. Recorded, not dropped.
        if !deferred_popups.contains(&popup.name) {
            deferred_popups.push(popup.name);
        }
        return;
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut seen_invalid: HashSet<String> = HashSet::new();
    for raw in courses {
        let Some(code) = valid_course_code(raw) else {
            // One skip record per distinct bad code, like valid
            // codes dedupe: a parent listing the same malformed
            // code ten times is one refusal, not ten.
            if seen_invalid.insert(raw.trim().to_string()) {
                skipped.push(SkippedPage {
                    key: PageKey::popup(popup.name, raw.trim()),
                    reason: SkipReason::InvalidCourseCode {
                        course_code: raw.trim().to_string(),
                    },
                });
            }
            continue;
        };
        if !seen.insert(code.clone()) {
            continue;
        }
        let key = PageKey::popup(popup.name, &code);
        match due_verdict(popup, request, &inputs.stamp(&key)) {
            Ok(due) => steps.push(SweepStep { key, due }),
            Err(reason) => skipped.push(SkippedPage { key, reason }),
        }
    }
}

// ---------------------------------------------------------------------------
// Change inbox diffs (attendance percent, new notices).
// ---------------------------------------------------------------------------

/// One change-inbox entry a sweep produced. Percent figures are the
/// ERP-printed ones, never recomputed; `None` means the ERP printed
/// none on that side.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InboxChange {
    AttendancePercentChanged {
        course_code: String,
        course_name: Option<String>,
        old_percent: Option<f32>,
        new_percent: Option<f32>,
    },
    AttendanceSummaryPercentChanged {
        old_percent: Option<f32>,
        new_percent: Option<f32>,
    },
    NewNotice {
        id: Option<String>,
        title: String,
        date: Option<String>,
    },
}

/// Printed percents move at the ERP's own precision; anything inside
/// half a hundredth is the same figure re-serialised, not a change.
fn percent_changed(old: Option<f32>, new: Option<f32>) -> bool {
    match (old, new) {
        (Some(old), Some(new)) => (old - new).abs() > 0.005,
        (None, None) => false,
        _ => true,
    }
}

fn json_percent(value: Option<&Value>) -> Option<f32> {
    value
        .and_then(Value::as_f64)
        .map(|figure| figure as f32)
        .filter(|figure| figure.is_finite() && (0.0..=100.0).contains(figure))
}

fn json_text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

/// Course codes a parent payload lists, in payload order (the popup
/// expansion source). Blank codes are kept here and refused by the
/// planner/executor validation, so the refusal is recorded — which
/// is why this reads the raw string instead of `json_text` (that
/// filters blanks out, and the refusal this doc promises would
/// never happen). A missing/non-string code is not a code at all
/// and is dropped.
fn course_codes(payload: &Value) -> Vec<String> {
    payload
        .get("courses")
        .and_then(Value::as_array)
        .map(|courses| {
            courses
                .iter()
                .filter_map(|course| {
                    course
                        .get("course_code")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Whether storing `page` can produce inbox entries, so a caller
/// storing one page at a time (per-page fetch, term discovery) only
/// reads and serialises the previous payload for pages
/// [`diff_inbox`] actually diffs. This is the one list: a page
/// added to the diff is added here, and every store path follows.
pub(crate) fn page_diffs_into_inbox(page: &str) -> bool {
    matches!(page, "attendance" | "notices")
}

/// Diffs a stored payload against the one it replaced. `previous:
/// None` (first fetch) primes silently. Only attendance and notices
/// produce inbox entries today; every other page diffs to nothing
/// rather than inventing change copy.
pub(crate) fn diff_inbox(page: &str, previous: Option<&Value>, new: &Value) -> Vec<InboxChange> {
    let Some(previous) = previous else {
        return Vec::new();
    };
    match page {
        "attendance" => diff_attendance(previous, new),
        "notices" => diff_notices(previous, new),
        _ => Vec::new(),
    }
}

fn diff_attendance(previous: &Value, new: &Value) -> Vec<InboxChange> {
    let mut changes = Vec::new();
    let old_summary = json_percent(previous.pointer("/summary/percent"));
    let new_summary = json_percent(new.pointer("/summary/percent"));
    if percent_changed(old_summary, new_summary) {
        changes.push(InboxChange::AttendanceSummaryPercentChanged {
            old_percent: old_summary,
            new_percent: new_summary,
        });
    }
    // First row wins for a duplicated course, matching the new
    // side's first-emitted rule below: collecting into the map
    // directly let the last duplicate silently replace the percent
    // the change is measured from.
    let mut old_courses: HashMap<String, Option<f32>> = HashMap::new();
    if let Some(courses) = previous.get("courses").and_then(Value::as_array) {
        for course in courses {
            if let Some(code) = json_text(course.get("course_code")) {
                old_courses
                    .entry(code)
                    .or_insert_with(|| json_percent(course.get("erp_percent")));
            }
        }
    }
    if let Some(courses) = new.get("courses").and_then(Value::as_array) {
        // A payload listing one course twice (drifted parent) is one
        // percent move, not two inbox entries for it.
        let mut emitted: HashSet<String> = HashSet::new();
        for course in courses {
            let Some(code) = json_text(course.get("course_code")) else {
                continue;
            };
            if !emitted.insert(code.clone()) {
                continue;
            }
            // A course that was not in the previous copy is new
            // enrolment data, not a percent move; only courses
            // present on both sides can change percent.
            let Some(old_percent) = old_courses.get(&code) else {
                continue;
            };
            let new_percent = json_percent(course.get("erp_percent"));
            if percent_changed(*old_percent, new_percent) {
                changes.push(InboxChange::AttendancePercentChanged {
                    course_code: code,
                    course_name: json_text(course.get("course_name")),
                    old_percent: *old_percent,
                    new_percent,
                });
            }
        }
    }
    changes
}

/// Notice identity for dedupe: the ERP id when it provides one, else
/// normalised title + date (the host-hash fallback `erp-proto`
/// documents).
fn notice_identity(notice: &Value) -> Option<String> {
    if let Some(id) = json_text(notice.get("id")) {
        return Some(format!("id:{id}"));
    }
    let title = json_text(notice.get("title"))?;
    let date = json_text(notice.get("date")).unwrap_or_default();
    Some(format!(
        "title:{}|{date}",
        title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase()
    ))
}

fn diff_notices(previous: &Value, new: &Value) -> Vec<InboxChange> {
    let known: HashSet<String> = previous
        .get("notices")
        .and_then(Value::as_array)
        .map(|notices| notices.iter().filter_map(notice_identity).collect())
        .unwrap_or_default();
    let mut changes = Vec::new();
    let mut emitted: HashSet<String> = HashSet::new();
    if let Some(notices) = new.get("notices").and_then(Value::as_array) {
        for notice in notices {
            let Some(identity) = notice_identity(notice) else {
                continue;
            };
            if known.contains(&identity) || emitted.contains(&identity) {
                continue;
            }
            // Only a notice that actually emits consumes its
            // identity: a title-less row carrying an id must not
            // suppress the titled row with the same id behind it.
            if let Some(title) = json_text(notice.get("title")) {
                emitted.insert(identity);
                changes.push(InboxChange::NewNotice {
                    id: json_text(notice.get("id")),
                    title,
                    date: json_text(notice.get("date")),
                });
            }
        }
    }
    changes
}

// ---------------------------------------------------------------------------
// Executor: transport seam + per-step outcomes.
// ---------------------------------------------------------------------------

/// One fetch the sweep asks the transport for. Carries no credential,
/// cookie or href: resolving `nav` to this session's encrypted href
/// and building the request is the transport's job, exactly
/// so the sweep can never log or persist them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FetchRequest {
    pub(crate) page: &'static str,
    pub(crate) args: Vec<(String, String)>,
    pub(crate) term: Option<TermKey>,
    pub(crate) nav: NavSpec,
}

/// What one transport fetch produced: a raw body to parse through
/// the ingest seam (the test mock), or the payload the session
/// client already parsed (`ErpClient::fetch_page` discards the
/// HTML), as JSON for the typed dispatch to rehydrate. Either way
/// the cache guard decides storage; neither carries a credential,
/// cookie or href.
pub(crate) enum FetchedPage {
    #[cfg_attr(
        not(test),
        allow(
            dead_code,
            reason = "body seam is the test mock's; production parses in-client"
        )
    )]
    Body(String),
    Parsed(Value),
}

/// The network seam. Implementations return one read page, or the
/// typed failure. Read pages only: there is no write/payment
/// request shape here to abuse.
pub(crate) trait ErpTransport {
    fn fetch(&mut self, request: &FetchRequest) -> Result<FetchedPage, ErpError>;
}

/// How one planned step ended.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum StepStatus {
    /// Fetched, parsed and stored under the sweep generation.
    /// `suspect_empty` is the cache guard's first-fetch-empty flag.
    Stored { suspect_empty: bool },
    /// Fetched (or failed to parse) but the guard kept the existing
    /// cache byte-identical: drift / empty-over-good / session bounce.
    KeptExisting { reason: KeepReason },
    /// No cache to protect and the parse failed; nothing stored.
    Rejected { error: ErpError },
    /// The transport itself failed (network, server, auth, …).
    TransportFailed { error: ErpError },
    /// Cache read/write failed; the step did not fetch over (or
    /// overwrite) a cache it could not read. Message is the cache
    /// layer's display text (page + I/O kind, no payload).
    CacheFailed { message: String },
    /// Disabled/payment page refused before any transport call.
    RefusedExcluded,
    /// Never fetched: an earlier auth-class failure aborted the sweep.
    Aborted,
}

/// One step's outcome, in execution order (executor-expanded popup
/// steps included where they ran).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StepOutcome {
    pub(crate) key: PageKey,
    pub(crate) due: DueReason,
    pub(crate) status: StepStatus,
}

/// The whole sweep's result: what ran, what was skipped and why, the
/// inbox changes the stored pages produced, and whether an auth-class
/// failure cut it short.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SweepReport {
    pub(crate) generation: SyncGeneration,
    pub(crate) outcomes: Vec<StepOutcome>,
    pub(crate) skipped: Vec<SkippedPage>,
    pub(crate) changes: Vec<InboxChange>,
    /// The auth-class failure kind that aborted the sweep, if any.
    pub(crate) aborted: Option<FailureKind>,
    /// Popup pages this sweep never expanded (no cached parent and
    /// the parent was not fetched/stored, or a popup keyed by
    /// non-course args): carried from the plan so they are reported,
    /// not silently dropped between planner and report. A popup the
    /// executor did expand is removed, whatever its steps' outcome.
    pub(crate) deferred_popups: Vec<&'static str>,
}

impl SweepReport {
    /// The fail-closed report for a generation-counter failure:
    /// every planned step `CacheFailed`, nothing fetched, skips as
    /// planned. Fetching under a generation that may already have
    /// been used (counter unreadable/unwritable) is worse than not
    /// fetching.
    fn generation_failed(
        plan: SweepPlan,
        generation: SyncGeneration,
        error: &CacheIoError,
    ) -> Self {
        Self {
            generation,
            outcomes: plan
                .steps
                .into_iter()
                .map(|step| StepOutcome {
                    key: step.key,
                    due: step.due,
                    status: StepStatus::CacheFailed {
                        message: error.to_string(),
                    },
                })
                .collect(),
            skipped: plan.skipped,
            changes: Vec::new(),
            aborted: None,
            deferred_popups: plan.deferred_popups,
        }
    }

    pub(crate) fn stored_count(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, StepStatus::Stored { .. }))
            .count()
    }

    pub(crate) fn kept_count(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|outcome| matches!(outcome.status, StepStatus::KeptExisting { .. }))
            .count()
    }

    pub(crate) fn failed_count(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|outcome| {
                matches!(
                    outcome.status,
                    StepStatus::Rejected { .. }
                        | StepStatus::TransportFailed { .. }
                        | StepStatus::CacheFailed { .. }
                )
            })
            .count()
    }
}

/// Auth-class failures abort the sweep (dead session / lockout /
/// captcha: later fetches fail identically and must not replay);
/// page-class failures (drift, network, server, recon-pending) are
/// per-step and the sweep continues.
/// The auth-class kind a kept-existing verdict aborts the sweep
/// with, if any. The guard folds every auth failure over a good
/// cache into `KeepExisting` — `SessionExpired` by name, the rest
/// (locked out, captcha, credentials, password expired) as
/// `Failed(kind)` — so both shapes must abort; checking only
/// `SessionExpired` would keep fetching into a dead/locked session.
fn keep_reason_abort(reason: KeepReason) -> Option<FailureKind> {
    match reason {
        KeepReason::SessionExpired => Some(FailureKind::SessionExpired),
        KeepReason::Failed(kind) if aborts_sweep(kind) => Some(kind),
        _ => None,
    }
}

fn aborts_sweep(kind: FailureKind) -> bool {
    matches!(
        kind,
        FailureKind::CaptchaRequired
            | FailureKind::CaptchaWrong
            | FailureKind::LockedOut
            | FailureKind::SessionExpired
            | FailureKind::InvalidCredentials
            | FailureKind::PasswordExpired
    )
}

// Typed dispatch into `cache_io`: the registry walk hands each spec
// its payload type, so one visitor performs whichever cache operation
// the sweep needs for the named page. This is the only place the
// sweep touches `cache_io` signatures — if that interface moves, the
// conflict is local to this visitor.
pub(crate) enum CacheOp<'a> {
    Stamp,
    Payload,
    Ingest { body: &'a str },
    IngestParsed { payload: &'a Value },
}

pub(crate) enum CacheOpResult {
    Stamp(Result<StampState, CacheIoError>),
    Payload(Result<Option<Value>, CacheIoError>),
    Ingest(Result<IngestOutcome<Value>, CacheIoError>),
    UnknownPage,
}

struct CacheDispatch<'a> {
    cache: &'a ErpCache<'a>,
    namespace: CacheNamespace,
    key: &'a PageKey,
    term: Option<&'a TermKey>,
    generation: SyncGeneration,
    now_unix: u64,
    op: CacheOp<'a>,
    result: Option<CacheOpResult>,
}

impl Visit for CacheDispatch<'_> {
    fn page<T: Serialize + DeserializeOwned + Send + 'static>(
        &mut self,
        spec: &'static PageSpec<T>,
    ) {
        if spec.name != self.key.page || self.result.is_some() {
            return;
        }
        let args: Vec<(&str, &str)> = self
            .key
            .args
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let query = Query {
            term: if spec.term_scoped { self.term } else { None },
            args: &args,
            discovered_href: None,
        };
        self.result = Some(match &self.op {
            CacheOp::Stamp => {
                CacheOpResult::Stamp(self.cache.read(self.namespace, spec, &query).map(
                    |envelope| match envelope {
                        Some(envelope) => StampState::Present(envelope.stamp),
                        None => StampState::Absent,
                    },
                ))
            }
            CacheOp::Payload => {
                CacheOpResult::Payload(self.cache.read(self.namespace, spec, &query).map(
                    |envelope| {
                        envelope.and_then(|envelope| serde_json::to_value(envelope.payload).ok())
                    },
                ))
            }
            CacheOp::Ingest { body } => CacheOpResult::Ingest(
                self.cache
                    .ingest_and_store(
                        self.namespace,
                        spec,
                        &query,
                        self.generation,
                        self.now_unix,
                        body,
                    )
                    .map(|outcome| match outcome {
                        IngestOutcome::Store {
                            cache_path,
                            json,
                            suspect_empty,
                            payload,
                        } => IngestOutcome::Store {
                            cache_path,
                            json,
                            suspect_empty,
                            payload: serde_json::to_value(payload).unwrap_or(Value::Null),
                        },
                        IngestOutcome::KeepExisting { reason } => {
                            IngestOutcome::KeepExisting { reason }
                        }
                        IngestOutcome::Reject { error } => IngestOutcome::Reject { error },
                    }),
            ),
            CacheOp::IngestParsed { payload } => CacheOpResult::Ingest(
                serde_json::from_value::<T>((*payload).clone())
                    .map_err(|_| CacheIoError::Io {
                        page: Some(spec.name),
                        error: std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "parsed payload did not round-trip",
                        ),
                    })
                    .and_then(|payload| {
                        self.cache.ingest_parsed_and_store(
                            self.namespace,
                            spec,
                            &query,
                            self.generation,
                            self.now_unix,
                            payload,
                        )
                    })
                    .map(|outcome| match outcome {
                        IngestOutcome::Store {
                            cache_path,
                            json,
                            suspect_empty,
                            payload,
                        } => IngestOutcome::Store {
                            cache_path,
                            json,
                            suspect_empty,
                            payload: serde_json::to_value(payload).unwrap_or(Value::Null),
                        },
                        IngestOutcome::KeepExisting { reason } => {
                            IngestOutcome::KeepExisting { reason }
                        }
                        IngestOutcome::Reject { error } => IngestOutcome::Reject { error },
                    }),
            ),
        });
    }
}

fn dispatch_cache_op(
    cache: &ErpCache<'_>,
    namespace: CacheNamespace,
    key: &PageKey,
    term: Option<&TermKey>,
    generation: SyncGeneration,
    now_unix: u64,
    op: CacheOp<'_>,
) -> CacheOpResult {
    let mut dispatch = CacheDispatch {
        cache,
        namespace,
        key,
        term,
        generation,
        now_unix,
        op,
        result: None,
    };
    pagespec::each(&mut dispatch);
    dispatch.result.unwrap_or(CacheOpResult::UnknownPage)
}

/// The cache side of the sweep, one operation at a time. The
/// executor never holds a lock across a transport fetch: each `op`
/// is independently gated/serialised by the implementation.
pub(crate) trait SweepStore {
    fn op(
        &self,
        key: &PageKey,
        term: Option<&TermKey>,
        generation: SyncGeneration,
        now_unix: u64,
        op: CacheOp<'_>,
    ) -> CacheOpResult;

    /// The persisted generation counter's last reserved/observed
    /// value for this store's namespace, or `None` when no counter
    /// exists yet. Read once per sweep (derived generations only)
    /// and handed to the planner as a floor. A genuine I/O failure
    /// is `Err` and fails the sweep closed before any fetch; it must
    /// never be flattened to `None`, which would re-derive a
    /// possibly already-used generation from stamps alone.
    fn generation_floor(&self) -> Result<Option<SyncGeneration>, CacheIoError>;

    /// Atomically persists and returns the next generation above
    /// both the persisted counter and `floor` (the executor's
    /// snapshot-derived floor), before the sweep fetches anything.
    /// Implementations must serialise the read-modify-write (the
    /// `erp_cache` lock) so two concurrent sweeps can never reserve
    /// the same number; the returned value, not the planner's
    /// provisional one, stamps the sweep. Burning a number on a
    /// sweep that stores nothing is intended: gaps are harmless,
    /// reuse is not.
    fn reserve_generation(&self, floor: SyncGeneration) -> Result<SyncGeneration, CacheIoError>;

    /// Records a caller-supplied generation in the persisted counter
    /// (`max(counter, generation)`, never lowering it) before the
    /// sweep fetches, so later derived generations stay ahead of it.
    fn observe_generation(&self, generation: SyncGeneration) -> Result<(), CacheIoError>;
}

/// Direct `cache_io` access under one namespace (tests, and any
/// caller already holding the identity/lock contract). The counter
/// methods delegate to `ErpCache` directly, like `op`; serialising
/// their read-modify-write is that same caller-held lock contract.
#[cfg_attr(
    not(test),
    allow(
        dead_code,
        reason = "direct store for tests; production uses CoreSweepStore"
    )
)]
pub(crate) struct NamespacedCache<'a> {
    pub(crate) cache: ErpCache<'a>,
    pub(crate) namespace: CacheNamespace,
}

impl SweepStore for NamespacedCache<'_> {
    fn op(
        &self,
        key: &PageKey,
        term: Option<&TermKey>,
        generation: SyncGeneration,
        now_unix: u64,
        op: CacheOp<'_>,
    ) -> CacheOpResult {
        dispatch_cache_op(
            &self.cache,
            self.namespace,
            key,
            term,
            generation,
            now_unix,
            op,
        )
    }

    fn generation_floor(&self) -> Result<Option<SyncGeneration>, CacheIoError> {
        self.cache.generation_floor(self.namespace)
    }

    fn reserve_generation(&self, floor: SyncGeneration) -> Result<SyncGeneration, CacheIoError> {
        self.cache.reserve_generation(self.namespace, floor)
    }

    fn observe_generation(&self, generation: SyncGeneration) -> Result<(), CacheIoError> {
        self.cache.observe_generation(self.namespace, generation)
    }
}

/// `Core`-backed store: identity gate re-checked and the `erp_cache`
/// file lock taken per operation, so sign-out teardown can neither
/// interleave with a write nor be undone by one. The whole sweep is
/// bound to the account epoch captured when it started: every
/// operation re-verifies that epoch under the lock, so a student
/// switch or demo-preview entry mid-sweep fails the remaining
/// operations instead of letting them read/write the previous
/// student's cache under the new identity (the namespace class
/// alone cannot tell two real students apart). The generation
/// counter methods take the same gate + lock as `op` and delegate
/// to `ErpCache`, so a reservation can neither interleave with
/// teardown nor resurrect a torn-down namespace's counter.
struct CoreSweepStore<'a> {
    core: &'a Core,
    namespace: CacheNamespace,
    epoch: u64,
}

impl CoreSweepStore<'_> {
    /// Gate, then the `erp_cache` lock, then the epoch re-check
    /// under it — in that order, so no slot/preview lock is ever
    /// taken while the file lock is held.
    fn lock_checked(&self) -> Result<std::sync::MutexGuard<'_, ()>, CacheIoError> {
        self.core.erp_namespace_allowed(self.namespace)?;
        let lock = self
            .core
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.core.erp_epoch_still(self.namespace, self.epoch)?;
        Ok(lock)
    }
}

impl SweepStore for CoreSweepStore<'_> {
    fn op(
        &self,
        key: &PageKey,
        term: Option<&TermKey>,
        generation: SyncGeneration,
        now_unix: u64,
        op: CacheOp<'_>,
    ) -> CacheOpResult {
        let _lock = match self.lock_checked() {
            Ok(lock) => lock,
            Err(error) => {
                return match op {
                    CacheOp::Stamp => CacheOpResult::Stamp(Err(error)),
                    CacheOp::Payload => CacheOpResult::Payload(Err(error)),
                    CacheOp::Ingest { .. } | CacheOp::IngestParsed { .. } => {
                        CacheOpResult::Ingest(Err(error))
                    }
                };
            }
        };
        dispatch_cache_op(
            &self.core.erp_cache(),
            self.namespace,
            key,
            term,
            generation,
            now_unix,
            op,
        )
    }

    fn generation_floor(&self) -> Result<Option<SyncGeneration>, CacheIoError> {
        let _lock = self.lock_checked()?;
        self.core.erp_cache().generation_floor(self.namespace)
    }

    fn reserve_generation(&self, floor: SyncGeneration) -> Result<SyncGeneration, CacheIoError> {
        let _lock = self.lock_checked()?;
        self.core
            .erp_cache()
            .reserve_generation(self.namespace, floor)
    }

    fn observe_generation(&self, generation: SyncGeneration) -> Result<(), CacheIoError> {
        let _lock = self.lock_checked()?;
        self.core
            .erp_cache()
            .observe_generation(self.namespace, generation)
    }
}

impl Core {
    /// Runs one ERP sync sweep in `namespace` over `transport`
    /// (test mock, or the real session transport), identity-gated
    /// exactly like the per-page cache wrappers. The report's inbox
    /// changes are persisted into the clean change inbox
    /// ([`Core::record_inbox_changes`]) before returning; scheduling
    /// (when to sweep, which term) is the caller's — see the module
    /// docs' scheduling seam for the
    /// exact contract; ordering, TTL, generation and failure
    /// isolation are the sweep's. Pass `generation: None` for
    /// scheduled/manual sweeps so the counter floor/reservation
    /// applies; a supplied generation is for tests and migration.
    pub(crate) fn erp_sweep(
        &self,
        namespace: CacheNamespace,
        transport: &mut dyn ErpTransport,
        request: &SweepRequest,
    ) -> Result<SweepReport, CacheIoError> {
        let epoch = self.erp_gate_epoch(namespace)?;
        let report = run_sweep(
            &CoreSweepStore {
                core: self,
                namespace,
                epoch,
            },
            transport,
            request,
        );
        // Persist what the sweep found into the clean change inbox.
        // A refusal here (the identity moved mid-sweep) drops the
        // entries rather than filing one student's changes under
        // another; the stored pages stand either way, and the next
        // sweep re-diffs against them.
        self.record_inbox_changes(namespace, report.changes.clone());
        Ok(report)
    }
}

/// The real transport: the signed-in session's ERP client,
/// fetching each planned page by its spec (menu-label navigation
/// inside `erp-client`; discovered hrefs stay in its in-memory
/// menu map, never logged or persisted here). Synchronous because
/// the sweep executor is: each fetch runs to completion on the
/// sweep's dedicated thread (`Core::erp_refresh_all`), so
/// `block_on` never stalls the app runtime. Payment pages cannot
/// reach it — the executor refuses excluded steps first, the
/// registry holds no payment spec, and the client refuses
/// disabled/excluded navigation again.
pub(crate) struct SessionErpTransport {
    client: erp_client::ErpClient<crate::transport::ErpTransport>,
    flow: String,
    now_unix: u64,
}

struct SessionFetchDispatch<'a> {
    client: &'a mut erp_client::ErpClient<crate::transport::ErpTransport>,
    request: &'a FetchRequest,
    flow: &'a str,
    now_unix: u64,
    result: Option<Result<Value, ErpError>>,
}

impl Visit for SessionFetchDispatch<'_> {
    fn page<T: Serialize + DeserializeOwned + Send + 'static>(
        &mut self,
        spec: &'static PageSpec<T>,
    ) {
        if spec.name != self.request.page || self.result.is_some() {
            return;
        }
        let args: Vec<(&str, &str)> = self
            .request
            .args
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let query = Query {
            term: if spec.term_scoped {
                self.request.term.as_ref()
            } else {
                None
            },
            args: &args,
            discovered_href: None,
        };
        let fetched = futures_lite::future::block_on(crate::transport::with_flow(
            self.flow.to_string(),
            self.client.fetch_page(spec, &query, self.now_unix),
        ));
        self.result = Some(match fetched {
            Ok(payload) => serde_json::to_value(payload).map_err(|_| {
                ErpError::ConfigurationError(format!(
                    "page {} payload did not serialise",
                    spec.name
                ))
            }),
            Err(erp_client::ClientError::Erp(error)) => Err(error),
            // The gate guards login attempts only; a page fetch
            // meeting it means a manual sign-in is needed.
            Err(erp_client::ClientError::Gate(_)) => Err(ErpError::CaptchaRequired),
            Err(erp_client::ClientError::OutcomeUnknown) => Err(ErpError::NetworkError),
        });
    }
}

impl ErpTransport for SessionErpTransport {
    fn fetch(&mut self, request: &FetchRequest) -> Result<FetchedPage, ErpError> {
        let mut dispatch = SessionFetchDispatch {
            client: &mut self.client,
            request,
            flow: &self.flow,
            now_unix: self.now_unix,
            result: None,
        };
        pagespec::each(&mut dispatch);
        match dispatch.result {
            Some(Ok(payload)) => Ok(FetchedPage::Parsed(payload)),
            Some(Err(error)) => Err(error),
            None => Err(ErpError::ConfigurationError(format!(
                "page {} is not in the registry",
                request.page
            ))),
        }
    }
}

/// Public summary of one real ERP sweep: counts only, no page
/// payloads, hrefs or credentials. `aborted` means an auth-class
/// failure cut the sweep short (manual sign-in needed; do not
/// reschedule until re-login).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErpSweepSummary {
    pub generation: u64,
    pub stored: usize,
    pub kept: usize,
    pub failed: usize,
    pub skipped: usize,
    pub changes: usize,
    pub aborted: bool,
}

impl From<&SweepReport> for ErpSweepSummary {
    fn from(report: &SweepReport) -> Self {
        Self {
            generation: report.generation.0,
            stored: report.stored_count(),
            kept: report.kept_count(),
            failed: report.failed_count(),
            skipped: report.skipped.len(),
            changes: report.changes.len(),
            aborted: report.aborted.is_some(),
        }
    }
}

impl Core {
    /// One real ERP sweep through the signed-in session: the
    /// production caller the scheduler (`sync::sweep`) and a
    /// manual refresh drive. `force` refetches every plannable
    /// page; otherwise only TTL-due pages fetch. Demo, demo
    /// preview and signed-out answer `Ok(None)` (nothing to
    /// sweep, never demo data into the real namespace); a dead
    /// session answers the manual-sign-in error and fetches
    /// nothing — credentials are never replayed. No discovery
    /// gate: the sweep is labelled with the stored current term
    /// when one is already known and runs termless (`~current`)
    /// otherwise, every page included. Term discovery labels in
    /// the background (admit/page fetch); it never delays or
    /// blocks a sweep.
    ///
    /// The session write lock is held for the sweep (the client
    /// is `&mut`), and the sweep itself runs on a dedicated
    /// thread: its synchronous executor `block_on`s each fetch,
    /// which must not stall the app runtime. The attempt gate is
    /// insured in `Shared` first, as for a login challenge, so a
    /// thread death loses the client but never the gate budget.
    pub async fn erp_refresh_all(
        self: &Arc<Self>,
        flow: String,
        force: bool,
    ) -> Result<Option<ErpSweepSummary>, CoreError> {
        if self.is_demo() || self.is_demo_preview() || self.student().is_none() {
            return Ok(None);
        }
        // Identity gate only (the sweep store re-checks the epoch
        // per operation); no discovery consumes it here any more.
        self.erp_gate_epoch(CacheNamespace::Real)
            .map_err(|_| CoreError::NotSignedIn)?;
        let slot = self.current()?;
        let mut session = slot.write().await;
        if crate::demo::is(&session.account) {
            return Ok(None);
        }
        let now = u64::try_from(self.shared.unix_now()).unwrap_or(0);
        // A restarted session has cookies but no menu map: rebuild
        // it (validating the adopted jar) before any sweep fetch.
        self.ensure_erp_menu(&mut session, now).await?;
        // Stored label only, never discovery-first: undiscovered
        // sweeps termless into `~current`, all pages due as usual.
        let term = self.erp_current_term();
        let Some(client) = session.erp.take() else {
            return Err(crate::session::manual_sign_in_needed());
        };
        if client.state() == erp_client::SessionState::SignedOut {
            session.erp = Some(client);
            return Err(crate::session::manual_sign_in_needed());
        }
        let insured = self.shared.keep_erp_gate(client.login_flow().gate());
        let request = SweepRequest {
            term,
            generation: None,
            now_unix: now,
            mode: if force {
                SweepMode::ForceAll
            } else {
                SweepMode::StaleOnly
            },
        };
        let (done, wait) = async_channel::bounded(1);
        let core = Arc::clone(self);
        let spawned = std::thread::Builder::new()
            .name("erp-sweep".into())
            .spawn(move || {
                let mut transport = SessionErpTransport {
                    client,
                    flow,
                    now_unix: now,
                };
                let report = core.erp_sweep(CacheNamespace::Real, &mut transport, &request);
                // A cancelled caller dropped the receiver: the
                // client goes with this thread, its gate insured.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a dropped receiver means the caller cancelled; nothing to tell"
                )]
                let _ = done.try_send((transport.client, report));
            });
        if spawned.is_err() {
            tracing::warn!("erp sweep thread did not start");
            return Err(CoreError::ErpUnavailable {
                reason: "ERP refresh isn't available on this device yet.".into(),
            });
        }
        match wait.recv().await {
            Ok((client, report)) => {
                if let Some(saved) = &insured {
                    self.shared.clear_erp_gate_if(saved);
                }
                session.erp = Some(client);
                report
                    .map(|report| Some(ErpSweepSummary::from(&report)))
                    .map_err(|error| CoreError::Other {
                        reason: error.to_string(),
                    })
            }
            Err(_) => {
                tracing::warn!("erp sweep thread died; gate kept for the next sign-in");
                Err(CoreError::ErpUnavailable {
                    reason: "ERP refresh isn't available on this device yet.".into(),
                })
            }
        }
    }
}

/// Builds the planner snapshot from the cache: every registry page's
/// stamp (popups expanded from the cached parents' course codes, so
/// their stamps are read too). A read failure marks that key
/// `Unreadable`; it never masquerades as absent.
fn snapshot(pages: &[RegistryPage], store: &dyn SweepStore, request: &SweepRequest) -> SweepInputs {
    let mut inputs = SweepInputs::default();
    let stamp_of = |inputs: &mut SweepInputs, key: PageKey| {
        let state = match store.op(
            &key,
            request.term.as_ref(),
            SyncGeneration(0),
            request.now_unix,
            CacheOp::Stamp,
        ) {
            CacheOpResult::Stamp(Ok(state)) => state,
            _ => StampState::Unreadable,
        };
        inputs.stamps.insert(key, state);
    };
    for page in pages {
        if page.is_popup() {
            continue;
        }
        stamp_of(&mut inputs, PageKey::plain(page.name));
    }
    // Popup parents: course codes from the cached payload, then each
    // popup key's stamp. A parent with no readable cache leaves the
    // popup deferred to executor expansion.
    for popup in pages.iter().filter(|page| page.is_popup()) {
        let Some(parent) = popup.nav.popup_of else {
            continue;
        };
        if !inputs.popup_courses.contains_key(parent) {
            let parent_key = PageKey::plain(parent);
            if let CacheOpResult::Payload(Ok(Some(payload))) = store.op(
                &parent_key,
                request.term.as_ref(),
                SyncGeneration(0),
                request.now_unix,
                CacheOp::Payload,
            ) {
                inputs.popup_courses.insert(parent, course_codes(&payload));
            }
        }
        // Each popup's own keys are stamped even when several popups
        // share a parent: a missing stamp would read as absent and
        // refetch a fresh popup.
        if let Some(courses) = inputs.popup_courses.get(parent).cloned() {
            for raw in &courses {
                if let Some(code) = valid_course_code(raw) {
                    stamp_of(&mut inputs, PageKey::popup(popup.name, &code));
                }
            }
        }
    }
    inputs
}

/// Runs one sweep: snapshot → plan → reserve generation → fetch/
/// ingest each due page in order, expanding popups behind their
/// parent, isolating per-page failures, diffing stored pages into
/// the change inbox.
///
/// Namespace identity gating and serialisation against sign-out
/// teardown live in the [`SweepStore`] implementation
/// ([`Core::erp_sweep`] wires both); this function owns ordering,
/// TTL, generation and failure isolation.
pub(crate) fn run_sweep(
    store: &dyn SweepStore,
    transport: &mut dyn ErpTransport,
    request: &SweepRequest,
) -> SweepReport {
    let pages = registry();
    let mut inputs = snapshot(&pages, store, request);
    // The persisted counter floor only matters for a derived
    // generation; a supplied one is observed, not floored.
    if request.generation.is_none() {
        match store.generation_floor() {
            Ok(floor) => inputs.generation_floor = floor,
            Err(error) => {
                let plan = plan(request, &inputs);
                let generation = plan.generation;
                return SweepReport::generation_failed(plan, generation, &error);
            }
        }
    }
    let plan = plan(request, &inputs);
    let floor = inputs.newest_proven_generation();
    // Reserve/observe before the first fetch, and only when the
    // sweep has steps: a no-op sweep burns no generation and reports
    // the floor (the vintage it found); a sweep with steps burns
    // its number even if it ends up storing nothing, so the number
    // is never reused. Deferred popups cannot store without a due
    // parent step, so empty steps really means nothing can store.
    let generation = if plan.steps.is_empty() {
        request.generation.unwrap_or(floor)
    } else {
        let reserved = match request.generation {
            Some(supplied) => store.observe_generation(supplied).map(|()| supplied),
            None => store.reserve_generation(floor),
        };
        match reserved {
            Ok(generation) => generation,
            Err(error) => {
                let generation = plan.generation;
                return SweepReport::generation_failed(plan, generation, &error);
            }
        }
    };
    let mut steps = plan.steps;
    let mut skipped = plan.skipped;
    let mut deferred_popups = plan.deferred_popups;
    let mut outcomes: Vec<StepOutcome> = Vec::new();
    let mut changes: Vec<InboxChange> = Vec::new();
    let mut aborted: Option<FailureKind> = None;
    let mut attempted: HashSet<PageKey> = HashSet::new();

    let mut cursor = 0;
    while cursor < steps.len() {
        let step = steps.get(cursor).cloned();
        let Some(step) = step else { break };
        cursor += 1;
        if aborted.is_some() {
            outcomes.push(StepOutcome {
                key: step.key,
                due: step.due,
                status: StepStatus::Aborted,
            });
            continue;
        }
        attempted.insert(step.key.clone());
        let Some(page) = pages
            .iter()
            .find(|page| page.name == step.key.page)
            .copied()
        else {
            outcomes.push(StepOutcome {
                key: step.key,
                due: step.due,
                status: StepStatus::RefusedExcluded,
            });
            continue;
        };
        // Defence in depth: the planner only emits registry pages and
        // the registry holds no payment page, but a step is refused
        // here, before any transport call, if that ever changes.
        if page.is_excluded() {
            outcomes.push(StepOutcome {
                key: step.key,
                due: step.due,
                status: StepStatus::RefusedExcluded,
            });
            continue;
        }

        // Previous payload for the inbox diff (and popup expansion if
        // the fetch keeps the existing cache). A read failure fails
        // the step without fetching: never fetch over unreadable data.
        let previous = match store.op(
            &step.key,
            request.term.as_ref(),
            generation,
            request.now_unix,
            CacheOp::Payload,
        ) {
            CacheOpResult::Payload(Ok(payload)) => payload,
            CacheOpResult::Payload(Err(error)) => {
                outcomes.push(StepOutcome {
                    key: step.key,
                    due: step.due,
                    status: StepStatus::CacheFailed {
                        message: error.to_string(),
                    },
                });
                continue;
            }
            _ => {
                outcomes.push(StepOutcome {
                    key: step.key,
                    due: step.due,
                    status: StepStatus::RefusedExcluded,
                });
                continue;
            }
        };

        let fetch = FetchRequest {
            page: page.name,
            args: step.key.args.clone(),
            term: if page.term_scoped {
                request.term.clone()
            } else {
                None
            },
            nav: page.nav,
        };
        let fetched = match transport.fetch(&fetch) {
            Ok(fetched) => fetched,
            Err(error) => {
                let kind = classify(&error);
                if aborts_sweep(kind) {
                    aborted = Some(kind);
                }
                outcomes.push(StepOutcome {
                    key: step.key,
                    due: step.due,
                    status: StepStatus::TransportFailed { error },
                });
                continue;
            }
        };

        let outcome = store.op(
            &step.key,
            request.term.as_ref(),
            generation,
            request.now_unix,
            match &fetched {
                FetchedPage::Body(body) => CacheOp::Ingest { body },
                FetchedPage::Parsed(payload) => CacheOp::IngestParsed { payload },
            },
        );
        let mut stored_payload: Option<Value> = None;
        let status = match outcome {
            CacheOpResult::Ingest(Ok(IngestOutcome::Store {
                suspect_empty,
                payload,
                ..
            })) => {
                changes.extend(diff_inbox(page.name, previous.as_ref(), &payload));
                stored_payload = Some(payload);
                StepStatus::Stored { suspect_empty }
            }
            CacheOpResult::Ingest(Ok(IngestOutcome::KeepExisting { reason })) => {
                if let Some(kind) = keep_reason_abort(reason) {
                    aborted = Some(kind);
                }
                StepStatus::KeptExisting { reason }
            }
            CacheOpResult::Ingest(Ok(IngestOutcome::Reject { error })) => {
                let kind = classify(&error);
                if aborts_sweep(kind) {
                    aborted = Some(kind);
                }
                StepStatus::Rejected { error }
            }
            CacheOpResult::Ingest(Err(error)) => StepStatus::CacheFailed {
                message: error.to_string(),
            },
            _ => StepStatus::RefusedExcluded,
        };
        // Popup expansion source: a stored parent's fresh payload,
        // or — when the guard kept the existing cache (drift/empty
        // over good) and the sweep is not aborting — the previous
        // payload it kept. The planner normally already expanded
        // from that same cached parent, and expansion dedupes
        // against attempted/queued/skipped keys; the kept path
        // covers a snapshot that could not read the parent payload
        // (deferred popups) while this step's read could.
        let expansion_payload = stored_payload.or_else(|| {
            if matches!(status, StepStatus::KeptExisting { .. }) && aborted.is_none() {
                previous
            } else {
                None
            }
        });
        // A suspect-empty parent lists no courses because the parse
        // may have missed them, not because there are none: its
        // popups stay deferred below instead of being reported as
        // expanded-and-judged.
        let suspect_empty_parent = matches!(
            status,
            StepStatus::Stored {
                suspect_empty: true
            }
        );
        outcomes.push(StepOutcome {
            key: step.key.clone(),
            due: step.due,
            status,
        });

        // Popup steps go immediately behind the parent — parent
        // first, always — under the same TTL verdict as planned
        // popups.
        if let Some(payload) = expansion_payload {
            let expanded = expand_popups(
                &pages,
                store,
                request,
                generation,
                page.name,
                &payload,
                &attempted,
                &steps,
                &mut skipped,
            );
            for (offset, expanded_step) in expanded.into_iter().enumerate() {
                steps.insert(cursor + offset, expanded_step);
            }
            // This parent's course-keyed popups were expanded (or
            // judged fresh/invalid into `skipped`): no longer
            // deferred, whatever their steps go on to do — unless
            // the parent stored suspect-empty, when no course list
            // was actually judged.
            if !suspect_empty_parent {
                deferred_popups.retain(|name| {
                    !pages.iter().any(|popup| {
                        popup.name == *name
                            && popup.nav.popup_of == Some(page.name)
                            && popup.args == ["course_code"]
                    })
                });
            }
        }
    }

    SweepReport {
        generation,
        outcomes,
        skipped,
        changes,
        aborted,
        deferred_popups,
    }
}

/// Popup steps for course codes a freshly stored parent revealed that
/// were neither attempted nor already queued. Fresh/unreadable/
/// invalid codes are recorded as skips, exactly as the planner would.
#[expect(
    clippy::too_many_arguments,
    reason = "expansion needs the cache, request and queue state together"
)]
fn expand_popups(
    pages: &[RegistryPage],
    store: &dyn SweepStore,
    request: &SweepRequest,
    generation: SyncGeneration,
    parent: &'static str,
    payload: &Value,
    attempted: &HashSet<PageKey>,
    queued: &[SweepStep],
    skipped: &mut Vec<SkippedPage>,
) -> Vec<SweepStep> {
    let mut expanded = Vec::new();
    for popup in pages
        .iter()
        .filter(|page| page.nav.popup_of == Some(parent) && page.args == ["course_code"])
    {
        let mut seen: HashSet<String> = HashSet::new();
        for raw in course_codes(payload) {
            let Some(code) = valid_course_code(&raw) else {
                // One refusal per distinct bad code: the planner may
                // already have recorded this exact code from the
                // cached parent, and this payload may list it twice.
                let key = PageKey::popup(popup.name, raw.trim());
                if !skipped.iter().any(|skip| skip.key == key) {
                    skipped.push(SkippedPage {
                        key,
                        reason: SkipReason::InvalidCourseCode {
                            course_code: raw.trim().to_string(),
                        },
                    });
                }
                continue;
            };
            if !seen.insert(code.clone()) {
                continue;
            }
            let key = PageKey::popup(popup.name, &code);
            // Already attempted, queued, or judged fresh/unreadable by
            // the planner: the parent storing does not change the
            // popup's own stamp, so re-judging would only duplicate
            // the skip record.
            if attempted.contains(&key)
                || queued.iter().any(|step| step.key == key)
                || skipped.iter().any(|skip| skip.key == key)
            {
                continue;
            }
            let stamp = match store.op(
                &key,
                request.term.as_ref(),
                generation,
                request.now_unix,
                CacheOp::Stamp,
            ) {
                CacheOpResult::Stamp(Ok(state)) => state,
                _ => StampState::Unreadable,
            };
            match due_verdict(popup, request, &stamp) {
                Ok(due) => expanded.push(SweepStep { key, due }),
                Err(reason) => skipped.push(SkippedPage { key, reason }),
            }
        }
    }
    expanded
}

#[cfg(test)]
#[path = "sweep/tests.rs"]
mod tests;
