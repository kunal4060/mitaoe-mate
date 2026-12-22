//! OTP auto-fill rules, with no I/O. One source is in use at a time ([`AutofillState`]): the
//! student picks mail forwarding or Gmail, and only that one fills in the code; the other keeps
//! its setup but is never read. With nobody watching (background sync), [`Solve`] gets VTOP's
//! code accepted from it: it pulls every few seconds until the code expires and submits each new
//! one; when none came (VTOP mails late at times) it asks once for a new code and waits its full
//! lifetime too. `vmate-core`'s `otp_autofill.rs` drives it.

use std::collections::HashSet;
use std::fmt;

use super::problem::ForwardingOffKind;
use super::settings_rows::OtpSource;
use super::sync_health::PauseReason;
use crate::forwarding::ForwardingUses;
use crate::gmail::GmailAccount;

/// How long a code stays good, in seconds. Assumed: VTOP's mail and pages don't say.
pub const OTP_LIFETIME_S: u64 = 180;
/// Mail from this long before the code was issued counts, for the clocks.
pub const SINCE_SLACK_S: u64 = 30;
/// Between two pulls in the background.
const PULL_EVERY_MS: u64 = 3_000;

/// Mail forwarding's readiness for OTP auto-fill and background sync.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ForwardingAutofill {
    #[default]
    Off,
    /// Usable for interactive OTP auto-fill; waiting on confirmation/first OTP for background sync.
    AutofillOnly,
    /// Confirmed or received an OTP: usable for both interactive auto-fill and background sync.
    ReadyForSync,
}

/// Gmail BYOK's readiness for OTP auto-fill and background sync.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum GmailAutofill {
    #[default]
    Disconnected,
    /// Connected, but its OAuth grant ended and needs reconnecting.
    NeedsReconnect,
    /// Connected and ready to read OTP codes.
    Ready,
}

/// Snapshot of the student's auto-fill pick and both sources' current readiness.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct AutofillState {
    pub picked: Option<OtpSource>,
    pub forwarding: ForwardingAutofill,
    pub gmail: GmailAutofill,
}

impl AutofillState {
    /// Builds an [`AutofillState`] from the student's pick, forwarding uses, Gmail account, and
    /// whether the mail-forwarding feature flag is enabled.
    pub fn from_parts(
        picked: Option<OtpSource>,
        forwarding_uses: ForwardingUses,
        gmail: Option<&GmailAccount>,
        forwarding_enabled: bool,
    ) -> Self {
        // `ready_for_sync` alone never promotes a source that is not usable for
        // auto-fill at all: the two flags are independent inputs here, and an
        // inconsistent pair must fail closed, not skip the confirmation step.
        let forwarding = if !forwarding_enabled || !forwarding_uses.usable_for_autofill {
            ForwardingAutofill::Off
        } else if forwarding_uses.ready_for_sync {
            ForwardingAutofill::ReadyForSync
        } else {
            ForwardingAutofill::AutofillOnly
        };
        let picked = if forwarding_enabled {
            picked
        } else {
            Some(OtpSource::Gmail)
        };
        let gmail = match gmail {
            None => GmailAutofill::Disconnected,
            // An ended grant needs reconnecting whatever the derived flag says.
            Some(account) if account.needs_reconnect || account.ended => {
                GmailAutofill::NeedsReconnect
            }
            Some(_) => GmailAutofill::Ready,
        };
        Self {
            picked,
            forwarding,
            gmail,
        }
    }

    /// Whether Gmail is connected but needs reconnecting.
    pub const fn gmail_needs_reconnect(&self) -> bool {
        matches!(self.gmail, GmailAutofill::NeedsReconnect)
    }
}

#[cfg_attr(feature = "ffi", boltffi::data(impl))]
impl AutofillState {
    /// The active pick; before the student picks one, whichever is set up (forwarding first).
    pub fn selected(&self) -> OtpSource {
        self.picked.unwrap_or(
            if self.forwarding == ForwardingAutofill::Off
                && self.gmail != GmailAutofill::Disconnected
            {
                OtpSource::Gmail
            } else {
                OtpSource::Forwarding
            },
        )
    }

    /// Whether `source` can currently supply OTP codes.
    pub fn ready(&self, source: OtpSource) -> bool {
        match source {
            OtpSource::Forwarding => self.forwarding != ForwardingAutofill::Off,
            OtpSource::Gmail => self.gmail == GmailAutofill::Ready,
        }
    }

    /// The source the OTP prompt reads, or `None` when the selected source isn't set up or needs
    /// reconnecting.
    pub fn in_use(&self) -> Option<OtpSource> {
        let source = self.selected();
        self.ready(source).then_some(source)
    }

    /// Whether background sync can be enabled: OTP auto-fill is in use, and for mail forwarding,
    /// an OTP got through or Gmail's confirmation arrived.
    pub fn background_sync_available(&self) -> bool {
        match self.in_use() {
            None => false,
            Some(OtpSource::Forwarding) => self.forwarding == ForwardingAutofill::ReadyForSync,
            Some(OtpSource::Gmail) => true,
        }
    }

    /// Why background sync can't run, or None when it can.
    pub fn sync_blocked(&self) -> Option<PauseReason> {
        (!self.background_sync_available()).then(|| self.not_ready())
    }
}

impl AutofillState {
    /// Why no code can be filled in while nothing is in use.
    fn not_ready(&self) -> PauseReason {
        match self.selected() {
            // Never connected is "not set up", not "needs reconnecting": the
            // reconnect copy sends a student who has no Gmail grant hunting for
            // a reconnect action that does not exist for them.
            OtpSource::Gmail if self.gmail == GmailAutofill::NeedsReconnect => {
                PauseReason::GmailReconnect
            }
            OtpSource::Gmail | OtpSource::Forwarding => PauseReason::NotSetUp,
        }
    }
}

/// Why a pull found nothing to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PullFailure {
    /// Offline, or anything else worth another try.
    Retry,
    /// Gmail refused for good with `code`; `reconnect`: its grant ended.
    GmailRefused { code: String, reconnect: bool },
    /// The forwarding address is gone: nothing will come to it in this wait.
    ForwardingOff { kind: ForwardingOffKind },
}

#[derive(Clone, PartialEq, Eq)]
pub enum SolveEvent {
    /// A pull came back, with the code it found.
    Pulled {
        code: Option<String>,
    },
    PullFailed(PullFailure),
    Accepted,
    /// VTOP turned the code down.
    Rejected,
    /// The submit failed otherwise.
    SubmitFailed,
    /// The round's code expired before VTOP took one.
    Expired,
    /// VTOP mailed a new code at `sent_at` (None: signing in afresh needed none); it is `now`.
    Resent {
        sent_at: Option<u64>,
        now: u64,
    },
    ResendFailed,
}

impl fmt::Debug for SolveEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pulled { code } => f
                .debug_struct("Pulled")
                .field("code", &code.as_ref().map(|_| "[REDACTED]"))
                .finish(),
            Self::PullFailed(failure) => f.debug_tuple("PullFailed").field(failure).finish(),
            Self::Accepted => f.write_str("Accepted"),
            Self::Rejected => f.write_str("Rejected"),
            Self::SubmitFailed => f.write_str("SubmitFailed"),
            Self::Expired => f.write_str("Expired"),
            Self::Resent { sent_at, now } => f
                .debug_struct("Resent")
                .field("sent_at", sent_at)
                .field("now", now)
                .finish(),
            Self::ResendFailed => f.write_str("ResendFailed"),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum SolveEffect {
    /// After `after_ms`, look for a code mailed since `since` (unix seconds).
    Pull {
        since: u64,
        after_ms: u64,
    },
    Submit {
        code: String,
    },
    /// Ask VTOP for a new code.
    Resend,
    /// Finished: None when VTOP took a code, else why not.
    Done {
        why: Option<PauseReason>,
    },
}

impl fmt::Debug for SolveEffect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pull { since, after_ms } => f
                .debug_struct("Pull")
                .field("since", since)
                .field("after_ms", after_ms)
                .finish(),
            Self::Submit { .. } => f
                .debug_struct("Submit")
                .field("code", &"[REDACTED]")
                .finish(),
            Self::Resend => f.write_str("Resend"),
            Self::Done { why } => f.debug_struct("Done").field("why", why).finish(),
        }
    }
}

/// Most codes one round may submit. A pull that keeps surfacing distinct junk
/// (a mis-parsed date, phone number, an old mail's code) must not burn a VTOP
/// attempt every few seconds until expiry — that is how an account gets locked
/// by its own auto-fill. Past the cap the solve only pulls, so the resend round
/// (which clears `tried`) gets a fresh, bounded set of attempts.
const MAX_SUBMITS_PER_ROUND: usize = 8;

/// Whether a pulled string is shaped like a VTOP code at all: 4–64 printable
/// non-whitespace ASCII, the same shape `vtop_proto`'s `OtpCode` accepts.
/// Anything else is parser junk, never a submit.
fn code_shaped(code: &str) -> bool {
    (4..=64).contains(&code.len()) && code.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
}

/// One background solve: the source in use, the code's round and the codes tried.
#[derive(Clone, PartialEq, Eq)]
pub struct Solve {
    source: OtpSource,
    /// When the round's code was mailed (unix seconds).
    issued_at: u64,
    resent: bool,
    /// The one resend was asked for and its answer is still due: only then
    /// (or before any resend) may a `Resent` start a new round. A duplicate
    /// or replayed `Resent` must not clear `tried` again, or the per-round
    /// submit cap could be reset without bound.
    awaiting_resend: bool,
    /// Codes already submitted: a code VTOP turned down isn't sent again.
    tried: HashSet<String>,
    /// Terminal outcome once `Done` was emitted: later events (a stray pull or
    /// resend racing the driver's return) replay it instead of resurrecting
    /// the solve and submitting/resending after it finished.
    done: Option<Option<PauseReason>>,
}

impl fmt::Debug for Solve {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Solve")
            .field("source", &self.source)
            .field("issued_at", &self.issued_at)
            .field("resent", &self.resent)
            .field("tried_count", &self.tried.len())
            .field("done", &self.done.is_some())
            .finish()
    }
}

impl Solve {
    /// A solve for the code mailed at `issued_at` (unix seconds; None: `now`) with its first
    /// pull, or why it can't start. This is the background (nobody watching) solve, so
    /// the pick must be ready for background sync, not merely usable interactively:
    /// forwarding that is still `AutofillOnly` (waiting on confirmation / a first OTP)
    /// must not pull or submit codes unattended just because a caller forgot to gate
    /// on [`AutofillState::background_sync_available`] first.
    pub fn start(
        state: &AutofillState,
        issued_at: Option<u64>,
        now: u64,
    ) -> Result<(Self, SolveEffect), PauseReason> {
        if !state.background_sync_available() {
            return Err(state.not_ready());
        }
        let source = state.in_use().ok_or_else(|| state.not_ready())?;
        let solve = Self {
            source,
            issued_at: clamp_issued_at(issued_at.unwrap_or(now), now),
            resent: false,
            awaiting_resend: false,
            tried: HashSet::new(),
            done: None,
        };
        let pull = solve.pull(0);
        Ok((solve, pull))
    }

    pub fn source(&self) -> OtpSource {
        self.source
    }

    /// When the round's code expires (unix seconds).
    pub fn deadline(&self) -> u64 {
        self.issued_at.saturating_add(OTP_LIFETIME_S)
    }

    fn pull(&self, after_ms: u64) -> SolveEffect {
        SolveEffect::Pull {
            since: self.issued_at.saturating_sub(SINCE_SLACK_S),
            after_ms,
        }
    }
}

/// An issued-at from the future (VTOP's clock ahead of the phone, or a
/// corrupt stored timestamp) clamps to `now` plus the since-slack:
/// unclamped, the deadline sits that far ahead and the solve pulls
/// for a code "since" a time that has not happened, for as long as
/// the timestamp is wrong — a day, or near `u64::MAX`, forever.
fn clamp_issued_at(issued_at: u64, now: u64) -> u64 {
    issued_at.min(now.saturating_add(SINCE_SLACK_S))
}

/// The refusal code kept on the pause reason: only a short token, as
/// `PauseReason`'s own id/text cleaning requires. The code can be
/// Google's raw OAuth error parameter; carried verbatim it would ride
/// into `Debug` output of the effect/reason, where a newline or a huge
/// string forges log lines or bloats them.
fn clean_refusal_code(code: &str) -> Option<String> {
    let code = code.trim();
    (!code.is_empty()
        && code.len() <= 64
        && code
            .bytes()
            .next()
            .is_some_and(|first| first.is_ascii_alphanumeric())
        && code
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')))
    .then(|| code.to_owned())
}

/// `solve` after `event`, and what the driver does next.
pub fn next(mut solve: Solve, event: SolveEvent) -> (Solve, SolveEffect) {
    if let Some(why) = &solve.done {
        return (solve.clone(), SolveEffect::Done { why: why.clone() });
    }
    let done = |why| SolveEffect::Done { why };
    let effect = match event {
        // Trimmed before submitting and before the tried-check: mail parsers can
        // carry surrounding whitespace, and " 482913 " turned down must not let the
        // same code be submitted again as "482913" (a wasted VTOP attempt). Only
        // code-shaped strings submit, and only up to the per-round cap.
        SolveEvent::Pulled { code: Some(code) }
            if code_shaped(code.trim())
                && solve.tried.len() < MAX_SUBMITS_PER_ROUND
                && solve.tried.insert(code.trim().to_owned()) =>
        {
            SolveEffect::Submit {
                code: code.trim().to_owned(),
            }
        }
        SolveEvent::Pulled { .. }
        | SolveEvent::PullFailed(PullFailure::Retry)
        | SolveEvent::Rejected => solve.pull(PULL_EVERY_MS),
        SolveEvent::PullFailed(PullFailure::GmailRefused { code, reconnect }) => {
            done(Some(if reconnect {
                PauseReason::GmailReconnect
            } else {
                PauseReason::GmailRefused {
                    code: clean_refusal_code(&code),
                }
            }))
        }
        SolveEvent::PullFailed(PullFailure::ForwardingOff { kind }) => {
            done(Some(PauseReason::ForwardingOff { kind: Some(kind) }))
        }
        SolveEvent::Accepted => done(None),
        SolveEvent::SubmitFailed => done(Some(PauseReason::CodeRefused)),
        SolveEvent::Expired if !solve.resent => {
            solve.resent = true;
            solve.awaiting_resend = true;
            SolveEffect::Resend
        }
        // The old round's deadline is still past while the resend answer
        // is due, so a driver re-checking it reports Expired again:
        // that is the same expiry, not the new round failing. Wait for
        // Resent/ResendFailed instead of giving up on the resend.
        SolveEvent::Expired if solve.awaiting_resend => solve.pull(PULL_EVERY_MS),
        SolveEvent::Expired => done(Some(PauseReason::NoCode)),
        // A resend failure only ends the solve when a resend was actually
        // asked for; a stray/duplicate one is not evidence no code is coming.
        SolveEvent::ResendFailed if solve.awaiting_resend => done(Some(PauseReason::NoCode)),
        SolveEvent::ResendFailed => solve.pull(PULL_EVERY_MS),
        SolveEvent::Resent { sent_at, now } if !solve.resent || solve.awaiting_resend => {
            solve.issued_at = clamp_issued_at(sent_at.unwrap_or(now), now);
            // A new round: VTOP may re-mail the same digits, and a code turned
            // down last round is the live code now — it must be submittable.
            solve.tried.clear();
            // This was the one resend, whoever asked for it: a later expiry gives
            // up instead of asking VTOP for yet another code.
            solve.resent = true;
            solve.awaiting_resend = false;
            solve.pull(0)
        }
        // Duplicate/replayed resend: keep the round (and its tried set and
        // deadline) exactly as it was.
        SolveEvent::Resent { .. } => solve.pull(PULL_EVERY_MS),
    };
    if let SolveEffect::Done { why } = &effect {
        solve.done = Some(why.clone());
    }
    (solve, effect)
}

/// Maximum length of a clipboard string offered as a one-tap OTP paste candidate.
/// Real VTOP OTPs are 6–12 characters; 16 gives headroom while skipping copied URLs/paragraphs.
const CLIPBOARD_OTP_MAX_LEN: usize = 16;

/// Returns a trimmed clipboard string when it looks like a VTOP OTP code (4–16 printable
/// non-whitespace ASCII characters with at least one digit, and not a URL or email address).
pub fn clipboard_otp_candidate(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.len() < 4 || trimmed.len() > CLIPBOARD_OTP_MAX_LEN {
        return None;
    }
    if !trimmed.bytes().all(|byte| (0x21..=0x7E).contains(&byte)) {
        return None;
    }
    if !trimmed.bytes().any(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if trimmed.contains("://") || trimmed.contains('@') {
        return None;
    }
    Some(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpicked_defaults_to_forwarding_unless_only_gmail_is_connected() {
        let none = AutofillState::default();
        assert_eq!(none.selected(), OtpSource::Forwarding);
        assert!(!none.ready(OtpSource::Forwarding));
        assert!(!none.ready(OtpSource::Gmail));
        assert_eq!(none.in_use(), None);
        assert!(!none.background_sync_available());

        // Gmail connected while forwarding is off -> selects Gmail.
        let gmail_only = AutofillState {
            gmail: GmailAutofill::Ready,
            ..AutofillState::default()
        };
        assert_eq!(gmail_only.selected(), OtpSource::Gmail);
        assert!(gmail_only.ready(OtpSource::Gmail));
        assert_eq!(gmail_only.in_use(), Some(OtpSource::Gmail));
        assert!(gmail_only.background_sync_available());

        // Both set up without an explicit pick -> forwarding wins.
        let both = AutofillState {
            forwarding: ForwardingAutofill::ReadyForSync,
            gmail: GmailAutofill::Ready,
            ..AutofillState::default()
        };
        assert_eq!(both.selected(), OtpSource::Forwarding);
        assert_eq!(both.in_use(), Some(OtpSource::Forwarding));
        assert!(both.background_sync_available());
    }

    #[test]
    fn explicit_pick_is_respected_and_does_not_fall_back_to_other_source() {
        let picked_gmail_unready = AutofillState {
            picked: Some(OtpSource::Gmail),
            forwarding: ForwardingAutofill::ReadyForSync,
            gmail: GmailAutofill::Disconnected,
        };
        assert_eq!(picked_gmail_unready.selected(), OtpSource::Gmail);
        assert!(picked_gmail_unready.ready(OtpSource::Forwarding));
        assert!(!picked_gmail_unready.ready(OtpSource::Gmail));
        assert_eq!(picked_gmail_unready.in_use(), None);
        assert!(!picked_gmail_unready.background_sync_available());

        let picked_forwarding_off = AutofillState {
            picked: Some(OtpSource::Forwarding),
            forwarding: ForwardingAutofill::Off,
            gmail: GmailAutofill::Ready,
        };
        assert_eq!(picked_forwarding_off.selected(), OtpSource::Forwarding);
        assert!(!picked_forwarding_off.ready(OtpSource::Forwarding));
        assert!(picked_forwarding_off.ready(OtpSource::Gmail));
        assert_eq!(picked_forwarding_off.in_use(), None);
        assert!(!picked_forwarding_off.background_sync_available());

        let picked_gmail_ready = AutofillState {
            picked: Some(OtpSource::Gmail),
            forwarding: ForwardingAutofill::AutofillOnly,
            gmail: GmailAutofill::Ready,
        };
        assert_eq!(picked_gmail_ready.selected(), OtpSource::Gmail);
        assert_eq!(picked_gmail_ready.in_use(), Some(OtpSource::Gmail));
        assert!(picked_gmail_ready.background_sync_available());
    }

    #[test]
    fn gmail_needs_reconnect_stays_selected_but_is_not_ready_or_in_use() {
        let stale_gmail = AutofillState {
            picked: None,
            forwarding: ForwardingAutofill::Off,
            gmail: GmailAutofill::NeedsReconnect,
        };
        assert_eq!(stale_gmail.selected(), OtpSource::Gmail);
        assert!(!stale_gmail.ready(OtpSource::Gmail));
        assert_eq!(stale_gmail.in_use(), None);
        assert!(!stale_gmail.background_sync_available());
        assert!(stale_gmail.gmail_needs_reconnect());
    }

    #[test]
    fn forwarding_needs_ready_for_sync_to_allow_background_sync() {
        let waiting_confirmation = AutofillState {
            picked: Some(OtpSource::Forwarding),
            forwarding: ForwardingAutofill::AutofillOnly,
            gmail: GmailAutofill::Ready,
        };
        assert_eq!(waiting_confirmation.in_use(), Some(OtpSource::Forwarding));
        assert!(!waiting_confirmation.background_sync_available());
        // The background solve itself refuses an AutofillOnly source, even
        // though the same source may fill a code interactively.
        assert_eq!(
            Solve::start(&waiting_confirmation, None, 5000).unwrap_err(),
            PauseReason::NotSetUp
        );

        let confirmed = AutofillState {
            forwarding: ForwardingAutofill::ReadyForSync,
            ..waiting_confirmation
        };
        assert_eq!(confirmed.in_use(), Some(OtpSource::Forwarding));
        assert!(confirmed.background_sync_available());
    }

    #[test]
    fn forwarding_disabled_flag_forces_gmail_selection_and_hides_forwarding_readiness() {
        let gmail = GmailAccount {
            email: "student@vitapstudent.ac.in".into(),
            client: crate::gmail::GmailClient {
                id: "client".into(),
                secret: None,
                project: "proj".into(),
            },
            refresh_token: "token".into(),
            delete_after_reading: false,
            grant_ends_at_ms: 0,
            ended: false,
            needs_reconnect: false,
            days_left: None,
        };
        let uses = ForwardingUses {
            usable_for_autofill: true,
            ready_for_sync: true,
        };
        let disabled =
            AutofillState::from_parts(Some(OtpSource::Forwarding), uses, Some(&gmail), false);
        assert_eq!(disabled.selected(), OtpSource::Gmail);
        assert_eq!(disabled.forwarding, ForwardingAutofill::Off);
        assert_eq!(disabled.in_use(), Some(OtpSource::Gmail));
        assert!(disabled.background_sync_available());

        let no_gmail = AutofillState::from_parts(None, uses, None, false);
        assert_eq!(no_gmail.selected(), OtpSource::Gmail);
        assert_eq!(no_gmail.in_use(), None);
        assert!(!no_gmail.background_sync_available());

        // Inconsistent readiness inputs fail closed: `ready_for_sync` without
        // usable auto-fill is Off, and an ended Gmail grant needs reconnecting
        // even when its derived flag was not set.
        let mut ended = gmail.clone();
        ended.ended = true;
        let inconsistent = AutofillState::from_parts(
            Some(OtpSource::Gmail),
            ForwardingUses {
                usable_for_autofill: false,
                ready_for_sync: true,
            },
            Some(&ended),
            true,
        );
        assert_eq!(inconsistent.forwarding, ForwardingAutofill::Off);
        assert_eq!(inconsistent.gmail, GmailAutofill::NeedsReconnect);
        assert_eq!(inconsistent.in_use(), None);
        assert!(!inconsistent.background_sync_available());
    }

    fn forwarding() -> AutofillState {
        AutofillState {
            forwarding: ForwardingAutofill::ReadyForSync,
            ..AutofillState::default()
        }
    }

    /// Runs `events` from a solve started at `issued_at` 1000; the effects in order.
    fn solve(events: impl IntoIterator<Item = SolveEvent>) -> (Solve, Vec<SolveEffect>) {
        let (solve, first) = Solve::start(&forwarding(), Some(1000), 5000).unwrap();
        let mut effects = vec![first];
        let solve = events.into_iter().fold(solve, |solve, event| {
            let (solve, effect) = next(solve, event);
            effects.push(effect);
            solve
        });
        (solve, effects)
    }

    fn pulled(code: Option<&str>) -> SolveEvent {
        SolveEvent::Pulled {
            code: code.map(Into::into),
        }
    }

    #[test]
    fn a_solve_needs_the_pick_set_up() {
        assert_eq!(
            Solve::start(&AutofillState::default(), None, 0).unwrap_err(),
            PauseReason::NotSetUp
        );
        // Picked Gmail but never connected: not set up, not "needs reconnecting".
        let gmail = AutofillState {
            picked: Some(OtpSource::Gmail),
            ..forwarding()
        };
        assert_eq!(
            Solve::start(&gmail, None, 0).unwrap_err(),
            PauseReason::NotSetUp
        );
        assert_eq!(gmail.sync_blocked(), Some(PauseReason::NotSetUp));
        let reconnect = AutofillState {
            gmail: GmailAutofill::NeedsReconnect,
            ..gmail
        };
        assert_eq!(
            Solve::start(&reconnect, None, 0).unwrap_err(),
            PauseReason::GmailReconnect
        );
        assert_eq!(reconnect.sync_blocked(), Some(PauseReason::GmailReconnect));
        assert_eq!(forwarding().sync_blocked(), None);
        let (solve, first) = Solve::start(&forwarding(), None, 5000).unwrap();
        assert_eq!(solve.deadline(), 5000 + OTP_LIFETIME_S);
        assert_eq!(
            first,
            SolveEffect::Pull {
                since: 4970,
                after_ms: 0
            }
        );
    }

    #[test]
    fn a_future_issued_at_clamps_instead_of_waiting_forever() {
        // Issued a day ahead of the phone clock: the deadline is
        // now + slack + lifetime (5210), not 5000 + 86400 + 180, and
        // the first pull looks since now, not since tomorrow.
        let (started, first) = Solve::start(&forwarding(), Some(5000 + 86_400), 5000).unwrap();
        assert_eq!(started.deadline(), 5000 + SINCE_SLACK_S + OTP_LIFETIME_S);
        assert_eq!(
            first,
            SolveEffect::Pull {
                since: 5000,
                after_ms: 0
            }
        );
        // A corrupt near-u64::MAX stamp clamps the same way, and the
        // deadline addition itself saturates.
        let (started, _) = Solve::start(&forwarding(), Some(u64::MAX), 5000).unwrap();
        assert_eq!(started.deadline(), 5000 + SINCE_SLACK_S + OTP_LIFETIME_S);
        // A resent code stamped in the future clamps too.
        let (resent, effects) = solve([SolveEvent::Resent {
            sent_at: Some(u64::MAX),
            now: 2000,
        }]);
        assert_eq!(resent.deadline(), 2000 + SINCE_SLACK_S + OTP_LIFETIME_S);
        assert_eq!(
            effects.last(),
            Some(&SolveEffect::Pull {
                since: 2000,
                after_ms: 0
            })
        );
    }

    #[test]
    fn a_turned_down_code_is_skipped_and_the_next_one_submitted() {
        let (_, effects) = solve([
            pulled(None),
            pulled(Some("111111")),
            SolveEvent::Rejected,
            pulled(Some("111111")),
            pulled(Some("222222")),
            SolveEvent::Accepted,
        ]);
        let wait = SolveEffect::Pull {
            since: 970,
            after_ms: PULL_EVERY_MS,
        };
        assert_eq!(
            effects,
            vec![
                SolveEffect::Pull {
                    since: 970,
                    after_ms: 0
                },
                wait.clone(),
                SolveEffect::Submit {
                    code: "111111".into()
                },
                wait.clone(),
                wait,
                SolveEffect::Submit {
                    code: "222222".into()
                },
                SolveEffect::Done { why: None },
            ]
        );
    }

    #[test]
    fn no_code_asks_once_for_another_then_gives_up() {
        let (resent, effects) = solve([
            SolveEvent::Expired,
            SolveEvent::Resent {
                sent_at: None,
                now: 2000,
            },
            SolveEvent::Expired,
        ]);
        assert_eq!(resent.deadline(), 2000 + OTP_LIFETIME_S);
        assert_eq!(
            effects[1..],
            [
                SolveEffect::Resend,
                SolveEffect::Pull {
                    since: 1970,
                    after_ms: 0
                },
                SolveEffect::Done {
                    why: Some(PauseReason::NoCode)
                },
            ]
        );
        // A second Expired while the resend answer is due (the old
        // deadline is still past) must not abort the resend.
        let (_, waiting) = solve([
            SolveEvent::Expired,
            SolveEvent::Expired,
            SolveEvent::Resent {
                sent_at: None,
                now: 2000,
            },
        ]);
        assert!(matches!(
            waiting[2],
            SolveEffect::Pull { after_ms, .. } if after_ms == PULL_EVERY_MS
        ));
        assert!(matches!(waiting[3], SolveEffect::Pull { after_ms: 0, .. }));
        let (_, failed) = solve([SolveEvent::Expired, SolveEvent::ResendFailed]);
        assert_eq!(
            failed.last(),
            Some(&SolveEffect::Done {
                why: Some(PauseReason::NoCode)
            })
        );
    }

    #[test]
    fn failures_that_wont_heal_end_the_solve_with_their_reason() {
        let cases = [
            (
                SolveEvent::PullFailed(PullFailure::GmailRefused {
                    code: "forbidden".into(),
                    reconnect: false,
                }),
                PauseReason::GmailRefused {
                    code: Some("forbidden".into()),
                },
            ),
            (
                SolveEvent::PullFailed(PullFailure::GmailRefused {
                    code: "invalid_grant".into(),
                    reconnect: true,
                }),
                PauseReason::GmailReconnect,
            ),
            (
                SolveEvent::PullFailed(PullFailure::ForwardingOff {
                    kind: ForwardingOffKind::NotSetUp,
                }),
                PauseReason::ForwardingOff {
                    kind: Some(ForwardingOffKind::NotSetUp),
                },
            ),
            (SolveEvent::SubmitFailed, PauseReason::CodeRefused),
        ];
        for (event, why) in cases {
            let (_, effects) = solve([event]);
            assert_eq!(effects.last(), Some(&SolveEffect::Done { why: Some(why) }));
        }
        let (_, retried) = solve([SolveEvent::PullFailed(PullFailure::Retry)]);
        assert!(matches!(
            retried.last(),
            Some(SolveEffect::Pull { after_ms, .. }) if *after_ms == PULL_EVERY_MS
        ));
        // A raw OAuth error parameter is not kept verbatim on the
        // reason (it rides into Debug/log output): only a short token.
        let (_, forged) = solve([SolveEvent::PullFailed(PullFailure::GmailRefused {
            code: "x\nforged log line".into(),
            reconnect: false,
        })]);
        assert_eq!(
            forged.last(),
            Some(&SolveEffect::Done {
                why: Some(PauseReason::GmailRefused { code: None })
            })
        );
    }

    #[test]
    fn debug_redacts_otp_codes_in_solve_event_effect_and_state() {
        let secret = "482913";
        let event = pulled(Some(secret));
        let (state, effects) = solve([event.clone()]);
        let submit = effects.last().expect("submit effect");

        for rendered in [
            format!("{event:?}"),
            format!("{event:#?}"),
            format!("{submit:?}"),
            format!("{submit:#?}"),
            format!("{state:?}"),
            format!("{state:#?}"),
        ] {
            assert!(
                !rendered.contains(secret),
                "leaked OTP in Debug: {rendered}"
            );
        }
        assert!(format!("{event:?}").contains("[REDACTED]"));
        assert!(format!("{submit:?}").contains("[REDACTED]"));
        assert!(format!("{state:?}").contains("tried_count: 1"));
    }

    #[test]
    fn junk_pulls_never_submit_and_submits_are_capped_per_round() {
        // Parser junk (internal whitespace, too short/long, non-ASCII) pulls again
        // instead of burning a VTOP attempt.
        for junk in ["482 913", "123", "x".repeat(65).as_str(), "482913\u{1f525}"] {
            let (_, effects) = solve([pulled(Some(junk))]);
            assert!(
                matches!(effects.last(), Some(SolveEffect::Pull { .. })),
                "{junk:?} must not submit"
            );
        }
        // Distinct code-shaped junk submits at most MAX_SUBMITS_PER_ROUND times;
        // further pulls wait for expiry/resend instead of trying every string.
        let mut events = Vec::new();
        for i in 0..(MAX_SUBMITS_PER_ROUND + 4) {
            events.push(pulled(Some(&format!("junk{i:04}"))));
            events.push(SolveEvent::Rejected);
        }
        let (_, effects) = solve(events);
        let submits = effects
            .iter()
            .filter(|e| matches!(e, SolveEffect::Submit { .. }))
            .count();
        assert_eq!(submits, MAX_SUBMITS_PER_ROUND);
        // Terminal is terminal: events after Done replay it, never resubmit/resend.
        let (done_solve, effects) = solve([
            pulled(Some("482913")),
            SolveEvent::Accepted,
            pulled(Some("999999")),
            SolveEvent::Expired,
        ]);
        assert_eq!(effects[2], SolveEffect::Done { why: None });
        assert_eq!(effects[3], SolveEffect::Done { why: None });
        assert_eq!(effects[4], SolveEffect::Done { why: None });
        let _ = done_solve;
    }

    #[test]
    fn clipboard_otp_candidate_accepts_codes_and_rejects_noise() {
        assert_eq!(clipboard_otp_candidate(" 482913 "), Some("482913".into()));
        assert_eq!(clipboard_otp_candidate("7Kq#9Pm"), Some("7Kq#9Pm".into()));
        assert_eq!(
            clipboard_otp_candidate("jut94h+J*N"),
            Some("jut94h+J*N".into())
        );
        assert_eq!(clipboard_otp_candidate("123"), None);
        assert_eq!(clipboard_otp_candidate("timetable"), None);
        assert_eq!(clipboard_otp_candidate("482 913"), None);
        assert_eq!(clipboard_otp_candidate("https://a.b/1"), None);
        assert_eq!(clipboard_otp_candidate("a1@b.com"), None);
        assert_eq!(clipboard_otp_candidate("12345678901234567"), None);
    }

    #[test]
    fn a_resent_code_with_the_same_digits_can_be_submitted_again() {
        let (_, effects) = solve([
            pulled(Some("482913")),
            SolveEvent::Rejected,
            SolveEvent::Expired,
            SolveEvent::Resent {
                sent_at: Some(6000),
                now: 6000,
            },
            pulled(Some("482913")),
        ]);
        assert_eq!(
            effects.last(),
            Some(&SolveEffect::Submit {
                code: "482913".into()
            })
        );
        // A blank pulled code is no code, never a submit.
        let (_, effects) = solve([pulled(Some("  "))]);
        assert!(matches!(effects.last(), Some(SolveEffect::Pull { .. })));
        // Surrounding whitespace is trimmed for the submit and the tried-check.
        let (_, effects) = solve([
            pulled(Some(" 482913 ")),
            SolveEvent::Rejected,
            pulled(Some("482913")),
        ]);
        assert_eq!(
            effects[1],
            SolveEffect::Submit {
                code: "482913".into()
            }
        );
        assert!(
            matches!(effects.last(), Some(SolveEffect::Pull { .. })),
            "same code without whitespace is already tried"
        );
        // A resend that arrived without an expiry still counts as the one resend.
        let (_, effects) = solve([
            SolveEvent::Resent {
                sent_at: Some(6000),
                now: 6000,
            },
            SolveEvent::Expired,
        ]);
        assert_eq!(
            effects.last(),
            Some(&SolveEffect::Done {
                why: Some(PauseReason::NoCode)
            })
        );
    }

    #[test]
    fn a_duplicate_resent_does_not_clear_the_tried_set_or_move_the_deadline() {
        // First resend starts the new round; a replayed second one must not
        // clear `tried` (resetting the submit cap) or extend the deadline.
        let (solve_state, effects) = solve([
            SolveEvent::Resent {
                sent_at: Some(2000),
                now: 2000,
            },
            pulled(Some("482913")),
            SolveEvent::Rejected,
            SolveEvent::Resent {
                sent_at: Some(9000),
                now: 9000,
            },
            pulled(Some("482913")),
        ]);
        assert_eq!(solve_state.deadline(), 2000 + OTP_LIFETIME_S);
        assert!(
            matches!(effects.last(), Some(SolveEffect::Pull { .. })),
            "already-tried code resubmitted after duplicate resend: {effects:?}"
        );
        // A stray resend failure before any resend was asked for ends nothing.
        let (_, effects) = solve([SolveEvent::ResendFailed]);
        assert!(matches!(effects.last(), Some(SolveEffect::Pull { .. })));
    }
}
