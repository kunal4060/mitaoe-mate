//! [`TriesState`] on the runtime's [`Clock`], shared between runs: the cooldown window for
//! automatic retries, per [`RunKey`].

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use vmate_domain::policy::queue::RunKey;
use vmate_domain::policy::tries::{TriesState, TryToken};

use crate::runtime::Clock;

/// Per-[`RunKey`] cooldown tracker backed by a [`Clock`].
#[derive(Clone)]
pub struct Tries {
    clock: Arc<dyn Clock>,
    state: Arc<Mutex<TriesState>>,
    /// Highest time seen: a clock set back must not erase a cooldown (a future-dated
    /// entry would otherwise read as not recent and be overwritten at once).
    last_now_ms: Arc<AtomicI64>,
}

/// Keeps a [`Tries::begin`] record on [`TryGuard::keep`]; forgets it on drop (cancelled).
pub struct TryGuard {
    state: Arc<Mutex<TriesState>>,
    token: Option<TryToken>,
}

impl Tries {
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            clock,
            state: Arc::default(),
            last_now_ms: Arc::new(AtomicI64::new(i64::MIN)),
        }
    }

    fn now_ms(&self) -> i64 {
        let now = self.clock.now_ms();
        self.last_now_ms.fetch_max(now, Ordering::SeqCst).max(now)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, TriesState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Whether `key` was tried less than `window_ms` ago.
    pub fn is_recent(&self, key: &RunKey, window_ms: i64) -> bool {
        // `now_ms` under the state lock, as in `begin`/`forget_all`: reading
        // the floor before the lock lets a racing `forget_all` reset it in
        // between, so this call would judge by a pre-reset future time.
        let state = self.state();
        state.is_recent(key, window_ms, self.now_ms())
    }

    /// Starts a try for `key` if none happened within `window_ms`; returns `None` when inside the
    /// window. The returned [`TryGuard`] forgets the try if dropped before [`TryGuard::keep`].
    pub fn begin(&self, key: RunKey, window_ms: i64) -> Option<TryGuard> {
        let token = {
            let mut state = self.state();
            let now_ms = self.now_ms();
            state.begin(key, window_ms, now_ms)?
        };
        Some(TryGuard {
            state: self.state.clone(),
            token: Some(token),
        })
    }

    /// Forgets every recorded try (sign-out or account switch). The monotonic clock
    /// floor goes too: it only guards recorded tries, and keeping a future-dated
    /// floor would pin the next account's tries as recent until the wall clock
    /// caught up with a clock that has since been corrected.
    pub fn forget_all(&self) {
        // Floor reset under the same lock `begin` reads it under: otherwise a
        // `begin` that read the old future floor could record its try after
        // the clear, future-dated, so `is_recent` (now < at) never blocks
        // and the cooldown is silently lost for the next account.
        let mut state = self.state();
        state.forget_all();
        self.last_now_ms.store(i64::MIN, Ordering::SeqCst);
    }
}

impl TryGuard {
    /// Marks the try finished (whether it succeeded or failed): the timestamp stays for its window.
    pub fn keep(mut self) {
        self.token = None;
    }
}

impl Drop for TryGuard {
    fn drop(&mut self) {
        if let Some(token) = self.token.take() {
            (self.state.lock().unwrap_or_else(PoisonError::into_inner)).cancel(&token);
        }
    }
}

#[cfg(test)]
#[path = "tests/tries.rs"]
mod tests;
