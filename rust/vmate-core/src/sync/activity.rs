//! Work that talks to VTOP, for the app bar ("Refreshing attendance…") and its recent-activity
//! sheet: a port of Kotlin's `Activity`. Each entry is one flow, so "Details" opens it in the
//! Inspector.

use std::sync::{Arc, Mutex, PoisonError};
use vmate_domain::activity::{ActivityEntry, ActivityRun, TrackEnd};

use futures::channel::oneshot;

use crate::Core;
use crate::runtime::Clock;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::problem::Problem;

/// Finished runs kept, newest first.
pub(crate) const KEEP: usize = 30;

/// What runs now, oldest first, and what finished, newest first (at most [`KEEP`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ActivityState {
    pub(crate) running: Vec<ActivityEntry>,
    pub(crate) recent: Vec<ActivityEntry>,
}

impl ActivityState {
    pub(crate) fn started(mut self, entry: ActivityEntry) -> Self {
        self.running.push(entry);
        self
    }

    /// Run `id` left `running` as `finished`, at the top of `recent`.
    pub(crate) fn finished(mut self, id: u64, finished: ActivityEntry) -> Self {
        self.running.retain(|entry| entry.id != id);
        self.recent.insert(0, finished);
        self.recent.truncate(KEEP);
        self
    }

    /// Running first, then recent: what the shell shows.
    fn entries(&self) -> Vec<ActivityEntry> {
        self.running.iter().chain(&self.recent).cloned().collect()
    }
}

/// Told every change under the tracker's lock, so it must not call back into it.
pub(crate) type ActivityPush = Arc<dyn Fn(Vec<ActivityEntry>) + Send + Sync>;

#[derive(Default)]
struct Tracker {
    next_id: u64,
    state: ActivityState,
    /// Waiters woken once `state.running` becomes empty (the open-app sweep).
    idle_waiters: Vec<oneshot::Sender<()>>,
    /// When `state` last changed, so the sweep can tell a quiet spell with no activity
    /// at all from one where work started and finished inside it.
    last_change_ms: i64,
    /// Bumped on every change: work that starts and finishes inside one
    /// millisecond (or after the clock moves back to the same reading)
    /// leaves `last_change_ms` unchanged, so the sweep needs this to tell
    /// that quiet spell from one with no activity at all.
    change_seq: u64,
}

pub(crate) struct Activity {
    state: Mutex<Tracker>,
    clock: Arc<dyn Clock>,
    push: ActivityPush,
}

impl Activity {
    pub(crate) fn new(clock: Arc<dyn Clock>, push: ActivityPush) -> Self {
        Self {
            state: Mutex::default(),
            clock,
            push,
        }
    }

    #[cfg(test)]
    pub(crate) fn state(&self) -> ActivityState {
        self.lock().state.clone()
    }

    /// Waits until no tracked work is running.
    pub(crate) async fn wait_idle(&self) {
        let rx = {
            let mut tracker = self.lock();
            if tracker.state.running.is_empty() {
                return;
            }
            let (tx, rx) = oneshot::channel();
            tracker.idle_waiters.retain(|w| !w.is_canceled());
            tracker.idle_waiters.push(tx);
            rx
        };
        #[expect(
            clippy::let_underscore_must_use,
            reason = "sender drops only if the activity tracker is torn down"
        )]
        let _ = rx.await;
    }

    /// When activity last changed (and its change sequence), if nothing is
    /// running now. Compare the pair: the sequence moves even when the
    /// clock reading does not.
    pub(crate) fn idle_since_ms(&self) -> Option<(i64, u64)> {
        let tracker = self.lock();
        tracker
            .state
            .running
            .is_empty()
            .then_some((tracker.last_change_ms, tracker.change_seq))
    }

    /// `label` in `flow` starts running; its id ends it ([`Activity::end`]).
    pub(crate) fn start(&self, flow: &str, label: &str) -> u64 {
        // Id allocation, timestamp and insertion under one lock: two concurrent starts
        // must land in `running` (oldest first) in id order, with `started_at` and
        // `last_change_ms` in that same order, not in lock-reacquisition order.
        let mut tracker = self.lock();
        let started_at = self.clock.now_ms();
        tracker.next_id = tracker.next_id.saturating_add(1);
        let entry = ActivityEntry {
            id: tracker.next_id,
            flow: flow.into(),
            label: label.into(),
            started_at,
            run: ActivityRun::Running,
        };
        let id = entry.id;
        tracker.state = std::mem::take(&mut tracker.state).started(entry);
        tracker.last_change_ms = tracker.last_change_ms.max(started_at);
        tracker.change_seq = tracker.change_seq.saturating_add(1);
        (self.push)(tracker.state.entries());
        id
    }

    /// Run `id` ended as `how`; an unknown or ended one changes nothing.
    pub(crate) fn end(&self, id: u64, how: TrackEnd) {
        self.change(|state| {
            // Read under the tracker's lock (as `start` does), so the
            // duration and `last_change_ms` are stamped in the order the
            // change lands, not when this call began waiting for the lock.
            let now = self.clock.now_ms();
            let Some(entry) = state.running.iter().find(|entry| entry.id == id).cloned() else {
                return state;
            };
            // Clock may move back mid-run; a negative duration is meaningless.
            let ms = now.saturating_sub(entry.started_at).max(0);
            let run = match how {
                TrackEnd::Done => ActivityRun::Done { ms },
                TrackEnd::Failed { problem } => ActivityRun::Failed { ms, problem },
                TrackEnd::Cancelled => ActivityRun::Cancelled { ms },
            };
            state.finished(id, ActivityEntry { run, ..entry })
        });
    }

    /// Runs `work` as `label` in `flow`; a failure is recorded and passed on, and a run dropped
    /// before it ends (cancelled) is recorded as such.
    pub(crate) async fn track<T>(
        &self,
        label: &str,
        flow: &str,
        work: impl Future<Output = Result<T, CoreError>>,
    ) -> Result<T, CoreError> {
        let mut guard = Ending {
            activity: self,
            id: Some(self.start(flow, label)),
        };
        let result = work.await;
        guard.end(match &result {
            Ok(_) => TrackEnd::Done,
            Err(error) => TrackEnd::Failed {
                problem: Problem::of(error, flow, false),
            },
        });
        result
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, next: impl FnOnce(ActivityState) -> ActivityState) {
        let waiters = {
            let mut tracker = self.lock();
            let next_state = next(tracker.state.clone());
            if next_state == tracker.state {
                // An unknown/ended id changes nothing: no push, and the sweep's
                // quiet spell is not restarted by a run that never existed.
                return;
            }
            tracker.state = next_state;
            tracker.last_change_ms = tracker.last_change_ms.max(self.clock.now_ms());
            tracker.change_seq = tracker.change_seq.saturating_add(1);
            // Under the lock, so the shell gets two changes in their order.
            (self.push)(tracker.state.entries());
            if tracker.state.running.is_empty() {
                std::mem::take(&mut tracker.idle_waiters)
            } else {
                // Waiters cancelled while work runs (a dropped sweep) go
                // now, not whenever the tracker next idles or a new waiter
                // arrives: a long-running entry must not collect them.
                tracker.idle_waiters.retain(|w| !w.is_canceled());
                Vec::new()
            }
        };
        for tx in waiters {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "waiter may have been cancelled before activity became idle"
            )]
            let _ = tx.send(());
        }
    }
}

/// Ends a tracked run once: as it finished, or as cancelled when its future is dropped first.
struct Ending<'a> {
    activity: &'a Activity,
    id: Option<u64>,
}

impl Ending<'_> {
    fn end(&mut self, how: TrackEnd) {
        if let Some(id) = self.id.take() {
            self.activity.end(id, how);
        }
    }
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        self.end(TrackEnd::Cancelled);
    }
}

/// Work Kotlin runs itself (a calendar refresh, a sync page), in the same list as the core's.
impl Core {
    /// `label` ("Refreshing calendar") starts in `flow`; give the id to [`Core::track_end`].
    pub fn track_start(&self, flow: String, label: String) -> u64 {
        self.schedule.activity.start(&flow, &label)
    }

    /// The entry already names its flow; `_flow` keeps the flow-first call shape.
    pub fn track_end(&self, _flow: String, id: u64, how: TrackEnd) {
        self.schedule.activity.end(id, how);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::ManualClock;

    #[test]
    fn cancelled_idle_waiters_go_before_the_tracker_idles() {
        let activity = Activity::new(Arc::new(ManualClock::default()), Arc::new(|_| {}));
        let first = activity.start("f1", "Refreshing marks");
        let _second = activity.start("f2", "Refreshing exams");
        // A sweep that gave up waiting while work still runs.
        let (tx, rx) = oneshot::channel::<()>();
        drop(rx);
        activity.lock().idle_waiters.push(tx);
        // One run ends, the other still runs: the cancelled waiter is
        // dropped now, not collected until the tracker idles.
        activity.end(first, TrackEnd::Done);
        assert!(activity.lock().idle_waiters.is_empty());
        assert_eq!(activity.state().running.len(), 1);
    }
}
