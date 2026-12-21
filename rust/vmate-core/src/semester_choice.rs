//! VTOP's semesters and the one pages show ([`SemesterState`]). Rust keeps the pick and a cache
//! per semester; the shell shows the state ([`crate::shell::ShellView::semesters`]). Nothing is
//! guessed: with no pick the app shows the picker.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

use crate::Core;
use vmate_domain::account::SemesterState;
use vmate_domain::policy::page_state::PageActivity;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::problem::Problem;
use vtop_analytics::records::Semesters;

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
}

impl Inner {
    /// A refresh starts; its sequence number, to hand back to [`Inner::finished`].
    fn started(&mut self) -> u64 {
        self.started += 1;
        self.in_flight += 1;
        self.state = next(
            std::mem::replace(&mut self.state, SemesterState::None),
            SemesterEvent::RefreshStarted,
        );
        self.started
    }

    /// Refresh `seq` ended. A success applies only if no newer-started refresh
    /// already applied one and it is not older than the list shown; a failure
    /// surfaces only once nothing is still loading and no newer-started
    /// refresh already succeeded; a cancellation settles only the last one out.
    fn finished(&mut self, seq: u64, outcome: RefreshOutcome) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let still_loading = self.in_flight > 0;
        match outcome {
            RefreshOutcome::Succeeded(fresh) => {
                let older_than_shown = matches!(
                    &self.state,
                    SemesterState::Ready { semesters, .. } if fresh.updated_at < semesters.updated_at
                );
                if seq < self.applied || older_than_shown {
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
    /// Applies `event` and puts it in the shell, dropping the choice lock before calling
    /// `pick_changed` (which acquires `Core::phase` and may write `SettingsStore`).
    fn on_semesters(&self, event: SemesterEvent) -> SemesterState {
        self.apply_choice(|inner| {
            inner.state = next(
                std::mem::replace(&mut inner.state, SemesterState::None),
                event,
            );
        })
    }

    /// Mutates the choice under its lock, pushes the result to the shell, then
    /// lets the phase follow — the lock is dropped before `pick_changed`.
    fn apply_choice(&self, mutate: impl FnOnce(&mut Inner)) -> SemesterState {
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

    fn refresh_started(&self) -> u64 {
        let mut seq = 0;
        self.apply_choice(|inner| seq = inner.started());
        seq
    }

    fn refresh_finished(&self, seq: u64, outcome: RefreshOutcome) {
        self.apply_choice(|inner| inner.finished(seq, outcome));
    }

    /// The semester pages show: the pick, if the cached list still has it.
    pub(crate) fn selected_semester(&self) -> Option<String> {
        self.pick(&self.read_kept(crate::SEMESTERS)?)
    }
}

/// Ends a refresh dropped before its answer as cancelled.
struct Refreshing<'a> {
    core: &'a Core,
    seq: u64,
    armed: bool,
}

impl Drop for Refreshing<'_> {
    fn drop(&mut self) {
        if self.armed {
            self.core
                .refresh_finished(self.seq, RefreshOutcome::Cancelled);
        }
    }
}

impl Core {
    /// The cached list and pick (a page fetch caches the list too), without the network; the
    /// state after it (the app has been told it already).
    pub fn semester_read_cache(&self, flow: String) -> SemesterState {
        let cached = self.cached_semesters(flow);
        self.on_semesters(SemesterEvent::CacheRead(cached))
    }

    /// Fetches the list from VTOP; a failure is kept in the state.
    pub async fn semester_refresh(&self, flow: String, trigger: String) {
        let seq = self.refresh_started();
        let mut guard = Refreshing {
            core: self,
            seq,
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
                self.refresh_finished(seq, RefreshOutcome::Succeeded(fresh));
                log_ui(
                    "info",
                    &flow,
                    "fresh",
                    [("trigger", trigger), ("count", count)],
                );
            }
            Err(error) => {
                let problem = Problem::of(&error, &flow, false);
                let kind = format!("{:?}", problem.kind);
                self.refresh_finished(seq, RefreshOutcome::Failed(problem));
                log_ui(
                    "warn",
                    &flow,
                    "refresh failed",
                    [("trigger", trigger), ("kind", kind)],
                );
            }
        }
    }

    /// Shows `id`'s pages from now on; false when it was the pick already.
    pub fn semester_pick(&self, flow: String, id: String) -> Result<bool, CoreError> {
        if self.selected_semester().as_deref() == Some(id.as_str()) {
            return Ok(false);
        }
        self.select_semester(flow.clone(), id.clone())?;
        self.semester_read_cache(flow.clone());
        log_ui("info", &flow, "selected", [("semester", id)]);
        Ok(true)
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
