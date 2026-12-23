//! Students coming and going: the app's phase ([`AppPhase`], shown as
//! [`crate::shell::ShellView::phase`]) follows who is signed in, and what was kept for a student who
//! signed out or was replaced leaves the phone, beyond the session, pages and forwarding that
//! [`Core::sign_out`] and a sign-in as someone else already drop.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::io;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use futures::FutureExt;
use tracing::{info, warn};

use crate::host::PlatformCleanup;
use crate::obs::mint_flow_id;
use crate::{Core, Shared, span, traced};
use mmate_domain::account::{AccountStatus, SemesterState};
use mmate_domain::foundations::session_phase::{self, AppPhase, SessionEvent, Setup};
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::settings_rows::{SettingChange, confined_avatar_path};
use mmate_domain::policy::sync_health::SyncHealth;

/// The signed-in student in `status`; None signed out.
fn student(status: &AccountStatus) -> Option<String> {
    match status {
        AccountStatus::SignedIn { username, .. } => Some(username.clone()),
        AccountStatus::SignedOut => None,
    }
}

/// Queued account statuses: student (`None` = signed out) tagged with
/// whether it was the temporary demo preview.
type PendingStatuses = Arc<Mutex<VecDeque<(Option<String>, bool)>>>;

/// Ordered signal carrying every account status to [`Core::follow_account`].
///
/// Statuses are queued, never coalesced to the latest: each transition has
/// teardown obligations (another student's sign-in forgets the last one,
/// sign-out stops the access watch), so dropping an intermediate status
/// because a newer one arrived while `on_account` was busy would skip that
/// forgetting entirely — e.g. A -> B -> signed-out coalesced to signed-out
/// leaves A's photo/settings in place for whoever signs in next, and
/// A -> signed-out -> A coalesced to A skips re-admission. Consecutive
/// duplicates are dropped, which bounds the queue to real transitions
/// (the account watch already dedups, this is belt and braces).
struct AccountSignal {
    /// Unread student statuses in order (`None` = signed out), each tagged
    /// at push time with whether it was the temporary demo preview. The tag
    /// must travel with the status: reading `is_demo_preview` when the
    /// queued status is finally processed misclassifies both ways — a
    /// preview DEMO processed after the preview exited (follow task busy)
    /// would run another-student teardown on the restored real student
    /// (photo/settings forgotten), and a real status queued before
    /// the preview entered would be skipped as preview. Shared with
    /// the follow task separately from `wake`: if the task held the whole
    /// signal it would hold a wake sender forever, the channel would never
    /// close, and the task would leak past the core's drop.
    pending: PendingStatuses,
    wake: async_channel::Sender<()>,
}

impl AccountSignal {
    fn push(&self, student: Option<String>, demo_preview: bool) {
        {
            let mut pending = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
            if pending.back() == Some(&(student.clone(), demo_preview)) {
                return;
            }
            pending.push_back((student, demo_preview));
        }
        #[expect(
            clippy::let_underscore_must_use,
            reason = "capacity-1 wake channel: Full means a wake is already queued, Closed means the core ended"
        )]
        let _ = self.wake.try_send(());
    }
}

/// The phase, and the task that follows the account ([`Core::follow_account`]).
pub(crate) struct Phase {
    now: Mutex<AppPhase>,
    accounts: OnceLock<Arc<AccountSignal>>,
    /// Weak handle to `Shared` so dropping `Core` cancels/pokes background coordinators without
    /// requiring `impl Drop for Core` (which would forbid `..core` test builders).
    shared: Option<Weak<Shared>>,
}

impl Default for Phase {
    fn default() -> Self {
        Self {
            now: Mutex::new(AppPhase::Booting),
            accounts: OnceLock::new(),
            shared: None,
        }
    }
}

impl Phase {
    pub(crate) fn for_shared(shared: &Arc<Shared>) -> Self {
        Self {
            now: Mutex::new(AppPhase::Booting),
            accounts: OnceLock::new(),
            shared: Some(Arc::downgrade(shared)),
        }
    }
}

impl Drop for Phase {
    fn drop(&mut self) {
        if let Some(shared) = self.shared.as_ref().and_then(Weak::upgrade) {
            shared.stop_renewal();
        }
    }
}

impl Core {
    #[cfg(test)]
    pub(crate) fn current_phase(&self) -> AppPhase {
        self.phase
            .now
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The phase after `event`, put in the shell under the lock so changes keep their order.
    pub(crate) fn step_phase(&self, event: SessionEvent) -> AppPhase {
        let mut phase = self
            .phase
            .now
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.step_phase_locked(&mut phase, event)
    }

    /// [`Self::step_phase`] with the phase lock already held, for callers
    /// whose check and transition must be one atomic step
    /// ([`Self::onboarding_done`]).
    fn step_phase_locked(&self, phase: &mut AppPhase, event: SessionEvent) -> AppPhase {
        let before = phase.clone();
        *phase = session_phase::next(before.clone(), event);
        if *phase != before {
            info!(phase = ?*phase, "app phase");
            self.events.shell.update(|view| view.phase = phase.clone());
        }
        // The setup page stays pending until done, so a restart on it opens
        // it again. Written while still holding the phase lock: releasing it
        // first let a concurrent `onboarding_done` (or sign-out) land between
        // the transition and this write, after which Pending overwrote Done
        // and the finished setup page reopened on the next launch. Lock
        // order phase -> settings -> shell; nothing under settings/shell
        // acquires the phase lock.
        // Never regress a finished setup to Pending (a stale `first_time`
        // picker can still route here after Done), and never write the real
        // student's settings from the demo preview, whose phase is driven
        // with `Setup::Done` precisely so `settings.json` stays untouched.
        if matches!(*phase, AppPhase::Onboarding { .. })
            && !matches!(before, AppPhase::Onboarding { .. })
            && self.setup() != Setup::Done
            && !self.is_demo_preview()
        {
            self.settings.set_even_if_not_saved(SettingChange::Setup {
                value: Setup::Pending,
            });
        }
        phase.clone()
    }

    /// The semester list or pick changed: the picker or the shell follows.
    /// Only demo/preview, whose bundle list is an actual choice
    /// ([`crate::semester_choice::pickable_for`]), can move the phase
    /// onto the picker; a real account never gates there — not on its
    /// sole fixed term, and not on a multi-row legacy/backup list with
    /// no pick either. Its shell stays up (degraded until discovery
    /// labels/picks the term behind entry).
    pub(crate) fn pick_changed(&self, state: &SemesterState) {
        let picked = crate::semester_choice::picked(state);
        let pickable =
            crate::semester_choice::pickable_for(state, self.is_demo() || self.is_demo_preview());
        // Setup is read under the phase lock, so the transition cannot act
        // on a value a concurrent `onboarding_done` has just replaced. In
        // the demo preview the pick is RAM-only: reading the real student's
        // setup there routed a forgotten-and-repicked demo semester through
        // Onboarding and persisted Pending into their `settings.json`, so
        // the preview counts as Done, as in `on_account`'s preview branch.
        let mut phase = self
            .phase
            .now
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let setup = if self.is_demo_preview() {
            Setup::Done
        } else {
            self.setup()
        };
        self.step_phase_locked(
            &mut phase,
            SessionEvent::PickChanged {
                picked,
                pickable,
                setup,
            },
        );
    }

    /// How far this install got with the setup page.
    fn setup(&self) -> Setup {
        self.settings().setup
    }

    /// Hands `status` to the task following the account, once the app follows it
    /// ([`Core::follow_account`]). Called under the account watch's lock, so statuses keep their
    /// order.
    pub(crate) fn account_heard(&self, status: &AccountStatus) {
        if let Some(accounts) = self.phase.accounts.get() {
            let student = student(status);
            let demo_preview = self.is_demo_preview_status(student.as_deref());
            accounts.push(student, demo_preview);
        }
    }

    /// Whether `student` signing in right now is the temporary demo preview
    /// (not a persistent demo sign-in, which replaces the saved account and
    /// does forget the last student). Sampled when the status is heard, for
    /// [`AccountSignal`]'s tag.
    fn is_demo_preview_status(&self, student: Option<&str>) -> bool {
        student.is_some_and(crate::demo::is_username) && self.is_demo_preview()
    }

    /// One account status: the phase moves at once. Another student's sign-in lets go of the
    /// last one's things first; then a student newly signed in keeps their forwarding, is
    /// proved, and has their saved pick read before the phase leaves `LoadingAccount`. Signing
    /// in as the same student again keeps it all.
    pub(crate) async fn on_account(self: Arc<Self>, student: Option<String>, demo_preview: bool) {
        // A preview status processed after the preview already exited (and
        // the restored account is not itself the demo) is stale whole: it
        // must not move the phase onto the demo either, or the shell sits
        // in the demo's picker/Ready over the restored student until their
        // own queued status runs. Their status is queued behind this one
        // and drives the phase from where exit left it.
        if demo_preview && !self.is_demo_preview() && !self.is_demo() {
            return;
        }
        let phase = self.step_phase(SessionEvent::Account {
            user: student.clone(),
        });
        let Some(student) = student else {
            self.stop_access_watch();
            return;
        };
        // Temporary demo preview (from InviteGate), as tagged when this
        // status was heard (see `AccountSignal`): do not wipe or overwrite
        // the saved student's settings/avatar/forwarding, and skip
        // Onboarding so `settings.json` stays untouched — even if the
        // preview has already exited by the time this queued status runs.
        if demo_preview {
            self.stop_access_watch();
            if matches!(phase, AppPhase::LoadingAccount { .. }) {
                let semesters = self.semester_read_cache(mint_flow_id("semesters.check"));
                self.step_phase(SessionEvent::AccountRead {
                    picked: crate::semester_choice::picked(&semesters),
                    // The demo bundle is a multi-option list: its picker stays.
                    pickable: crate::semester_choice::pickable_for(&semesters, true),
                    setup: Setup::Done,
                });
            }
            return;
        }
        if self.is_another_student(&student) {
            self.stop_access_watch();
            let flow = mint_flow_id("account.switch");
            #[expect(
                clippy::let_underscore_must_use,
                reason = "traced logs the outcome, and the switch can't fail"
            )]
            let _ = traced("account_switch", &flow, async {
                info!("another student signed in");
                self.forget_student(&flow).await;
                Ok::<_, CoreError>(())
            })
            .await;
            // The last student's Mailbox would keep sending this phone their OTPs.
            let core = self.clone();
            let leave = mint_flow_id("forwarding.leave");
            self.schedule
                .runtime
                .spawn(&leave.clone(), async move {
                    let _unattended = core.events.mark_unattended(leave.clone());
                    if let Err(error) = core.leave_old_forwarding(leave).await {
                        warn!(error = error.kind(), "old addresses not left");
                    }
                })
                .detach();
        }
        // Forced in memory: if the persist fails, `is_another_student` must
        // still compare against this student, not the forgotten last one.
        self.settings.set_even_if_not_saved(SettingChange::Student {
            value: Some(student.clone()),
        });
        if !matches!(phase, AppPhase::LoadingAccount { .. }) {
            return;
        }
        self.run_access_gate(student).await;
    }

    /// Finishes admitting a signed-in student past `LoadingAccount` / `InviteGate`: starts
    /// forwarding keep, optional background proof, and reads the saved semester pick to move
    /// `AppPhase` on. A real account enters directly (`Onboarding` / `Ready`) — MasterSoft
    /// fixes the current term, so there is no semester to choose; with no pick yet, term
    /// discovery refreshes in the background and its outcome leaves the degraded shell up,
    /// never a picker trap. Only the demo account's bundle list, with an actual choice and
    /// no pick, lands on `PickingSemester`; a real account's multi-row list never does.
    pub(crate) fn admit_account(self: &Arc<Self>, run_background_proof: bool) {
        // While the session is likely live; the address may have moved, so the app reads it again.
        let core = self.clone();
        let keep = mint_flow_id("forwarding.keep");
        self.schedule
            .runtime
            .spawn(&keep.clone(), async move {
                if let Err(error) = core.keep_forwarding(keep).await {
                    warn!(error = error.kind(), "forwarding not kept");
                }
                core.platform_cleanup(PlatformCleanup::MailSourcesChanged);
            })
            .detach();
        if run_background_proof && let Some(system) = self.shared.system.clone() {
            let core = self.clone();
            let prove = mint_flow_id("account.prove_background");
            self.schedule
                .runtime
                .spawn(&prove.clone(), async move {
                    if let Err(error) = core.prove_in_background(prove, system.connectivity()).await
                    {
                        info!(error = error.kind(), "background proof not done");
                    }
                })
                .detach();
        }
        let semesters = self.semester_read_cache(mint_flow_id("semesters.check"));
        let picked = crate::semester_choice::picked(&semesters);
        self.step_phase(SessionEvent::AccountRead {
            picked,
            pickable: crate::semester_choice::pickable_for(
                &semesters,
                self.is_demo() || self.is_demo_preview(),
            ),
            setup: self.setup(),
        });
        // No pick on a real account: discover the fixed current term behind
        // entry (it auto-picks on success). Not the demo — its list is the
        // bundle's, refreshed by its picker/settings — and not when a pick
        // is already held. Naming no term answers empty (state settles,
        // shell stays); only an auth failure lands as `Failed`/stale.
        // Either way the phase does not move.
        if !picked && !self.is_demo() && !self.is_demo_preview() {
            let core = self.clone();
            let discover = mint_flow_id("semesters.discover");
            self.schedule
                .runtime
                .spawn(&discover.clone(), async move {
                    core.semester_refresh(discover, "admit".into()).await;
                })
                .detach();
        }
        // Warm sealed Backup state after `AppPhase` leaves `LoadingAccount` so Keystore decrypt
        // never blocks cold startup or the single async runtime worker ahead of the first frame.
        self.schedule_backup_warm();
    }

    /// Whether `username` signing in replaces the student whose things are kept.
    /// Student-bound fields with no recorded student are a previous
    /// student's remnants too (their `Student` persist failed, a later
    /// avatar persist succeeded, then the process died):
    /// keying the forgetting only on `student` let whoever signed in
    /// next inherit that photo and Wrapped state. Forgetting
    /// is the safe side even if it is the same student returning.
    pub(crate) fn is_another_student(&self, username: &str) -> bool {
        let settings = self.settings();
        match &settings.student {
            Some(last) => !last.eq_ignore_ascii_case(username),
            // Every field `ForgetStudent` clears, not just the obvious
            // identity ones: an orphan `inspect_traffic`/`developer_enabled`
            // (or live/class/calendar/assistant surface, background sync,
            // sync health) left by a failed `Student` persist must not be
            // inherited by whoever signs in next either.
            None => {
                settings.avatar_path.is_some()
                    || !settings.wrapped_seen.is_empty()
                    || !settings.wrapped_hide_grades.is_empty()
                    || settings.wrapped_hide_name
                    || settings.background_sync
                    || settings.live_updates
                    || !settings.live_updates_off.is_empty()
                    || settings.class_mode
                    || settings.calendar_sync
                    || settings.assistant
                    || settings.storage_note_seen
                    || settings.developer_enabled
                    || settings.inspect_traffic
                    || settings.sync_health != SyncHealth::OK
            }
        }
    }

    /// The student who signed out or was replaced: their running page fetches
    /// end (not over the login screen, not into the next account), then
    /// their photo and setup (sync, Wrapped); the app drops what it
    /// shows of them and reschedules sync. The new student's ERP cookies are already in place on
    /// a switch, so cookies are [`Core::sign_out`]'s alone.
    pub(crate) async fn forget_student(&self, flow: &str) {
        // Their password leaves memory with them, not at process death.
        self.shared.sealed.clear();
        self.cancel_fetches(flow.to_owned());
        // The legacy Gmail OTP source is gone, but a sealed grant an older
        // build left on this phone must not outlive the student it belonged
        // to. Best effort, logged either way it ends.
        if let Some(secrets) = &self.shared.secrets {
            if let Err(error) = secrets.remove("gmail".into()) {
                warn!(%error, "legacy gmail secret not removed");
            }
        } else if let Err(error) = self.shared.fs.remove_file(&self.at("gmail.sealed"))
            && error.kind() != io::ErrorKind::NotFound
        {
            warn!(%error, "legacy gmail secret file not removed");
        }
        self.push_forwarding();
        span("forget_student", flow).in_scope(|| {
            // Re-confine at the delete site, whatever is in memory: only a bare
            // `avatar-<millis>.webp|.png` under the data dir is ever removed, never
            // the stored string as a path (a tampered/restored `settings.json` could
            // otherwise aim this at `settings.json` itself). Joining `dir` also fixes
            // iOS, whose bare name previously resolved against the working directory.
            if let Some(photo) = confined_avatar_path(self.settings().avatar_path) {
                match self.shared.fs.remove_file(&self.dir.join(&photo)) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        warn!(%error, "photo not removed");
                    }
                    _ => {}
                }
            }
            self.settings
                .set_even_if_not_saved(SettingChange::ForgetStudent);
        });
        self.platform_cleanup(PlatformCleanup::StudentForgotten);
        self.platform_cleanup(PlatformCleanup::RescheduleBackgroundSync);
    }

    /// Asks the platform for `kind`; a throw there is logged and stops here.
    pub(crate) fn platform_cleanup(&self, kind: PlatformCleanup) {
        let Some(system) = &self.shared.system else {
            return;
        };
        if catch_unwind(AssertUnwindSafe(|| system.on_platform_cleanup(kind))).is_err() {
            warn!(?kind, "platform cleanup failed");
        }
    }
}

impl Core {
    /// Follows who is signed in for the life of the core, from the app's screens (another
    /// student signs in only there), starting with the status now: the phase moves, and
    /// [`Core::on_account`] runs for each status in order. Later calls do nothing.
    pub fn follow_account(self: Arc<Self>, flow: String) {
        span("follow_account", &flow).in_scope(|| {
            let watch = self
                .shared
                .account_watch
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if self.phase.accounts.get().is_some() {
                return;
            }
            let (wake_tx, wake_rx) = async_channel::bounded(1);
            let signal = Arc::new(AccountSignal {
                pending: Arc::new(Mutex::new(VecDeque::new())),
                wake: wake_tx,
            });
            if let Some(status) = &watch.heard {
                let student = student(status);
                let demo_preview = self.is_demo_preview_status(student.as_deref());
                signal.push(student, demo_preview);
            }
            // Publish before spawning, still under the watch lock that
            // `account_heard` is called with, so no status can slip between
            // the initial push and the signal becoming visible. The task
            // holds only `pending`, never the wake sender (see
            // `AccountSignal`), so dropping the core closes the channel and
            // ends the task instead of leaking it.
            let pending = signal.pending.clone();
            #[expect(
                clippy::let_underscore_must_use,
                reason = "set under the watch's lock, after checking it was empty"
            )]
            let _ = self.phase.accounts.set(signal);
            let me = Arc::downgrade(&self);
            self.schedule
                .runtime
                .spawn(&flow, async move {
                    while wake_rx.recv().await.is_ok() {
                        loop {
                            let next = pending
                                .lock()
                                .unwrap_or_else(PoisonError::into_inner)
                                .pop_front();
                            let Some((student, demo_preview)) = next else {
                                break;
                            };
                            let Some(core) = me.upgrade() else { return };
                            // One panicking status must not kill the only
                            // task that forgets a replaced student: every
                            // later switch would skip its teardown and the
                            // last student's things would stay for the next.
                            if AssertUnwindSafe(core.on_account(student, demo_preview))
                                .catch_unwind()
                                .await
                                .is_err()
                            {
                                warn!("account status handling failed");
                            }
                        }
                    }
                })
                .detach();
        });
    }

    /// The student finished the setup page: it won't open again, and the shell follows.
    /// A stale call outside `Onboarding` (double tap racing sign-out, a
    /// replayed FFI call while picking/signed out) is a no-op: persisting
    /// Done there would skip the setup page for a student who never saw it.
    pub fn onboarding_done(&self, flow: String) {
        span("onboarding_done", &flow).in_scope(|| {
            // Check, transition and persist under the phase lock: releasing
            // it between the check and the transition let a concurrent
            // account switch land first, after which this stale call moved
            // the *next* student Onboarding -> Ready and persisted Done for
            // a setup page they never saw. Lock order phase -> settings ->
            // shell, as in `step_phase_locked`.
            let mut phase = self
                .phase
                .now
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if self.is_demo_preview() || !matches!(*phase, AppPhase::Onboarding { .. }) {
                return;
            }
            let now = self.step_phase_locked(&mut phase, SessionEvent::OnboardingDone);
            if !matches!(now, AppPhase::Ready { .. }) {
                return;
            }
            // Transition first, then persist: a crash between them reopens
            // the setup page instead of skipping it unseen. (Not merely
            // "now Ready": demo preview is Ready with setup untouched, and
            // a stale call there must not write settings at all.)
            info!("onboarding done");
            self.settings
                .set_even_if_not_saved(SettingChange::Setup { value: Setup::Done });
        });
    }
}
