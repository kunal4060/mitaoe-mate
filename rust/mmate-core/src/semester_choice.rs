//! ERP's semesters and the one pages show ([`SemesterState`]). Rust keeps the pick and a cache
//! per semester; the shell shows the state ([`crate::shell::ShellView::semesters`]). A real
//! MITAOE account has no list to choose from — MasterSoft fixes the current term, discovery
//! names and picks it in the background, and entry never waits on a picker. Only the demo
//! account / demo preview, whose bundle list holds an actual choice (more than one option),
//! gates on the picker; a real account never does, however many rows a legacy/backup list
//! carries.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::Core;
use erp_analytics::records::Semesters;
use mmate_domain::account::SemesterState;
use mmate_domain::policy::page_state::PageActivity;
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::problem::Problem;

#[derive(Debug, Clone)]
/// Cache reads and the refresh transitions [`Inner::finished`] does not
/// supersede; a refresh success is applied there, never as an event, so a
/// late older list cannot overwrite a newer one.
pub(crate) enum SemesterEvent {
    /// The cached list (None: none, e.g. after sign-out).
    CacheRead(Option<Semesters>),
    RefreshStarted,
    RefreshFailed(Problem),
    /// The refresh stopped without an answer (its screen went).
    RefreshCancelled,
}

const REFRESHING: PageActivity = PageActivity::Refreshing { waiting: None };

/// Whether `state` holds a pick pages can show.
pub(crate) fn picked(state: &SemesterState) -> bool {
    matches!(state, SemesterState::Ready { semesters, .. } if semesters.selected.is_some())
}

/// Whether `state` offers an actual choice: more than one distinct,
/// non-blank semester. Blank/duplicate rows are not options (the
/// picker filters them the same way). This is only the list shape;
/// whether it may gate entry is [`pickable_for`].
pub(crate) fn pickable(state: &SemesterState) -> bool {
    let SemesterState::Ready { semesters, .. } = state else {
        return false;
    };
    let mut ids: Vec<&str> = semesters
        .items
        .iter()
        .map(|item| item.id.trim())
        .filter(|id| !id.is_empty())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.len() > 1
}

/// Whether `state` may gate entry on the picker for this account:
/// only the demo account / demo preview (`demo_or_preview`), whose
/// bundle list is a genuine choice. A real account is never
/// pickable — MasterSoft fixes its current term, and a multi-row
/// legacy/backup list with no pick must not trap it on
/// `PickingSemester` while discovery labels the term behind entry.
pub(crate) fn pickable_for(state: &SemesterState, demo_or_preview: bool) -> bool {
    demo_or_preview && pickable(state)
}

/// Whether a discovery failure is auth-class (dead/locked
/// session, captcha, credentials, OTP, locked password):
/// those propagate from `Core::fetch_semesters`; every
/// other discovery failure is the termless empty answer.
/// Classified by the core-owned log slug, the same contract
/// `Problem::of` keys on — reasons are never matched here.
pub(crate) fn discovery_auth_failure(error: &CoreError) -> bool {
    matches!(
        error.log_slug(),
        "invalid_credentials"
            | "otp_required"
            | "otp_rejected"
            | "not_signed_in"
            | "password_locked"
            | "session_expired"
            | "password_expired"
            | "captcha_required"
            | "captcha_wrong"
            | "locked_out"
            | "cooling_down"
    )
}

pub(crate) fn next(state: SemesterState, event: SemesterEvent) -> SemesterState {
    use SemesterEvent as E;
    use SemesterState as S;
    match (state, event) {
        // A cache read that started before a refresh landed can finish after
        // it, carrying the older list (and the pick as it then was): it must
        // not clobber the newer list shown, the same guard a refresh success
        // gets in `Inner::finished`. Equal timestamps still apply — a pick
        // re-reads the same list with the new selection.
        (
            S::Ready {
                semesters: shown,
                activity,
            },
            E::CacheRead(Some(semesters)),
        ) if semesters.updated_at < shown.updated_at => S::Ready {
            semesters: shown,
            activity,
        },
        (state, E::CacheRead(Some(semesters))) => S::Ready {
            semesters,
            activity: match state {
                S::Ready { activity, .. } => activity,
                S::Loading => REFRESHING,
                S::Failed { problem } => PageActivity::Stale { problem },
                S::None => PageActivity::Idle,
            },
        },
        // The list went (sign-out); a refresh may still bring one.
        (S::Ready { activity, .. }, E::CacheRead(None)) => match activity {
            PageActivity::Refreshing { .. } => S::Loading,
            _ => S::None,
        },
        // No cached list: a past refresh failure was about the list/account that
        // just went, so it must not greet the next account's picker as its own.
        // Loading stays: a refresh is still in flight and may bring a list.
        (S::Failed { .. }, E::CacheRead(None)) => S::None,
        (state, E::CacheRead(None)) => state,
        (S::Ready { semesters, .. }, E::RefreshStarted) => S::Ready {
            semesters,
            activity: REFRESHING,
        },
        (_, E::RefreshStarted) => S::Loading,
        (S::Ready { semesters, .. }, E::RefreshFailed(problem)) => S::Ready {
            semesters,
            activity: PageActivity::Stale { problem },
        },
        (_, E::RefreshFailed(problem)) => S::Failed { problem },
        (
            S::Ready {
                semesters,
                activity,
            },
            E::RefreshCancelled,
        ) => S::Ready {
            semesters,
            activity: activity.settled(),
        },
        (S::Loading, E::RefreshCancelled) => S::None,
        (state @ (S::None | S::Failed { .. }), E::RefreshCancelled) => state,
    }
}

/// The state, changed by one event at a time.
#[derive(Default)]
pub(crate) struct Choice {
    inner: Mutex<Inner>,
    /// Serialises a whole [`Core::apply_choice`] — mutate, shell, then
    /// `pick_changed` — so the phase hears states in the order they were
    /// applied. Without it the inner lock ordered the shell updates but
    /// two callers' `pick_changed` calls could still swap: a delayed
    /// picked=false landing after a newer picked=true moved Ready back to
    /// the picker (and the reverse landed Ready with no pick).
    notify: Mutex<()>,
}

/// How one refresh ended.
enum RefreshOutcome {
    Succeeded(Semesters),
    Failed(Problem),
    Cancelled,
}

/// The state plus which refreshes are still out. Refreshes overlap in practice
/// (the picker, Settings and a page can all ask at once, and a retry tap used
/// to spawn another), and they finish out of order: without this, an older
/// refresh finishing late overwrote a newer list, its failure bannered over a
/// fresh success, and one refresh being dropped settled the spinner while
/// another was still loading.
#[derive(Default)]
struct Inner {
    state: SemesterState,
    /// Refreshes started and not yet finished.
    in_flight: usize,
    /// Sequence number of the last refresh started (0: none yet).
    started: u64,
    /// Sequence number of the last refresh whose list was applied.
    applied: u64,
    /// Bumped when a cache read clears a shown list or failure (the list went:
    /// sign-out, another student). Work that began before the clear — a cache
    /// read that read the old list, a refresh still fetching it — carries the
    /// old generation and must not resurrect that student's list afterwards.
    /// An empty cache during a first refresh clears nothing and bumps nothing,
    /// so that refresh still lands.
    generation: u64,
}

impl Inner {
    /// A refresh starts; its sequence number and generation, to hand back to
    /// [`Inner::finished`].
    fn started(&mut self) -> (u64, u64) {
        self.started += 1;
        self.in_flight += 1;
        self.state = next(
            std::mem::replace(&mut self.state, SemesterState::None),
            SemesterEvent::RefreshStarted,
        );
        (self.started, self.generation)
    }

    /// A cache read that began at `generation` lands. One that began before a
    /// clear is dropped whole: it read the previous student's list, and
    /// applying it after the clear put that list (and its pick) back in the
    /// shell signed-out or under the next account.
    fn cache_read(&mut self, generation: u64, cached: Option<Semesters>) {
        if generation != self.generation {
            return;
        }
        let clears = cached.is_none()
            && matches!(
                self.state,
                SemesterState::Ready { .. } | SemesterState::Failed { .. }
            );
        self.state = next(
            std::mem::replace(&mut self.state, SemesterState::None),
            SemesterEvent::CacheRead(cached),
        );
        if clears {
            self.generation = self.generation.saturating_add(1);
        }
    }

    /// Refresh `seq` ended. A success applies only if no newer-started refresh
    /// already applied one and it is not older than the list shown; a failure
    /// surfaces only once nothing is still loading and no newer-started
    /// refresh already succeeded; a cancellation settles only the last one out.
    /// One from before a clear (see [`Inner::generation`]) settles only: its
    /// list is the previous student's, however fresh it looks.
    fn finished(&mut self, seq: u64, generation: u64, outcome: RefreshOutcome) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let still_loading = self.in_flight > 0;
        if generation != self.generation {
            self.settle(still_loading);
            return;
        }
        match outcome {
            RefreshOutcome::Succeeded(fresh) => {
                let older_than_shown = matches!(
                    &self.state,
                    SemesterState::Ready { semesters, .. } if fresh.updated_at < semesters.updated_at
                );
                // An empty, unpicked success is discovery naming no
                // term yet (`fetch_semesters`' termless answer), not
                // a list: it must never wipe the list/pick already
                // shown. With nothing shown it lands as-is (Ready,
                // empty, unpicked — the degraded shell, no picker).
                let empty_over_shown = fresh.items.is_empty()
                    && fresh.selected.is_none()
                    && matches!(
                        &self.state,
                        SemesterState::Ready { semesters, .. } if !semesters.items.is_empty()
                    );
                if seq < self.applied || older_than_shown || empty_over_shown {
                    self.settle(still_loading);
                } else {
                    self.applied = seq;
                    self.state = SemesterState::Ready {
                        semesters: fresh,
                        activity: if still_loading {
                            REFRESHING
                        } else {
                            PageActivity::Idle
                        },
                    };
                }
            }
            RefreshOutcome::Failed(problem) => {
                if still_loading || seq < self.applied {
                    self.settle(still_loading);
                } else {
                    self.state = next(
                        std::mem::replace(&mut self.state, SemesterState::None),
                        SemesterEvent::RefreshFailed(problem),
                    );
                }
            }
            RefreshOutcome::Cancelled => {
                if still_loading {
                    self.settle(true);
                } else {
                    self.state = next(
                        std::mem::replace(&mut self.state, SemesterState::None),
                        SemesterEvent::RefreshCancelled,
                    );
                }
            }
        }
    }

    /// A stored current term reconciled into the list/pick (page or
    /// sweep discovery, or `fetch_semesters` answering from the
    /// stored term): the shown state is that list, Ready. A past
    /// refresh failure/stale banner is cleared — the term is known
    /// now, whatever that refresh hit — while a refresh still in
    /// flight keeps its spinner and settles through `finished`.
    /// Unconditional on timestamps: the reconciled term is the
    /// identity truth, not a cache read racing a refresh.
    fn reconciled(&mut self, semesters: Semesters) {
        self.state = SemesterState::Ready {
            semesters,
            activity: if self.in_flight > 0 {
                REFRESHING
            } else {
                PageActivity::Idle
            },
        };
    }

    /// Keeps the list shown, with the activity the remaining refreshes imply:
    /// still refreshing while any is out, settled once none is. A stale
    /// problem is dropped when settling — the refresh that just ended was
    /// superseded by a success, so its failure is not news.
    fn settle(&mut self, still_loading: bool) {
        if let SemesterState::Ready { activity, .. } = &mut self.state {
            *activity = if still_loading {
                REFRESHING
            } else {
                PageActivity::Idle
            };
        } else if !still_loading && matches!(self.state, SemesterState::Loading) {
            self.state = SemesterState::None;
        }
    }
}

impl Core {
    /// Mutates the choice under its lock, pushes the result to the shell, then
    /// lets the phase follow — the inner lock is dropped before
    /// `pick_changed`, but [`Choice::notify`] is held across all three so
    /// concurrent callers cannot deliver their states to the phase out of
    /// order. `pick_changed` never calls back into the choice, so holding
    /// it cannot deadlock against the inner lock.
    fn apply_choice(&self, mutate: impl FnOnce(&mut Inner)) -> SemesterState {
        let _notify = self
            .sync
            .choice
            .notify
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = {
            let mut inner = self
                .sync
                .choice
                .inner
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            mutate(&mut inner);
            let now = inner.state.clone();
            self.events
                .shell
                .update(|view| view.semesters = now.clone());
            now
        };
        self.pick_changed(&now);
        now
    }

    fn refresh_started(&self) -> (u64, u64) {
        let mut started = (0, 0);
        self.apply_choice(|inner| started = inner.started());
        started
    }

    fn refresh_finished(&self, seq: u64, generation: u64, outcome: RefreshOutcome) {
        self.apply_choice(|inner| inner.finished(seq, generation, outcome));
    }

    /// The semester pages show: the pick, if the cached list still has it.
    pub(crate) fn selected_semester(&self) -> Option<String> {
        self.pick(&self.read_semester_list()?)
    }

    /// Shows a reconciled discovered-term list (see
    /// [`Core::reconcile_discovered_term`]): list, pick and phase
    /// follow it at once, in applied order like every other
    /// choice transition.
    pub(crate) fn apply_reconciled_semesters(&self, semesters: Semesters) {
        self.apply_choice(|inner| inner.reconciled(semesters));
    }
}

/// Ends a refresh dropped before its answer as cancelled.
struct Refreshing<'a> {
    core: &'a Core,
    seq: u64,
    generation: u64,
    armed: bool,
}

impl Drop for Refreshing<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.core
                .refresh_finished(self.seq, self.generation, RefreshOutcome::Cancelled);
        }
    }
}

impl Core {
    /// The cached list and pick (a page fetch caches the list too), without the network; the
    /// state after it (the app has been told it already).
    pub fn semester_read_cache(&self, flow: String) -> SemesterState {
        // Captured before the file read: a clear landing while it runs (the
        // list deleted at sign-out) makes whatever it read the previous
        // student's, and `Inner::cache_read` drops it.
        let generation = self
            .sync
            .choice
            .inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .generation;
        let cached = self.cached_semesters(flow);
        self.apply_choice(|inner| inner.cache_read(generation, cached))
    }

    /// Fetches the list from ERP; a failure is kept in the state.
    pub async fn semester_refresh(&self, flow: String, trigger: String) {
        let (seq, generation) = self.refresh_started();
        let mut guard = Refreshing {
            core: self,
            seq,
            generation,
            armed: true,
        };
        let fetched = self
            .schedule
            .activity
            .track(
                "Loading semesters",
                &flow,
                self.fetch_semesters(flow.clone()),
            )
            .await;
        guard.armed = false;
        match fetched {
            Ok(fresh) => {
                let count = fresh.items.len().to_string();
                self.refresh_finished(seq, generation, RefreshOutcome::Succeeded(fresh));
                log_ui(
                    "info",
                    &flow,
                    "fresh",
                    [("trigger", trigger_slug(&trigger)), ("count", count)],
                );
            }
            Err(error) => {
                let problem = Problem::of(&error, &flow, false);
                let kind = format!("{:?}", problem.kind);
                // The slug, never the reason: a classified core-owned
                // failure (expired session, lockout, layout change…)
                // logs as itself instead of the same `Other`/`Unexpected`
                // as a bug, and no page name, layout detail or other
                // reason text reaches the log.
                let slug = error.log_slug().to_owned();
                self.refresh_finished(seq, generation, RefreshOutcome::Failed(problem));
                log_ui(
                    "warn",
                    &flow,
                    "refresh failed",
                    [
                        ("trigger", trigger_slug(&trigger)),
                        ("kind", kind),
                        ("slug", slug),
                    ],
                );
            }
        }
    }

    /// Shows `id`'s pages from now on; false when it was the pick already.
    pub fn semester_pick(&self, flow: String, id: String) -> Result<bool, CoreError> {
        if self.selected_semester().as_deref() == Some(id.as_str()) {
            return Ok(false);
        }
        if let Err(error) = self.select_semester(flow.clone(), id.clone()) {
            // A stale pick used to leave no `ui.semesters` line at all:
            // log its slug (never the reason, never the id that failed).
            let kind = format!("{:?}", Problem::of(&error, &flow, false).kind);
            log_ui(
                "warn",
                &flow,
                "pick failed",
                [("kind", kind), ("slug", error.log_slug().to_owned())],
            );
            return Err(error);
        }
        self.semester_read_cache(flow.clone());
        log_ui("info", &flow, "selected", [("semester", id)]);
        Ok(true)
    }
}

/// The refresh trigger as a log slug. Triggers are internal literals
/// ("choose", "retry", "settings", "pull"), but the value crosses the FFI,
/// so anything that is not already a short slug logs as `other` rather
/// than verbatim.
fn trigger_slug(trigger: &str) -> String {
    let slug = trigger.trim().to_lowercase();
    if !slug.is_empty()
        && slug.len() <= 32
        && slug
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        slug
    } else {
        "other".into()
    }
}

/// A `ui.semesters` line, as Kotlin wrote it.
fn log_ui<const N: usize>(level: &str, flow: &str, msg: &str, fields: [(&str, String); N]) {
    let fields: HashMap<String, String> = fields
        .into_iter()
        .map(|(key, value)| (key.to_owned(), value))
        .collect();
    crate::obs::log_event(
        level.into(),
        "ui.semesters".into(),
        Some(flow.into()),
        msg.into(),
        fields,
    );
}

#[cfg(test)]
mod tests;
