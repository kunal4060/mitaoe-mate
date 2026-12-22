//! The OTP sheet's entry: a 3-minute countdown per code, after which it is expired and Resend
//! unlocks; what VTOP's answer to a submit or resend does; which auto-filled codes are worth trying; and whether an accepted code was typed by hand while
//! forwarding is the pick. Transitions are pure ([`next`]); [`OtpEntry`] drives them, ticks on
//! the [`Runtime`] and tells the sheet each state ([`OtpEntryListener`]). Its auto-fill
//! ([`OtpEntry::autofill`]) watches the source in use and puts each code worth trying in the
//! field ([`AutofillStep`]). The sheet keeps only the code being typed and whether it is
//! collapsed.

use std::collections::{HashSet, VecDeque};
use std::mem::DropGuard;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use tracing::{info, warn};

use super::autofill::{PullError, Wake};
use crate::Core;
use crate::host::PlatformCleanup;
use crate::sync::{flow_id, log};
use vmate_domain::gmail::GmailOtp;
use vmate_domain::policy::otp_autofill::{OTP_LIFETIME_S, SINCE_SLACK_S};
use vmate_domain::policy::problem::Problem;
use vmate_domain::policy::problem::{CoreError, OtpRejection};
use vmate_domain::policy::settings_rows::{OtpSource, TunableKey};
pub use vmate_domain::shell::{AutofillStep, OtpEntryView};
use vtop_client::inputs::{OTP_MAX_LEN, OtpCode};

#[expect(clippy::cast_possible_truncation, reason = "three minutes fit a u32")]
const LIFETIME_S: u32 = OTP_LIFETIME_S as u32;
const RECONNECT_GMAIL: &str = "Reconnect Gmail in Settings → OTP auto-fill";
/// One look at the mail may take this long.
const PULL_TIMEOUT_MS: u64 = 8_000;
const DEFAULT_MESSAGE: &str = "VTOP sent a verification code to your registered email.";
const EXPIRED_MESSAGE: &str = "The code expired. Ask for a new one to continue.";
const RESENT_MESSAGE: &str = "VTOP sent a new code to your registered email.";

/// [`LIFETIME_S`], for the sheet's progress bar.
pub fn otp_lifetime_secs() -> u32 {
    LIFETIME_S
}

/// Whether `code` (after trimming surrounding whitespace) is a valid VTOP OTP.
pub fn otp_code_is_valid(code: String) -> bool {
    OtpCode::is_valid(code.trim())
}

/// Maximum accepted length of a VTOP security OTP.
#[expect(clippy::cast_possible_truncation, reason = "OTP_MAX_LEN is 64")]
pub fn otp_code_max_len() -> u32 {
    OTP_MAX_LEN as u32
}

/// Returns a trimmed clipboard string when it looks like a VTOP OTP code.
pub fn otp_clipboard_candidate(raw: String) -> Option<String> {
    vmate_domain::policy::otp_autofill::clipboard_otp_candidate(&raw)
}

/// `Debug` hides the code being submitted.
#[derive(Clone, PartialEq, Eq)]
enum Phase {
    Active {
        remaining: u32,
    },
    /// `code` is with VTOP.
    Submitting {
        remaining: u32,
        code: String,
    },
    Expired,
    Resending,
    Done,
}

impl std::fmt::Debug for Phase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Active { remaining } => f
                .debug_struct("Active")
                .field("remaining", remaining)
                .finish(),
            Self::Submitting { remaining, .. } => f
                .debug_struct("Submitting")
                .field("remaining", remaining)
                .field("code", &"[REDACTED]")
                .finish(),
            Self::Expired => f.write_str("Expired"),
            Self::Resending => f.write_str("Resending"),
            Self::Done => f.write_str("Done"),
        }
    }
}

/// One prompt's state, across its resent codes. `Debug` shows only how many
/// codes were rejected/auto-filled, never the codes.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    phase: Phase,
    message: String,
    error: Option<String>,
    /// When the current code was mailed (unix seconds); auto-fill reads mail from then on.
    issued_at: u64,
    round: u32,
    /// Auto-fill is in use: the first round expiring asks VTOP for a new code once.
    autofill: bool,
    auto_resent: bool,
    /// Codes VTOP turned down: auto-fill skips them.
    rejected: HashSet<String>,
    /// Codes auto-fill put in: an accepted code not in here was typed by hand.
    autofilled: HashSet<String>,
    /// The source auto-fill watches this round.
    watching: Option<OtpSource>,
    /// What filled in the code, or what is watched for it, for the sheet.
    source: Option<String>,
}

impl std::fmt::Debug for Entry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entry")
            .field("phase", &self.phase)
            .field("message", &self.message)
            .field("error", &self.error)
            .field("issued_at", &self.issued_at)
            .field("round", &self.round)
            .field("autofill", &self.autofill)
            .field("auto_resent", &self.auto_resent)
            .field("rejected_count", &self.rejected.len())
            .field("autofilled_count", &self.autofilled.len())
            .field("watching", &self.watching)
            .field("source", &self.source)
            .finish()
    }
}

pub(crate) enum Event {
    /// A second passed.
    Tick,
    Submit {
        code: String,
    },
    /// VTOP took the code; `forwarding_in_use`: forwarded mail is the
    /// source auto-fill is actually reading (not merely the saved pick,
    /// which the forwarding feature flag or a Gmail connection can
    /// override — see `Core::autofill_state`).
    Accepted {
        forwarding_in_use: bool,
    },
    Rejected {
        reason: String,
        expired: bool,
    },
    /// Offline or VTOP down: the prompt stays open with `message`.
    Unreachable {
        message: String,
    },
    /// Anything else went wrong: the caller is told; the prompt is as before.
    Failed,
    Resend,
    /// None: signing in afresh needed no code, so there is no newer mail to wait for.
    Resent {
        sent_at: Option<u64>,
    },
    ResendFailed {
        message: String,
    },
    /// Auto-fill found `code` in the mail, looking for round `round`'s code: a look
    /// that was in flight while a resend/reissue moved the entry to a newer round
    /// must not fill the old round's code into it.
    Found {
        code: String,
        round: u32,
    },
    /// This round's auto-fill: the source in use, or none (`gmail_reconnect`: Gmail is the
    /// pick but needs reconnecting).
    Autofill {
        source: Option<OtpSource>,
        gmail_reconnect: bool,
    },
    /// This round's auto-fill stopped watching.
    Unwatched,
    /// Auto-fill stopped: the grant was revoked, or forwarding is off.
    AutofillFailed {
        message: String,
    },
    /// A fresh sign-in under the same prompt mailed a code at `issued_at`.
    Reissued {
        issued_at: u64,
    },
    /// The countdown (re)starts at `now` (unix seconds): the remaining time
    /// is the code's lifetime from `issued_at`, not a fresh lifetime from
    /// whenever the sheet happened to open.
    Sync {
        now: u64,
    },
}

/// `Debug` hides the code `Submit` carries.
#[derive(Clone, PartialEq, Eq)]
pub(crate) enum Effect {
    None,
    /// Send `code` to VTOP.
    Submit(String),
    /// Ask VTOP for a new code.
    Resend,
    /// Put the found code in the field.
    Fill,
    /// A code typed by hand was accepted with forwarding as the pick: the sheet suggests a look at
    /// the filter for the round VTOP issued at `at`.
    NoteTyped {
        at: u64,
    },
}

impl std::fmt::Debug for Effect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::None => f.write_str("None"),
            Self::Submit(_) => f.debug_tuple("Submit").field(&"[REDACTED]").finish(),
            Self::Resend => f.write_str("Resend"),
            Self::Fill => f.write_str("Fill"),
            Self::NoteTyped { at } => f.debug_struct("NoteTyped").field("at", at).finish(),
        }
    }
}

impl Entry {
    fn new(message: &str, issued_at: u64) -> Self {
        let message = message.trim();
        Self {
            phase: Phase::Active {
                remaining: LIFETIME_S,
            },
            message: if message.is_empty() {
                DEFAULT_MESSAGE
            } else {
                message
            }
            .to_owned(),
            error: None,
            issued_at,
            round: 0,
            autofill: false,
            auto_resent: false,
            rejected: HashSet::new(),
            autofilled: HashSet::new(),
            watching: None,
            source: None,
        }
    }

    fn remaining(&self) -> u32 {
        match self.phase {
            Phase::Active { remaining } | Phase::Submitting { remaining, .. } => remaining,
            Phase::Expired | Phase::Resending | Phase::Done => 0,
        }
    }

    fn will_auto_resend(&self) -> bool {
        self.autofill && !self.auto_resent
    }

    /// Lands on Expired; the first time with auto-fill in use, asks for a new code.
    fn expire(&mut self) -> Effect {
        self.phase = Phase::Expired;
        if self.will_auto_resend() {
            self.auto_resent = true;
            info!("otp auto-resend after expiry");
            self.phase = Phase::Resending;
            return Effect::Resend;
        }
        Effect::None
    }

    /// Out of Submitting without VTOP taking the code.
    fn settle(&mut self) -> Effect {
        match self.remaining() {
            0 => self.expire(),
            remaining => {
                self.phase = Phase::Active { remaining };
                Effect::None
            }
        }
    }

    fn view(&self) -> OtpEntryView {
        OtpEntryView {
            remaining: self.remaining(),
            submitting: matches!(self.phase, Phase::Submitting { .. }),
            resending: self.phase == Phase::Resending,
            can_resend: self.phase == Phase::Expired,
            takes_code: matches!(self.phase, Phase::Active { .. } | Phase::Expired),
            done: self.phase == Phase::Done,
            will_auto_resend: self.will_auto_resend(),
            message: self.message.clone(),
            error: self.error.clone(),
            issued_at: self.issued_at,
            round: self.round,
            source: self.source.clone(),
        }
    }
}

/// `entry` after `event`, and what the driver does next.
pub(crate) fn next(mut entry: Entry, event: Event) -> (Entry, Effect) {
    let effect = match event {
        Event::Tick => match entry.phase {
            Phase::Active { remaining } if remaining <= 1 => {
                info!("otp expired");
                entry.message = EXPIRED_MESSAGE.into();
                entry.error = Some("This code has expired.".into());
                entry.expire()
            }
            Phase::Active { remaining } => {
                entry.phase = Phase::Active {
                    remaining: remaining - 1,
                };
                Effect::None
            }
            Phase::Submitting {
                remaining,
                ref code,
            } => {
                let remaining = remaining.saturating_sub(1);
                if remaining == 0 {
                    info!("otp expired");
                    entry.message = EXPIRED_MESSAGE.into();
                }
                entry.phase = Phase::Submitting {
                    remaining,
                    code: code.clone(),
                };
                Effect::None
            }
            Phase::Expired | Phase::Resending | Phase::Done => Effect::None,
        },
        Event::Submit { code } => {
            let trimmed = code.trim();
            match entry.phase {
                Phase::Active { .. } | Phase::Expired if OtpCode::is_valid(trimmed) => {
                    let code = trimmed.to_owned();
                    entry.phase = Phase::Submitting {
                        remaining: entry.remaining(),
                        code: code.clone(),
                    };
                    entry.error = None;
                    Effect::Submit(code)
                }
                _ => Effect::None,
            }
        }
        Event::Accepted { forwarding_in_use } => {
            match std::mem::replace(&mut entry.phase, Phase::Done) {
                Phase::Submitting { code, .. }
                    if forwarding_in_use && !entry.autofilled.contains(&code) =>
                {
                    info!("otp typed while forwarding");
                    Effect::NoteTyped {
                        at: entry.issued_at,
                    }
                }
                _ => Effect::None,
            }
        }
        // A late answer for a code no longer with VTOP (already accepted, or
        // settled by an earlier answer) must not resurrect a Done/Expired
        // entry into Resending or overwrite its state.
        Event::Rejected { .. } | Event::Unreachable { .. } | Event::Failed
            if !matches!(entry.phase, Phase::Submitting { .. }) =>
        {
            Effect::None
        }
        Event::Rejected { reason, expired } => {
            if let Phase::Submitting { code, .. } = &entry.phase {
                entry.rejected.insert(code.clone());
            }
            let reason = reason.trim();
            entry.error = Some(if reason.is_empty() {
                "VTOP didn't accept this code.".into()
            } else {
                reason.into()
            });
            if expired {
                entry.message = EXPIRED_MESSAGE.into();
                entry.expire()
            } else {
                entry.settle()
            }
        }
        Event::Unreachable { message } => {
            entry.error = Some(message);
            entry.settle()
        }
        Event::Failed => entry.settle(),
        Event::Resend if entry.phase == Phase::Expired => {
            entry.phase = Phase::Resending;
            entry.error = None;
            Effect::Resend
        }
        Event::Resend => Effect::None,
        // Only a resend this entry asked for lands: a duplicate/stale answer
        // must not reset the countdown or round of a live (or Done) code.
        Event::Resent { .. } | Event::ResendFailed { .. } if entry.phase != Phase::Resending => {
            Effect::None
        }
        Event::Resent { sent_at } => {
            match sent_at {
                Some(at) => {
                    entry.issued_at = at;
                    entry.message = RESENT_MESSAGE.into();
                    entry.phase = Phase::Active {
                        remaining: LIFETIME_S,
                    };
                    entry.round = entry.round.saturating_add(1);
                }
                // No code was mailed (already signed in, or signing in
                // afresh needed none): claiming a new code with a fresh
                // countdown is false, and Sync against the old
                // `issued_at` would expire it a second later anyway.
                None => entry.phase = Phase::Done,
            }
            entry.error = None;
            Effect::None
        }
        Event::ResendFailed { message } => {
            entry.error = Some(message);
            entry.phase = Phase::Expired;
            Effect::None
        }
        Event::Found { code, round } => {
            // Trimmed like a submitted code, so the rejected/auto-filled
            // sets compare the same spelling; a found string that is not
            // code-shaped at all (parser junk from the mail) is not worth
            // filling into the sheet.
            let code = code.trim().to_owned();
            let fresh = round == entry.round
                && OtpCode::is_valid(&code)
                && !entry.rejected.contains(&code)
                && !entry.autofilled.contains(&code);
            // Not while Resending: a code found then is the old round's, and
            // filling it invites submitting a code VTOP is replacing.
            let live = !matches!(
                entry.phase,
                Phase::Submitting { .. } | Phase::Resending | Phase::Done
            );
            if fresh && live {
                entry.autofilled.insert(code);
                if let Some(source) = entry.watching {
                    entry.source = Some(format!("From your {}", from(source)));
                }
                Effect::Fill
            } else {
                Effect::None
            }
        }
        Event::Autofill {
            source,
            gmail_reconnect,
        } => {
            // A watch starting after acceptance must not put a
            // "Watching…" line back on a done entry.
            if entry.phase == Phase::Done {
                return (entry, Effect::None);
            }
            entry.autofill = source.is_some();
            entry.watching = source;
            match source {
                Some(source) => entry.source = Some(format!("Watching your {}…", from(source))),
                None if gmail_reconnect => entry.source = Some(RECONNECT_GMAIL.into()),
                // No source this round: last round's "Watching…"/"From…"
                // must not stay up claiming mail is still followed.
                None => entry.source = None,
            }
            Effect::None
        }
        Event::Unwatched => {
            entry.watching = None;
            entry.source = None;
            Effect::None
        }
        Event::AutofillFailed { message } => {
            if entry.phase != Phase::Done {
                entry.error = Some(message);
            }
            Effect::None
        }
        Event::Reissued { issued_at } => {
            // A genuinely newer code under the same prompt is a new round:
            // fresh countdown/message, no stale error. A stale or duplicate
            // notice (issued_at not newer) and a Done entry stay as they are,
            // so out-of-order calls cannot extend or resurrect a code.
            if entry.phase != Phase::Done && issued_at > entry.issued_at {
                entry.issued_at = issued_at;
                entry.message = RESENT_MESSAGE.into();
                entry.error = None;
                entry.round = entry.round.saturating_add(1);
                entry.phase = match entry.phase {
                    Phase::Submitting { code, .. } => Phase::Submitting {
                        remaining: LIFETIME_S,
                        code,
                    },
                    _ => Phase::Active {
                        remaining: LIFETIME_S,
                    },
                };
            }
            Effect::None
        }
        Event::Sync { now } => {
            // Only ever shorten: a code issued in the future (VTOP's clock
            // ahead) or an unknown `issued_at` (0) keeps the countdown it
            // has, and an already-expired code lands on one second so the
            // next tick expires it through the usual path (auto-resend
            // included) instead of this event having to ask for a code.
            let remaining = entry.remaining();
            if entry.issued_at > 0 && remaining > 0 {
                let left = entry
                    .issued_at
                    .saturating_add(OTP_LIFETIME_S)
                    .saturating_sub(now);
                let left = u32::try_from(left)
                    .unwrap_or(u32::MAX)
                    .min(LIFETIME_S)
                    .clamp(1, remaining);
                entry.phase = match entry.phase {
                    Phase::Submitting { code, .. } => Phase::Submitting {
                        remaining: left,
                        code,
                    },
                    Phase::Active { .. } => Phase::Active { remaining: left },
                    phase => phase,
                };
            }
            Effect::None
        }
    };
    (entry, effect)
}

/// Where auto-fill looks, for the sheet.
fn from(source: OtpSource) -> &'static str {
    match source {
        OtpSource::Forwarding => "forwarded mail",
        OtpSource::Gmail => "Gmail",
    }
}

/// Told every state of the entry, on Rust's threads.
pub trait OtpEntryListener: Send + Sync {
    fn on_entry(&self, view: OtpEntryView);
    fn on_autofill(&self, step: AutofillStep);
}

/// Entry state plus an ordered FIFO delivery queue so concurrent `apply()` calls never deliver
/// [`OtpEntryView`] snapshots out of order after dropping the mutex.
struct EntryState {
    entry: Entry,
    pending: VecDeque<OtpEntryView>,
    delivering: bool,
}

/// One OTP prompt's entry, for VTOP's `message` and the code mailed at `issued_at`.
pub struct OtpEntry {
    me: Weak<Self>,
    entry: Mutex<EntryState>,
    listener: Arc<dyn OtpEntryListener>,
    countdown: Mutex<Option<async_executor::Task<()>>>,
    /// Bumped on every start/stop: a countdown task replaced while it was
    /// already awake must not tick the new round a second time.
    countdown_gen: Mutex<u64>,
    /// Flow passed to [`OtpEntry::start`], remembered so a manual resend after `Phase::Expired`
    /// resumes the 1s countdown.
    countdown_flow: Mutex<Option<String>>,
    autofill: Mutex<Option<async_executor::Task<()>>>,
    /// Bumped on every autofill/stop: a watch replaced mid-pull must not
    /// fill the new round with the old round's code or end it.
    autofill_gen: Mutex<u64>,
    /// The Gmail message auto-fill last found, tidied once VTOP takes its code.
    gmail: Mutex<Option<GmailOtp>>,
}

impl OtpEntry {
    pub fn new(message: String, issued_at: u64, listener: Arc<dyn OtpEntryListener>) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            entry: Mutex::new(EntryState {
                entry: Entry::new(&message, issued_at),
                pending: VecDeque::new(),
                delivering: false,
            }),
            listener,
            countdown: Mutex::new(None),
            countdown_gen: Mutex::new(0),
            countdown_flow: Mutex::new(None),
            autofill: Mutex::new(None),
            autofill_gen: Mutex::new(0),
            gmail: Mutex::new(None),
        })
    }

    pub fn view(&self) -> OtpEntryView {
        self.lock().entry.view()
    }

    fn bump_gen(counter: &Mutex<u64>) -> u64 {
        let mut generation = counter.lock().unwrap_or_else(PoisonError::into_inner);
        *generation = generation.saturating_add(1);
        *generation
    }

    fn gen_current(counter: &Mutex<u64>, generation: u64) -> bool {
        *counter.lock().unwrap_or_else(PoisonError::into_inner) == generation
    }

    /// Bumps `counter`, spawns its task and installs it in `slot` as one
    /// step under the slot lock. Bump-then-spawn-then-store unlocked lets
    /// two concurrent starts interleave so the older start stores last:
    /// it cancels the newer task (dropping its handle) while its own
    /// generation is already stale, leaving no countdown/autofill running.
    /// The replaced handle drops after the lock, so cancelling it cannot
    /// run destructors under the slot lock.
    fn install(
        slot: &Mutex<Option<async_executor::Task<()>>>,
        counter: &Mutex<u64>,
        spawn: impl FnOnce(u64) -> async_executor::Task<()>,
    ) {
        let old = {
            let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
            let generation = Self::bump_gen(counter);
            slot.replace(spawn(generation))
        };
        drop(old);
    }

    /// [`Self::install`]'s counterpart: bump and take under the slot lock,
    /// so a `stop` racing a start cannot take the new task while leaving
    /// its generation current (or bump past a task it never took).
    fn uninstall(slot: &Mutex<Option<async_executor::Task<()>>>, counter: &Mutex<u64>) {
        let old = {
            let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
            Self::bump_gen(counter);
            slot.take()
        };
        drop(old);
    }

    /// Starts the countdown on `core`'s shared runtime; an auto-resend goes to `core` in flow
    /// `flow`. Later calls restart it. Stops on [`OtpEntry::stop`], `Phase::Done`, `Phase::Expired`,
    /// or once the sheet lets go of the entry.
    pub fn start(self: Arc<Self>, core: Arc<Core>, flow: String) {
        // A first start (or one after `stop`) syncs the countdown to the
        // code's age: the sheet may open well after VTOP mailed it. The
        // restart after a manual resend keeps its flow, so it is not
        // synced against the previous round's `issued_at`.
        let first = {
            let mut countdown_flow = self
                .countdown_flow
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let first = countdown_flow.is_none();
            *countdown_flow = Some(flow.clone());
            first
        };
        if first
            && let Ok(now) = u64::try_from(core.shared.runtime.clock().now_ms() / 1000)
            && now > 0
        {
            self.apply(Event::Sync { now });
        }
        let entry = Arc::downgrade(&self);
        let runtime = core.shared.runtime.clone();
        let clock = runtime.clock().clone();
        Self::install(&self.countdown, &self.countdown_gen, move |generation| {
            runtime.spawn(&flow.clone(), async move {
                loop {
                    {
                        let Some(entry) = Weak::upgrade(&entry) else {
                            return;
                        };
                        if !Self::gen_current(&entry.countdown_gen, generation)
                            || matches!(entry.phase(), Phase::Done | Phase::Expired)
                        {
                            return;
                        }
                    }
                    clock.sleep(1000).await;
                    let Some(entry) = Weak::upgrade(&entry) else {
                        return;
                    };
                    if !Self::gen_current(&entry.countdown_gen, generation) {
                        return;
                    }
                    if entry.apply(Event::Tick) == Effect::Resend {
                        entry.resent(&core, &flow).await;
                    }
                    // Ticks count sleeps, not wall time: a frozen/backgrounded
                    // app (or a slow listener) would otherwise show minutes
                    // left on a code VTOP already expired, with Resend locked.
                    // Sync after the tick only ever shortens to the code's
                    // true age, so an on-time tick is unchanged.
                    if let Ok(now) = u64::try_from(clock.now_ms() / 1000)
                        && now > 0
                    {
                        entry.apply(Event::Sync { now });
                    }
                    if matches!(entry.phase(), Phase::Done | Phase::Expired) {
                        return;
                    }
                }
            })
        });
    }

    /// Stops the countdown and auto-fill.
    pub fn stop(&self) {
        Self::uninstall(&self.countdown, &self.countdown_gen);
        Self::uninstall(&self.autofill, &self.autofill_gen);
        self.countdown_flow
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
    }

    /// Submits `code` in flow `flow`: true once VTOP accepts it; false when it turned it down,
    /// couldn't be reached, or the code can't be sent now. Any other error is the caller's.
    pub async fn submit(
        &self,
        core: Arc<Core>,
        flow: String,
        code: String,
    ) -> Result<bool, CoreError> {
        let code = code.trim().to_owned();
        if self.apply(Event::Submit { code: code.clone() }) != Effect::Submit(code.clone()) {
            return Ok(false);
        }
        let (event, result) = match core.submit_otp(flow.clone(), code.clone()).await {
            Ok(()) => {
                info!("otp accepted");
                // Only the accepted code's mail is taken for tidy-up: a
                // stored mail for a different (filled but not used) code
                // stays recorded instead of being dropped untidied.
                let filled = {
                    let mut gmail = self
                        .gmail
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if gmail.as_ref().is_some_and(|otp| otp.code == code) {
                        gmail.take()
                    } else {
                        None
                    }
                };
                if let Some(otp) = filled {
                    // Gmail clean-up runs after the prompt has closed.
                    let (tidy, flow) = (core.clone(), flow.clone());
                    core.shared
                        .runtime
                        .spawn(
                            &flow.clone(),
                            async move { tidy.gmail_tidy_up(flow, otp).await },
                        )
                        .detach();
                }
                let forwarding_in_use =
                    core.autofill_state(&flow).in_use() == Some(OtpSource::Forwarding);
                let accepted = Event::Accepted { forwarding_in_use };
                if let Effect::NoteTyped { at } = self.apply(accepted) {
                    core.note_typed_otp(flow, i64::try_from(at).unwrap_or(0));
                }
                return Ok(true);
            }
            Err(CoreError::OtpRejected { kind, reason }) => {
                info!(?kind, "otp rejected");
                let expired = kind == OtpRejection::Expired;
                (Event::Rejected { reason, expired }, Ok(false))
            }
            Err(error @ (CoreError::Offline | CoreError::VtopUnavailable { .. })) => {
                let message = Problem::of(&error, &flow, true).message;
                (Event::Unreachable { message }, Ok(false))
            }
            Err(error) => (Event::Failed, Err(error)),
        };
        // Expired meanwhile with auto-fill in use: the first such round asks for a new code.
        if self.apply(event) == Effect::Resend {
            self.resent(&core, &flow).await;
        }
        result
    }

    /// Asks VTOP for a new code in flow `flow`; true once it sent one.
    pub async fn resend(&self, core: Arc<Core>, flow: String) -> bool {
        if self.apply(Event::Resend) != Effect::Resend {
            return false;
        }
        let ok = self.resent(&core, &flow).await;
        if ok {
            let start_flow = self
                .countdown_flow
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            if let (Some(start_flow), Some(this)) = (start_flow, self.me.upgrade()) {
                this.start(core, start_flow);
            }
        }
        ok
    }

    /// Fills in the code by itself from the auto-fill in use: the forwarded OTP (flow
    /// `forwarding.poll`) or VTOP's mail in Gmail (flow `gmail.poll`), with lines to `src`. It
    /// looks every [`TunableKey::OtpPoll`] while the code is live (each look at most
    /// [`PULL_TIMEOUT_MS`]) and tells the sheet each code worth trying ([`AutofillStep`]). Call
    /// it for each round; it replaces the last round's, and [`OtpEntry::stop`] stops it.
    pub fn autofill(self: Arc<Self>, core: Arc<Core>, src: String) {
        let runtime = core.shared.runtime.clone();
        let entry = Arc::downgrade(&self);
        Self::install(&self.autofill, &self.autofill_gen, move |generation| {
            runtime.spawn(&src.clone(), watch(entry, core, src, generation))
        });
    }

    /// A fresh sign-in under the same prompt mailed a code at `issued_at`.
    pub fn reissued(&self, issued_at: u64) {
        self.apply(Event::Reissued { issued_at });
    }
}

/// One round of [`OtpEntry::autofill`]. Polling goes on after a fill: an older code (sent up to
/// a minute before this round) can come first and be turned down, and the right one comes a
/// moment later.
async fn watch(entry: Weak<OtpEntry>, core: Arc<Core>, src: String, generation: u64) {
    let flow = flow_id();
    let state = core.autofill_state(&flow);
    let in_use = state.in_use();
    let gmail_reconnect = state.selected() == OtpSource::Gmail && state.gmail_needs_reconnect();
    let Some(this) = entry.upgrade() else { return };
    if !OtpEntry::gen_current(&this.autofill_gen, generation) {
        return;
    }
    this.apply(Event::Autofill {
        source: in_use,
        gmail_reconnect,
    });
    if this.view().done {
        // Accepted before this watch started: no Watching step, and never
        // an open sheet over the prompt that just closed.
        this.tell_autofill(AutofillStep::Ended { open: false });
        return;
    }
    let Some(source) = in_use else {
        // Nothing is watched this round (not set up, or the source went
        // away between rounds): say so, or a sheet left as its pill by the
        // last round waits for a code nobody is looking for.
        this.tell_autofill(AutofillStep::Ended { open: true });
        return;
    };
    this.tell_autofill(AutofillStep::Watching);
    let issued_at = this.view().issued_at;
    drop(this);
    let (name, from) = match source {
        OtpSource::Forwarding => ("forwarding.poll", "forwarded mail"),
        OtpSource::Gmail => ("gmail.poll", "Gmail"),
    };
    let step = |ev: &str| vec![("step", name.to_owned()), ("ev", ev.to_owned())];
    log(
        "info",
        "flow",
        &flow,
        &format!("{name} start"),
        step("start"),
    );
    log(
        "info",
        &src,
        &flow,
        &format!("waiting for an otp from {from}"),
        vec![("since", issued_at.to_string())],
    );
    let wake = Wake::new(&core, &flow, source);
    let (mut pulls, mut filled, mut off, mut refused) = (0u32, 0u32, false, false);
    // Gmail messages already looked at.
    let mut read = Vec::new();
    loop {
        let Some(this) = entry.upgrade() else { return };
        if !OtpEntry::gen_current(&this.autofill_gen, generation) {
            return;
        }
        let view = this.view();
        // Drop the upgraded Arc before awaiting network/timeout I/O so dropping the sheet releases
        // `OtpEntry` promptly instead of pinning it for up to `PULL_TIMEOUT_MS`.
        drop(this);
        if view.remaining == 0 || view.done {
            break;
        }
        let since = if source == OtpSource::Gmail {
            view.issued_at.saturating_sub(SINCE_SLACK_S)
        } else {
            view.issued_at
        };
        let look = core.pull_otp(&flow, source, since, &read);
        let pull_result = core.shared.runtime.timeout(PULL_TIMEOUT_MS, look).await;
        let Some(this) = entry.upgrade() else { return };
        if !OtpEntry::gen_current(&this.autofill_gen, generation) {
            return;
        }
        let found = match pull_result {
            Ok(Ok(found)) => found,
            Ok(Err(PullError::Retry)) | Err(_) => None,
            // A revoked grant or a refusal isn't worth another look.
            Ok(Err(PullError::Gmail(error))) => {
                this.apply(Event::AutofillFailed {
                    message: error.to_string(),
                });
                refused = true;
                break;
            }
            Ok(Err(PullError::ForwardingOff { reason, .. })) => {
                log("info", &src, &flow, "forwarding is off", vec![]);
                this.apply(Event::AutofillFailed { message: reason });
                off = true;
                break;
            }
        };
        pulls = pulls.saturating_add(1);
        if let Some(found) = found {
            if let Some(otp) = &found.gmail {
                read.push(otp.message_id.clone());
            }
            // `view` is the round this look was for: if a resend/reissue landed
            // while it was in flight, `next` drops the old round's code instead
            // of filling it into the new round (the Gmail message is still
            // recorded as read above, so the next look does not offer it again
            // inside the since-slack window).
            if this.apply(Event::Found {
                code: found.code.clone(),
                round: view.round,
            }) == Effect::Fill
            {
                // Only the code actually filled is tidied up later: storing
                // every found mail replaced the filled code's message with
                // a later duplicate/rejected one, which then got trashed
                // while the used OTP mail stayed in the inbox.
                *this.gmail.lock().unwrap_or_else(PoisonError::into_inner) = found.gmail;
                filled = filled.saturating_add(1);
                log(
                    "info",
                    &src,
                    &flow,
                    &format!("otp filled from {from}"),
                    vec![("pulls", pulls.to_string())],
                );
                this.tell_autofill(AutofillStep::Fill { code: found.code });
            }
        }
        drop(this);
        let every = u64::try_from(core.settings().tunable(TunableKey::OtpPoll)).unwrap_or(1);
        wake.next(&core, every.saturating_mul(1000)).await;
    }
    let what = if filled == 0 {
        format!("no otp from {from}")
    } else {
        format!("no otp from {from} accepted")
    };
    log(
        "info",
        &src,
        &flow,
        &what,
        vec![("pulls", pulls.to_string()), ("filled", filled.to_string())],
    );
    if off || refused {
        // The address is gone or Google refused: settings show it. Before `Ended`, so
        // whoever hears the round end can already rely on the clean-up having run.
        core.platform_cleanup(PlatformCleanup::MailSourcesChanged);
    }
    if let Some(this) = entry.upgrade()
        && OtpEntry::gen_current(&this.autofill_gen, generation)
    {
        this.apply(Event::Unwatched);
        let now = this.view();
        // Nothing will come this round or the next: open, so the student types the code.
        // Never after Done: a code accepted while this watch slept must not
        // reopen the sheet it just closed.
        // A refusal (revoked grant) ends watching for good, like
        // forwarding off: the next round would only be refused again, so
        // the sheet opens now instead of staying shut for another round.
        let open = !now.done && (off || refused || (!now.resending && !now.will_auto_resend));
        this.tell_autofill(AutofillStep::Ended { open });
    }
    log("info", "flow", &flow, &format!("{name} done"), step("done"));
}

impl OtpEntry {
    fn lock(&self) -> MutexGuard<'_, EntryState> {
        self.entry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn phase(&self) -> Phase {
        self.lock().entry.phase.clone()
    }

    fn tell_entry(&self, view: OtpEntryView) {
        if catch_unwind(AssertUnwindSafe(|| self.listener.on_entry(view))).is_err() {
            warn!(event = "otp_entry", "otp listener failed");
        }
    }

    fn tell_autofill(&self, step: AutofillStep) {
        if catch_unwind(AssertUnwindSafe(|| self.listener.on_autofill(step))).is_err() {
            warn!(event = "otp_autofill", "otp listener failed");
        }
    }

    /// Moves the entry on and tells the sheet when it changed, preserving exact transition order
    /// across concurrent callers without holding `self.entry` across the listener callback.
    fn apply(&self, event: Event) -> Effect {
        let (start_draining, effect) = {
            let mut state = self.lock();
            let before = state.entry.view();
            let (after, effect) = next(state.entry.clone(), event);
            state.entry = after;
            let view = state.entry.view();
            if view != before {
                state.pending.push_back(view);
            }
            let start_draining = if !state.delivering && !state.pending.is_empty() {
                state.delivering = true;
                true
            } else {
                false
            };
            (start_draining, effect)
        };
        if start_draining {
            self.drain_views();
        }
        effect
    }

    fn drain_views(&self) {
        let guard = DropGuard::new((), |()| {
            self.lock().delivering = false;
        });
        loop {
            let next_view = {
                let mut state = self.lock();
                if let Some(view) = state.pending.pop_front() {
                    view
                } else {
                    state.delivering = false;
                    DropGuard::dismiss(guard);
                    return;
                }
            };
            self.tell_entry(next_view);
        }
    }

    /// Resends the code (the entry already Resending) and moves on with VTOP's answer.
    /// True only when VTOP actually mailed a new code: `sent_at` None means
    /// signing in afresh needed none (the entry is Done), and reporting a
    /// sent code then would be claiming a round that does not exist.
    async fn resent(&self, core: &Core, flow: &str) -> bool {
        match core.resend_otp(flow.to_owned()).await {
            Ok(sent_at) => {
                info!("otp resent");
                let sent = sent_at.is_some();
                self.apply(Event::Resent { sent_at });
                sent
            }
            Err(error) => {
                warn!(error = error.kind(), "otp resend failed");
                let message = match &error {
                    CoreError::OtpRejected { reason, .. } if !reason.trim().is_empty() => {
                        reason.trim().to_owned()
                    }
                    _ => Problem::of(&error, flow, true).message,
                };
                self.apply(Event::ResendFailed { message });
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
