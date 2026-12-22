//! The app-wide state the shell draws ([`ShellView`]), kept by [`ShellHub`] and pushed to the app
//! through [`Core::watch_shell`]. Every change updates its slice and bumps `version`; each watch
//! delivers from one task on the core's runtime, coalesced, so a slow listener skips to the latest
//! view and never hears an older one after a newer one.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::ThreadId;

use tracing::warn;

use crate::Core;
use mmate_domain::backup::BackupBackup;
use mmate_domain::client_config::ClientConfigView;
use mmate_domain::forwarding::Forwarding;
use mmate_domain::foundations::docs::Doc;
use mmate_domain::gmail::GmailAccount;
use mmate_domain::policy::settings_rows::Settings;
pub use mmate_domain::shell::{FeatureFlags, ShellView, shell_boot};

/// Hears the [`ShellView`] on the core's threads, never the main one. A call that panics (a
/// Kotlin throw arrives as one) is logged and the watch goes on.
pub trait ShellListener: Send + Sync {
    fn on_shell(&self, view: ShellView);
}

/// The latest [`ShellView`] and each watch's wake.
pub(crate) struct ShellHub(Mutex<Hub>);

struct Hub {
    view: Arc<ShellView>,
    /// One per watch, capacity 1: a full one already means "look again".
    wakes: Vec<async_channel::Sender<()>>,
    /// Every view, for tests that check each step.
    #[cfg(all(test, feature = "remote-server"))]
    history: Vec<Arc<ShellView>>,
}

impl Default for ShellHub {
    fn default() -> Self {
        Self::new(Settings::default())
    }
}

impl ShellHub {
    pub(crate) fn new(settings: Settings) -> Self {
        Self(Mutex::new(Hub {
            view: Arc::new(shell_boot(settings)),
            wakes: Vec::new(),
            #[cfg(all(test, feature = "remote-server"))]
            history: Vec::new(),
        }))
    }

    fn hub(&self) -> MutexGuard<'_, Hub> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Applies `change`; when the view changed, bumps its version and wakes every watch. Never
    /// calls out, so callers may hold their own lock to keep their changes in order.
    pub(crate) fn update(&self, change: impl FnOnce(&mut ShellView)) {
        let mut hub = self.hub();
        let mut next = (*hub.view).clone();
        change(&mut next);
        next.version = hub.view.version;
        if next == *hub.view {
            return;
        }
        next.version = next.version.saturating_add(1);
        hub.view = Arc::new(next);
        #[cfg(all(test, feature = "remote-server"))]
        {
            let view = hub.view.clone();
            hub.history.push(view);
        }
        // Full: that watch hasn't looked since the last wake. Closed: it stopped.
        hub.wakes.retain(|wake| {
            !matches!(
                wake.try_send(()),
                Err(async_channel::TrySendError::Closed(()))
            )
        });
    }

    pub(crate) fn view(&self) -> Arc<ShellView> {
        self.hub().view.clone()
    }

    pub(crate) fn set_docs(&self, docs: Vec<Doc>) {
        self.update(|view| view.docs = docs);
    }

    pub(crate) fn set_gmail(&self, gmail: Option<GmailAccount>) {
        self.update(|view| view.set_gmail(gmail));
    }

    pub(crate) fn set_forwarding(&self, forwarding: Forwarding) {
        self.update(|view| view.set_forwarding(forwarding));
    }

    pub(crate) fn set_backup(&self, backup: BackupBackup) {
        self.update(|view| view.backup = backup);
    }

    pub(crate) fn set_discord_url(&self, discord_url: Option<String>) {
        self.update(|view| view.discord_url = discord_url);
    }

    pub(crate) fn set_invite_message(&self, invite_message: Option<String>) {
        self.update(|view| view.invite_message = invite_message);
    }

    pub(crate) fn set_features(&self, features: FeatureFlags) {
        self.update(|view| view.set_features(features));
    }

    pub(crate) fn set_client_config(&self, config: ClientConfigView) {
        self.update(|view| view.set_client_config(config));
    }

    /// Puts the OTP prompt in the view.
    pub(crate) fn otp_listener(self: &Arc<Self>) -> crate::otp::OtpListener {
        let shell = self.clone();
        Arc::new(move |challenge| shell.update(|view| view.otp = challenge))
    }

    /// Every view since the hub began, oldest first.
    #[cfg(all(test, feature = "remote-server"))]
    pub(crate) fn history(&self) -> Vec<Arc<ShellView>> {
        self.hub().history.clone()
    }

    /// Whether a watch is open, so prompts have somewhere to show.
    pub(crate) fn watching(&self) -> bool {
        self.hub().wakes.iter().any(|wake| !wake.is_closed())
    }

    /// A new watch's wake, already woken so it hears the view now. The
    /// sender comes back too, so the watch can take its wake out on stop:
    /// left in, stopped watches piled up until the next update pruned the
    /// closed ones, and `watching` kept answering true for a watch whose
    /// task had not been dropped by the executor yet.
    fn subscribe(&self) -> (async_channel::Sender<()>, async_channel::Receiver<()>) {
        let (wake, woken) = async_channel::bounded(1);
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a new channel with room for one"
        )]
        let _ = wake.try_send(());
        self.hub().wakes.push(wake.clone());
        (wake, woken)
    }

    /// Takes a stopped watch's wake out (see [`ShellHub::subscribe`]).
    fn forget_wake(&self, wake: &async_channel::Sender<()>) {
        self.hub()
            .wakes
            .retain(|watched| !watched.same_channel(wake));
    }
}

/// Whether a watch stopped, and which thread is inside its listener now.
/// A plain flag cannot keep `stop`'s promise: the task could pass the flag
/// check, `stop` return, and only then enter the listener. Marking the
/// delivery under the same lock `stop` sets `stopped` under closes that
/// window; `stop` then waits out a delivery already marked (as
/// `PageWatch::stop` does), unless it is that listener stopping itself.
#[derive(Default)]
struct Gate {
    stopped: bool,
    delivering: Option<ThreadId>,
}

/// One [`Core::watch_shell`]; dropping or stopping it ends the pushes.
pub struct ShellWatch {
    task: Mutex<Option<async_executor::Task<()>>>,
    gate: Arc<(Mutex<Gate>, Condvar)>,
    hub: Arc<ShellHub>,
    wake: async_channel::Sender<()>,
}

impl ShellWatch {
    /// No push starts after this returns, and one already in flight has
    /// finished (unless this is that push's listener stopping its own
    /// watch). (Named `stop` rather than `close` to avoid clashing
    /// with host-language `AutoCloseable.close`.)
    pub fn stop(&self) {
        {
            let (lock, delivered) = &*self.gate;
            let mut gate = lock.lock().unwrap_or_else(PoisonError::into_inner);
            gate.stopped = true;
            let me = std::thread::current().id();
            while gate.delivering.is_some_and(|thread| thread != me) {
                gate = delivered.wait(gate).unwrap_or_else(PoisonError::into_inner);
            }
        }
        self.hub.forget_wake(&self.wake);
        let task = self
            .task
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        drop(task);
    }
}

impl Drop for ShellWatch {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Core {
    /// Pushes the [`ShellView`] to `listener` now and after every change, until the returned
    /// watch stops or goes.
    pub fn watch_shell(&self, listener: Arc<dyn ShellListener>) -> Arc<ShellWatch> {
        let hub = self.events.shell.clone();
        let (wake, woken) = hub.subscribe();
        let gate = Arc::new((Mutex::new(Gate::default()), Condvar::new()));
        let task_gate = gate.clone();
        let task_hub = hub.clone();
        let task = self.schedule.runtime.spawn("shell", async move {
            let mut sent = None;
            while woken.recv().await.is_ok() {
                let view = task_hub.view();
                if sent.is_some_and(|version| version >= view.version) {
                    continue;
                }
                sent = Some(view.version);
                let view = (*view).clone();
                {
                    let mut gate = task_gate.0.lock().unwrap_or_else(PoisonError::into_inner);
                    if gate.stopped {
                        return;
                    }
                    gate.delivering = Some(std::thread::current().id());
                }
                if catch_unwind(AssertUnwindSafe(|| listener.on_shell(view))).is_err() {
                    warn!(event = "shell", "app listener failed");
                }
                {
                    let mut gate = task_gate.0.lock().unwrap_or_else(PoisonError::into_inner);
                    gate.delivering = None;
                }
                task_gate.1.notify_all();
            }
        });
        Arc::new(ShellWatch {
            task: Mutex::new(Some(task)),
            gate,
            hub,
            wake,
        })
    }
}

#[cfg(test)]
impl Core {
    /// Watches the shell with `listener` in place of the last test's, which has stopped for
    /// good when this returns.
    pub(crate) fn watch_shell_for_test(&self, listener: Arc<dyn ShellListener>) {
        let watch = self.watch_shell(listener);
        let last = self
            .events
            .test_watch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(watch);
        if let Some(task) = last.and_then(|last| {
            last.task
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
        }) {
            futures_lite::future::block_on(task.cancel());
        }
    }
}

#[cfg(test)]
mod tests;
