//! Auth failure taxonomy and the single-attempt gate (RED-TEAM-2 P0-4).
//!
//! The failure this module exists to prevent: captcha-wrong, lockout,
//! expired session and wrong password collapsing into one "Retry" button
//! that replays the same credentials — the fastest route to a real ERP
//! lockout, whose policy is unverified and must never be probed
//! (docs/ERP-MECHANICS.md §1.8, §6).
//!
//! Design-in-code, no I/O and no clock reads (callers pass `now_unix`):
//!
//! - Every [`ErpError`] classifies into exactly one [`FailureKind`], and
//!   every kind maps to exactly one [`NextStep`]. No next step replays
//!   credentials automatically; [`AUTOMATIC_CREDENTIAL_REPLAY`] is a
//!   constant `false`, pinned by tests.
//! - A login POST needs an [`AttemptPermit`] from [`AttemptGate::begin`].
//!   Permits are consumed by value when the outcome is recorded, are not
//!   `Clone`, and only one can be in flight — a retry loop cannot be
//!   written against this API without going back through `begin`, which
//!   refuses non-user-initiated attempts, attempts during cooldown, and
//!   attempts while locked out.
//! - Credential failures (wrong password, wrong captcha, lockout,
//!   expired password) escalate an exponential [`Backoff`] cooldown.
//!   Captcha-required, session-expired, drift and network failures do
//!   not consume the credential budget: the student did nothing wrong.
//! - Gate state is `Serialize`/`Deserialize` so the host persists it
//!   across process death; a restart must not reset the budget.

use serde::{Deserialize, Serialize};

use crate::error::ErpError;

/// Credentials are never replayed without explicit user action. This is
/// a constant, not a setting: silent re-login stays off until session
/// lifetime, captcha-on-relogin and lockout behaviour are measured
/// (docs/ERP-MECHANICS.md §6), and even then it is capped at one attempt
/// through this same gate.
pub const AUTOMATIC_CREDENTIAL_REPLAY: bool = false;

/// Longest lockout wait the gate will treat as a known duration.
/// A longer printed/persisted wait (unit mix-up, corrupt capture or
/// cache file) becomes unknown-duration instead: still blocked, but
/// with the student-confirms-unlocked exit rather than a lock with
/// no way out.
const MAX_KNOWN_LOCKOUT_SECS: u64 = 31 * 24 * 60 * 60;

/// What kind of failure happened, at the granularity the UI and the
/// attempt gate need. The seven RED-TEAM-2 P0-4 kinds come first;
/// `PasswordExpired`, `Server` and `Other` keep the classification total
/// so no error falls through unclassified.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FailureKind {
    /// ERP wants a captcha solved before login proceeds. Not a student
    /// failure; show the challenge.
    CaptchaRequired,
    /// Captcha answer was wrong; a fresh challenge is needed.
    CaptchaWrong,
    /// Account locked out. Stop; do not retry into the lock.
    LockedOut,
    /// Session no longer authenticates. Keep caches, nudge to sign in.
    SessionExpired,
    /// Username/password rejected.
    InvalidCredentials,
    /// Password expired / must be changed on the ERP.
    PasswordExpired,
    /// Response layout unrecognised (ERP changed, login-page bounce,
    /// maintenance page). Keep the good cache; never retry-storm.
    Drift,
    /// Transport could not reach the ERP.
    Network,
    /// ERP answered with a server-side failure.
    Server,
    /// Programmer/configuration error (bad argument, recon-pending
    /// builder, misconfiguration). Retrying cannot help.
    Other,
}

impl FailureKind {
    /// The one next step for this kind. There is deliberately no
    /// "retry the same credentials" step.
    pub fn next_step(self) -> NextStep {
        match self {
            FailureKind::CaptchaRequired => NextStep::ShowCaptcha,
            FailureKind::CaptchaWrong => NextStep::ReenterCaptcha,
            FailureKind::LockedOut => NextStep::WaitForUnlock,
            FailureKind::SessionExpired => NextStep::SignInAgain,
            FailureKind::InvalidCredentials => NextStep::FixCredentials,
            FailureKind::PasswordExpired => NextStep::ChangePasswordOnErp,
            FailureKind::Drift => NextStep::KeepCacheReportDrift,
            FailureKind::Network | FailureKind::Server => NextStep::RetryLater {
                backoff: Backoff::NETWORK,
            },
            FailureKind::Other => NextStep::FixRequest,
        }
    }

    /// True when the failure counts against the credential attempt
    /// budget and starts a cooldown. Wrong captcha counts: whether the
    /// ERP counts it toward lockout is unverified \[O\], so assume it can.
    pub fn consumes_credential_budget(self) -> bool {
        matches!(
            self,
            FailureKind::CaptchaWrong
                | FailureKind::LockedOut
                | FailureKind::InvalidCredentials
                | FailureKind::PasswordExpired
        )
    }

    /// True when only explicit user action may move forward (as opposed
    /// to a later scheduled fetch retry, which network/server/drift
    /// allow — for reads, never for a credential replay).
    pub fn requires_user_action(self) -> bool {
        matches!(
            self,
            FailureKind::CaptchaRequired
                | FailureKind::CaptchaWrong
                | FailureKind::LockedOut
                | FailureKind::SessionExpired
                | FailureKind::InvalidCredentials
                | FailureKind::PasswordExpired
                | FailureKind::Other
        )
    }
}

/// The single permitted next step after a failure. UI copy and exits are
/// chosen from this, so every failure state has a non-replay exit
/// (including sign-out / open-ERP escapes the screens provide).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextStep {
    /// Show the captcha image; the student solves it, then submits one
    /// new user-initiated attempt.
    ShowCaptcha,
    /// Fetch a fresh captcha and let the student re-enter it. The
    /// previous attempt is dead; nothing is resubmitted for them.
    ReenterCaptcha,
    /// Login is blocked until the lock lifts. Show the wait when the
    /// ERP printed one; otherwise direct the student to the ERP/office.
    WaitForUnlock,
    /// Keep rendering cache; offer a user-initiated sign-in.
    SignInAgain,
    /// Return to the form for editing. The same credentials must not be
    /// resubmitted unchanged by any automatic path.
    FixCredentials,
    /// Stop login attempts; the password must change on the ERP first.
    ChangePasswordOnErp,
    /// Keep stale-but-good cache, surface a drift warning, and let a
    /// later user-initiated refresh try again. No retry storm.
    KeepCacheReportDrift,
    /// A later retry of a *read* is fine after `backoff`. Never a
    /// credential replay: if the session is gone, that surfaces as
    /// `SessionExpired` and takes the user-action path instead.
    RetryLater { backoff: Backoff },
    /// Fix the request/configuration; retrying as-is cannot succeed.
    FixRequest,
}

/// Classifies an error into its failure kind. Total: every variant maps
/// somewhere exact, so UI/gate code never needs a catch-all retry.
pub fn classify(error: &ErpError) -> FailureKind {
    match error {
        ErpError::CaptchaRequired => FailureKind::CaptchaRequired,
        ErpError::CaptchaWrong => FailureKind::CaptchaWrong,
        ErpError::LockedOut { .. } => FailureKind::LockedOut,
        ErpError::SessionExpired => FailureKind::SessionExpired,
        ErpError::InvalidCredentials => FailureKind::InvalidCredentials,
        ErpError::PasswordExpired => FailureKind::PasswordExpired,
        // A generic authentication rejection is treated as a credential
        // failure for budget purposes: unknown auth rejections must not
        // become a free replay channel.
        ErpError::AuthenticationFailed(_) => FailureKind::InvalidCredentials,
        ErpError::UnrecognisedLayout { .. } => FailureKind::Drift,
        ErpError::NetworkError => FailureKind::Network,
        ErpError::ErpServerError(_) => FailureKind::Server,
        ErpError::InvalidArgument(_)
        | ErpError::ReconPending(_)
        | ErpError::ConfigurationError(_) => FailureKind::Other,
    }
}

impl ErpError {
    /// Method form of [`classify`].
    pub fn failure_kind(&self) -> FailureKind {
        classify(self)
    }
}

/// Exponential backoff shape: `base * 2^(failures-1)`, capped.
/// A value type only — the host owns timers; this crate never sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Backoff {
    pub base_secs: u64,
    pub cap_secs: u64,
}

impl Backoff {
    /// Auth cooldown: 30 s, 60 s, 120 s, … capped at 30 min. Long
    /// enough that a stuck retry path cannot hammer the ERP into a
    /// lockout, short enough that one typo is not a punishment.
    pub const AUTH: Backoff = Backoff {
        base_secs: 30,
        cap_secs: 30 * 60,
    };

    /// Read-fetch retry: 5 s doubling to a 5 min cap.
    pub const NETWORK: Backoff = Backoff {
        base_secs: 5,
        cap_secs: 5 * 60,
    };

    /// Delay after `consecutive_failures` failures; 0 when none.
    /// Saturating: absurd failure counts cap instead of overflowing.
    pub fn delay_secs(self, consecutive_failures: u32) -> u64 {
        if consecutive_failures == 0 {
            return 0;
        }
        let shift = (consecutive_failures - 1).min(63);
        let scaled = self
            .base_secs
            .saturating_mul(1u64.checked_shl(shift).unwrap_or(u64::MAX));
        scaled.min(self.cap_secs)
    }
}

/// Lockout state as the gate knows it. `UnknownDuration` is the honest
/// state when the ERP prints no wait: login stays blocked until the
/// student confirms the account is unlocked
/// ([`AttemptGate::clear_lockout_after_user_confirms`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockState {
    NotLocked,
    Until { until_unix: u64 },
    UnknownDuration,
}

/// Why [`AttemptGate::begin`] refused a login attempt. Every refusal is
/// a state the UI can explain; none of them is "try again immediately".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateRefusal {
    /// An attempt is already in flight. One POST at a time, ever.
    AttemptInFlight,
    /// Login attempts are always user-initiated in v1 (no silent
    /// re-login until measured safe; see module docs).
    UserActionRequired,
    /// Credential-failure cooldown is running until this time.
    CoolingDown { until_unix: u64 },
    /// Account locked out; `until_unix` is `None` when the ERP gave no
    /// duration.
    LockedOut { until_unix: Option<u64> },
}

/// Proof that one login attempt may proceed. Consumed by value when the
/// outcome is recorded; not `Clone`/`Copy`, so one permit cannot fan
/// out into a retry loop.
#[derive(Debug)]
pub struct AttemptPermit {
    /// The gate instance that issued this permit and its sequence number:
    /// a permit recorded on a different gate (or a stale permit from an
    /// earlier attempt) is ignored instead of clearing that gate's
    /// in-flight state, lock or cooldown.
    gate_id: u64,
    seq: u64,
}

fn next_gate_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The single-attempt login gate. Persist this (it is serialisable) so
/// process death does not reset the budget or the cooldown.
///
/// Deliberately not `Clone`: a cloned gate would share this gate's
/// identity and in-flight sequence, so two clones could each issue a
/// permit for the same attempt slot and fan one user action out into
/// parallel credential submissions. Persist/restore is the only way to
/// copy a gate, and a restored gate gets a fresh identity.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttemptGate {
    consecutive_credential_failures: u32,
    cooldown_until_unix: u64,
    lock: LockState,
    in_flight: bool,
    /// Instance identity binding permits to this gate; not persisted, so a
    /// permit issued before a restart can never record on the restored gate.
    #[serde(skip, default = "next_gate_id")]
    gate_id: u64,
    /// Sequence of the in-flight permit (0 = none).
    #[serde(default)]
    in_flight_seq: u64,
    #[serde(default)]
    next_seq: u64,
}

impl Default for AttemptGate {
    fn default() -> Self {
        Self::new()
    }
}

impl AttemptGate {
    pub fn new() -> Self {
        Self {
            consecutive_credential_failures: 0,
            cooldown_until_unix: 0,
            lock: LockState::NotLocked,
            in_flight: false,
            gate_id: next_gate_id(),
            in_flight_seq: 0,
            next_seq: 0,
        }
    }

    pub fn consecutive_credential_failures(&self) -> u32 {
        self.consecutive_credential_failures
    }

    pub fn cooldown_until_unix(&self) -> u64 {
        self.cooldown_until_unix
    }

    pub fn lock_state(&self) -> LockState {
        self.lock
    }

    pub fn attempt_in_flight(&self) -> bool {
        self.in_flight
    }

    /// Bounds state that could only come from a corrupt/tampered
    /// persisted gate: `record_failure` never writes a cooldown
    /// longer than [`Backoff::AUTH`]'s cap or a known lockout longer
    /// than [`MAX_KNOWN_LOCKOUT_SECS`], so anything beyond those
    /// horizons from `now_unix` is not a state this gate produced.
    /// Without this, a persisted `cooldown_until_unix = u64::MAX`
    /// (or a lock until then) blocks login permanently with no exit
    /// — `clear_lockout_after_user_confirms` only exits
    /// unknown-duration locks. Clamping keeps the block (a full cap
    /// of cooldown; an unknown-duration lock) and restores the exit.
    fn sanitize_absurd_state(&mut self, now_unix: u64) {
        if let LockState::Until { until_unix } = self.lock
            && until_unix > now_unix.saturating_add(MAX_KNOWN_LOCKOUT_SECS)
        {
            self.lock = LockState::UnknownDuration;
        }
        let horizon = now_unix.saturating_add(Backoff::AUTH.cap_secs);
        if self.cooldown_until_unix > horizon {
            self.cooldown_until_unix = horizon;
        }
    }

    /// Begins the one permitted login attempt, or refuses with a typed
    /// reason. `user_initiated` must be true: a background/silent login
    /// is refused outright in v1.
    pub fn begin(
        &mut self,
        user_initiated: bool,
        now_unix: u64,
    ) -> Result<AttemptPermit, GateRefusal> {
        // User-action check first: a non-user attempt must not mutate gate
        // state (e.g. clear an elapsed lock) or learn lock/cooldown timing.
        if !user_initiated {
            return Err(GateRefusal::UserActionRequired);
        }
        if self.in_flight {
            return Err(GateRefusal::AttemptInFlight);
        }
        self.sanitize_absurd_state(now_unix);
        match self.lock {
            LockState::Until { until_unix } if now_unix < until_unix => {
                return Err(GateRefusal::LockedOut {
                    until_unix: Some(until_unix),
                });
            }
            LockState::Until { .. } => {
                // The printed wait has elapsed. The failure count is
                // kept, so the next failure cools down harder.
                self.lock = LockState::NotLocked;
            }
            LockState::UnknownDuration => {
                return Err(GateRefusal::LockedOut { until_unix: None });
            }
            LockState::NotLocked => {}
        }
        if now_unix < self.cooldown_until_unix {
            return Err(GateRefusal::CoolingDown {
                until_unix: self.cooldown_until_unix,
            });
        }
        self.in_flight = true;
        self.next_seq = self.next_seq.wrapping_add(1).max(1);
        self.in_flight_seq = self.next_seq;
        Ok(AttemptPermit {
            gate_id: self.gate_id,
            seq: self.in_flight_seq,
        })
    }

    /// True when `permit` is this gate's in-flight attempt.
    /// `pub(crate)` so [`crate::login_flow`] can apply the same
    /// ownership check to its own per-attempt state before recording:
    /// a foreign/stale permit must mutate nothing anywhere.
    pub(crate) fn owns(&self, permit: &AttemptPermit) -> bool {
        self.in_flight && permit.gate_id == self.gate_id && permit.seq == self.in_flight_seq
    }

    /// The attempt was abandoned before its outcome was known (user backed
    /// out, transport cancelled): no longer in flight, but a base cooldown
    /// applies, since the ERP may have counted it. Dropping a permit
    /// without recording/abandoning leaves the gate in flight until
    /// [`AttemptGate::recover_after_restart`] — deliberately conservative.
    pub fn abandon(&mut self, permit: AttemptPermit, now_unix: u64) {
        if self.owns(&permit) {
            self.in_flight = false;
            self.in_flight_seq = 0;
            let until = now_unix.saturating_add(Backoff::AUTH.base_secs);
            self.cooldown_until_unix = self.cooldown_until_unix.max(until);
        }
    }

    /// Records a successful login: budget, cooldown and lock all reset.
    pub fn record_success(&mut self, permit: AttemptPermit) {
        if !self.owns(&permit) {
            return;
        }
        self.in_flight = false;
        self.in_flight_seq = 0;
        self.consecutive_credential_failures = 0;
        self.cooldown_until_unix = 0;
        self.lock = LockState::NotLocked;
    }

    /// Records a failed attempt. Credential-budget failures escalate
    /// the cooldown; lockout additionally blocks until it lifts.
    /// `retry_after_secs` is the ERP-printed lockout wait, when known.
    pub fn record_failure(
        &mut self,
        permit: AttemptPermit,
        kind: FailureKind,
        retry_after_secs: Option<u64>,
        now_unix: u64,
    ) {
        if !self.owns(&permit) {
            return;
        }
        self.in_flight = false;
        self.in_flight_seq = 0;
        if kind == FailureKind::LockedOut {
            // An absurd printed wait must not lock the gate for
            // centuries with no exit (see MAX_KNOWN_LOCKOUT_SECS).
            self.lock = match retry_after_secs {
                Some(secs) if secs <= MAX_KNOWN_LOCKOUT_SECS => LockState::Until {
                    until_unix: now_unix.saturating_add(secs),
                },
                _ => LockState::UnknownDuration,
            };
        }
        if kind.consumes_credential_budget() {
            self.consecutive_credential_failures =
                self.consecutive_credential_failures.saturating_add(1);
            let delay = Backoff::AUTH.delay_secs(self.consecutive_credential_failures);
            // Never shorten a cooldown already running (clock skew
            // between `begin` and recording must not reopen the gate).
            self.cooldown_until_unix = self.cooldown_until_unix.max(now_unix.saturating_add(delay));
        }
    }

    /// The only exit from an unknown-duration lockout: the student
    /// confirms (on the ERP / at the office) that the account is
    /// unlocked. Starts a fresh auth cooldown so confirmation cannot
    /// become an instant replay either.
    pub fn clear_lockout_after_user_confirms(&mut self, now_unix: u64) {
        // Also the exit for an absurd persisted known-duration lock:
        // sanitize first so it becomes unknown-duration, then clear.
        self.sanitize_absurd_state(now_unix);
        if self.lock == LockState::UnknownDuration {
            self.lock = LockState::NotLocked;
            // Never shorten a longer cooldown already running.
            let until = now_unix.saturating_add(Backoff::AUTH.base_secs);
            self.cooldown_until_unix = self.cooldown_until_unix.max(until);
        }
    }

    /// Host calls this on startup with the persisted gate. An attempt
    /// that was in flight when the process died has an unknown outcome
    /// — the ERP may have counted it — so it is treated conservatively:
    /// no longer in flight, but a base cooldown applies.
    pub fn recover_after_restart(&mut self, now_unix: u64) {
        self.sanitize_absurd_state(now_unix);
        if self.in_flight {
            self.in_flight = false;
            self.in_flight_seq = 0;
            let until = now_unix.saturating_add(Backoff::AUTH.base_secs);
            if until > self.cooldown_until_unix {
                self.cooldown_until_unix = until;
            }
        }
    }
}

/// Pre-flight check on the typed identifier. The identifier type (PRN vs
/// roll no. vs email) is unverified \[O\] and the recon failure was
/// exactly a wrong-format identifier, so this warns — it never rejects
/// on a guessed format and never transforms the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentifierCheck {
    Ok,
    Empty,
    /// Contains `@`: looks like an email address. If the ERP wants a
    /// numeric ID this will fail as invalid credentials and burn budget,
    /// so the form warns before submit.
    LooksLikeEmail,
    /// Internal whitespace (paste artefact); warn before submit.
    ContainsWhitespace,
}

pub fn check_identifier(raw: &str) -> IdentifierCheck {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        IdentifierCheck::Empty
    } else if trimmed.chars().any(|c| {
        c.is_whitespace()
            || c.is_control()
            // Zero-width / bidi format chars are paste artefacts
            // too, but `is_control` (Cc only) misses them.
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}')
    }) {
        // Whitespace/control first: "a b@example" is a paste artefact
        // before it is an email lookalike, and the whitespace warning
        // is the actionable one. (Control chars are not whitespace,
        // but they ride the same warning: neither belongs in an ID.)
        IdentifierCheck::ContainsWhitespace
    } else if trimmed.contains('@') {
        IdentifierCheck::LooksLikeEmail
    } else {
        IdentifierCheck::Ok
    }
}

/// The only normalisation ever applied to an identifier: trim.
/// Case is preserved verbatim — upper-casing (as the copied VTOP code
/// does) breaks case-sensitive IDs.
pub fn normalise_identifier(raw: &str) -> &str {
    raw.trim()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_KINDS: [FailureKind; 10] = [
        FailureKind::CaptchaRequired,
        FailureKind::CaptchaWrong,
        FailureKind::LockedOut,
        FailureKind::SessionExpired,
        FailureKind::InvalidCredentials,
        FailureKind::PasswordExpired,
        FailureKind::Drift,
        FailureKind::Network,
        FailureKind::Server,
        FailureKind::Other,
    ];

    #[test]
    fn every_error_variant_classifies_exactly() {
        let cases: [(ErpError, FailureKind); 13] = [
            (ErpError::CaptchaRequired, FailureKind::CaptchaRequired),
            (ErpError::CaptchaWrong, FailureKind::CaptchaWrong),
            (
                ErpError::LockedOut {
                    retry_after_secs: Some(900),
                },
                FailureKind::LockedOut,
            ),
            (
                ErpError::LockedOut {
                    retry_after_secs: None,
                },
                FailureKind::LockedOut,
            ),
            (ErpError::SessionExpired, FailureKind::SessionExpired),
            (
                ErpError::InvalidCredentials,
                FailureKind::InvalidCredentials,
            ),
            (ErpError::PasswordExpired, FailureKind::PasswordExpired),
            (
                ErpError::AuthenticationFailed("disabled".into()),
                FailureKind::InvalidCredentials,
            ),
            (ErpError::layout("attendance", "drift"), FailureKind::Drift),
            (ErpError::NetworkError, FailureKind::Network),
            (ErpError::ErpServerError("500".into()), FailureKind::Server),
            (ErpError::InvalidArgument("x".into()), FailureKind::Other),
            (ErpError::ReconPending("fees".into()), FailureKind::Other),
        ];
        for (error, kind) in cases {
            assert_eq!(classify(&error), kind, "{error:?}");
            assert_eq!(error.failure_kind(), kind);
        }
    }

    #[test]
    fn no_failure_kind_replays_credentials() {
        const { assert!(!AUTOMATIC_CREDENTIAL_REPLAY) };
        for kind in ALL_KINDS {
            // RetryLater is only ever offered for read failures.
            if matches!(kind.next_step(), NextStep::RetryLater { .. }) {
                assert!(
                    matches!(kind, FailureKind::Network | FailureKind::Server),
                    "{kind:?} must not offer a retry step"
                );
                assert!(!kind.consumes_credential_budget());
            }
            if kind.consumes_credential_budget() {
                assert!(kind.requires_user_action(), "{kind:?}");
            }
        }
        assert_eq!(
            FailureKind::CaptchaRequired.next_step(),
            NextStep::ShowCaptcha
        );
        assert_eq!(
            FailureKind::CaptchaWrong.next_step(),
            NextStep::ReenterCaptcha
        );
        assert_eq!(FailureKind::LockedOut.next_step(), NextStep::WaitForUnlock);
        assert_eq!(
            FailureKind::Drift.next_step(),
            NextStep::KeepCacheReportDrift
        );
    }

    #[test]
    fn backoff_doubles_and_caps() {
        assert_eq!(Backoff::AUTH.delay_secs(0), 0);
        assert_eq!(Backoff::AUTH.delay_secs(1), 30);
        assert_eq!(Backoff::AUTH.delay_secs(2), 60);
        assert_eq!(Backoff::AUTH.delay_secs(3), 120);
        assert_eq!(Backoff::AUTH.delay_secs(20), 30 * 60);
        assert_eq!(Backoff::AUTH.delay_secs(u32::MAX), 30 * 60);
        assert_eq!(Backoff::NETWORK.delay_secs(1), 5);
        assert_eq!(Backoff::NETWORK.delay_secs(10), 5 * 60);
    }

    #[test]
    fn gate_allows_one_user_initiated_attempt_at_a_time() {
        let mut gate = AttemptGate::new();
        assert_eq!(
            gate.begin(false, 1_000).err(),
            Some(GateRefusal::UserActionRequired),
            "silent login is refused even with a clean budget"
        );
        let permit = gate.begin(true, 1_000).expect("first attempt");
        assert!(gate.attempt_in_flight());
        assert_eq!(
            gate.begin(true, 1_000).err(),
            Some(GateRefusal::AttemptInFlight)
        );
        gate.record_success(permit);
        assert!(!gate.attempt_in_flight());
        assert_eq!(gate.consecutive_credential_failures(), 0);
    }

    #[test]
    fn credential_failures_cool_down_and_escalate() {
        let mut gate = AttemptGate::new();
        let permit = gate.begin(true, 1_000).expect("attempt");
        gate.record_failure(permit, FailureKind::InvalidCredentials, None, 1_000);
        assert_eq!(gate.consecutive_credential_failures(), 1);
        assert_eq!(gate.cooldown_until_unix(), 1_030);
        assert_eq!(
            gate.begin(true, 1_010).err(),
            Some(GateRefusal::CoolingDown { until_unix: 1_030 }),
            "even a user tap cannot replay inside the cooldown"
        );
        let permit = gate.begin(true, 1_030).expect("after cooldown");
        gate.record_failure(permit, FailureKind::CaptchaWrong, None, 1_030);
        assert_eq!(gate.consecutive_credential_failures(), 2);
        assert_eq!(gate.cooldown_until_unix(), 1_030 + 60);
    }

    #[test]
    fn non_credential_failures_do_not_burn_budget() {
        for kind in [
            FailureKind::CaptchaRequired,
            FailureKind::SessionExpired,
            FailureKind::Drift,
            FailureKind::Network,
            FailureKind::Server,
        ] {
            let mut gate = AttemptGate::new();
            let permit = gate.begin(true, 500).expect("attempt");
            gate.record_failure(permit, kind, None, 500);
            assert_eq!(gate.consecutive_credential_failures(), 0, "{kind:?}");
            assert_eq!(gate.cooldown_until_unix(), 0, "{kind:?}");
            // The student may act again immediately (e.g. solve captcha).
            let permit = gate.begin(true, 500).expect("immediate next attempt");
            gate.record_success(permit);
        }
    }

    #[test]
    fn lockout_blocks_until_it_lifts() {
        let mut gate = AttemptGate::new();
        let permit = gate.begin(true, 1_000).expect("attempt");
        gate.record_failure(permit, FailureKind::LockedOut, Some(900), 1_000);
        assert_eq!(gate.lock_state(), LockState::Until { until_unix: 1_900 });
        assert_eq!(
            gate.begin(true, 1_899).err(),
            Some(GateRefusal::LockedOut {
                until_unix: Some(1_900)
            })
        );
        let permit = gate.begin(true, 1_900).expect("lock elapsed");
        gate.record_success(permit);
        assert_eq!(gate.lock_state(), LockState::NotLocked);
    }

    #[test]
    fn unknown_duration_lockout_needs_user_confirmation() {
        let mut gate = AttemptGate::new();
        let permit = gate.begin(true, 1_000).expect("attempt");
        gate.record_failure(permit, FailureKind::LockedOut, None, 1_000);
        assert_eq!(gate.lock_state(), LockState::UnknownDuration);
        // No amount of waiting guesses the lock away.
        assert_eq!(
            gate.begin(true, 999_999).err(),
            Some(GateRefusal::LockedOut { until_unix: None })
        );
        gate.clear_lockout_after_user_confirms(999_999);
        assert_eq!(gate.lock_state(), LockState::NotLocked);
        assert_eq!(
            gate.begin(true, 999_999).err(),
            Some(GateRefusal::CoolingDown {
                until_unix: 999_999 + 30
            }),
            "confirmation starts a cooldown, not an instant replay"
        );
        let permit = gate.begin(true, 999_999 + 30).expect("after cooldown");
        gate.record_success(permit);
    }

    #[test]
    fn restart_recovery_is_conservative_and_state_persists() {
        let mut gate = AttemptGate::new();
        // Process dies with the permit unrecorded; host persists the gate.
        // The permit is a plain token with no Drop side effect, so it is
        // simply never recorded — the in-flight state lives in the gate.
        let _unrecorded_permit = gate.begin(true, 1_000).expect("attempt");
        let json = serde_json::to_string(&gate).expect("serializes");
        let mut restored: AttemptGate = serde_json::from_str(&json).expect("deserializes");
        assert!(restored.attempt_in_flight());
        restored.recover_after_restart(2_000);
        assert!(!restored.attempt_in_flight());
        assert_eq!(restored.cooldown_until_unix(), 2_030);
        assert_eq!(
            restored.begin(true, 2_000).err(),
            Some(GateRefusal::CoolingDown { until_unix: 2_030 })
        );
    }

    #[test]
    fn a_permit_from_another_gate_records_nothing() {
        let mut a = AttemptGate::new();
        let mut b = AttemptGate::new();
        let permit_a = a.begin(true, 1_000).expect("a attempt");
        let permit_b = b.begin(true, 1_000).expect("b attempt");
        // Recording A's permit on B must not clear B's in-flight state.
        b.record_success(permit_a);
        assert!(b.attempt_in_flight());
        assert_eq!(
            b.begin(true, 1_000).err(),
            Some(GateRefusal::AttemptInFlight)
        );
        // Abandoning B's own permit clears it with a base cooldown.
        b.abandon(permit_b, 1_000);
        assert!(!b.attempt_in_flight());
        assert_eq!(b.cooldown_until_unix(), 1_030);
        // Non-user attempts are refused before any state is read/mutated.
        assert_eq!(
            b.begin(false, 999_999).err(),
            Some(GateRefusal::UserActionRequired)
        );
    }

    #[test]
    fn forged_gate_id_in_persisted_json_cannot_revive_a_permit() {
        // `gate_id` is `#[serde(skip)]`: a corrupt or tampered cache
        // file that carries the original gate's id (and the matching
        // in-flight sequence) must still restore under a fresh
        // identity, or a permit issued before the restart could
        // record on the restored gate and clear its in-flight state.
        let mut gate = AttemptGate::new();
        let permit = gate.begin(true, 1_000).expect("attempt");
        let mut value: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&gate).expect("serializes")).expect("json");
        value["gate_id"] = serde_json::json!(gate.gate_id);
        let mut restored: AttemptGate =
            serde_json::from_value(value).expect("deserializes despite forged field");
        assert_ne!(restored.gate_id, gate.gate_id);
        assert!(restored.attempt_in_flight());
        restored.record_success(permit);
        assert!(
            restored.attempt_in_flight(),
            "pre-restart permit must not record on the restored gate"
        );
    }

    #[test]
    fn absurd_persisted_cooldown_and_lock_keep_an_exit() {
        // Corrupt/tampered persisted state this gate never writes:
        // cooldown and known lock both at u64::MAX. Login must stay
        // blocked, but bounded — never permanently with no exit.
        let mut gate = AttemptGate::new();
        gate.cooldown_until_unix = u64::MAX;
        gate.lock = LockState::Until {
            until_unix: u64::MAX,
        };
        assert_eq!(
            gate.begin(true, 1_000).err(),
            Some(GateRefusal::LockedOut { until_unix: None }),
            "absurd known lock becomes unknown-duration (has an exit)"
        );
        assert_eq!(gate.cooldown_until_unix(), 1_000 + Backoff::AUTH.cap_secs);
        gate.clear_lockout_after_user_confirms(1_000);
        assert_eq!(gate.lock_state(), LockState::NotLocked);
        // The clamped cooldown still runs its full cap, then login
        // is possible again.
        assert_eq!(
            gate.begin(true, 1_000).err(),
            Some(GateRefusal::CoolingDown {
                until_unix: 1_000 + Backoff::AUTH.cap_secs
            })
        );
        let permit = gate
            .begin(true, 1_000 + Backoff::AUTH.cap_secs)
            .expect("bounded cooldown elapses");
        gate.record_success(permit);
    }

    #[test]
    fn identifier_check_warns_without_transforming() {
        assert_eq!(check_identifier("  MOCK0000001 "), IdentifierCheck::Ok);
        assert_eq!(check_identifier(""), IdentifierCheck::Empty);
        assert_eq!(check_identifier("   "), IdentifierCheck::Empty);
        assert_eq!(
            check_identifier("mock.student@example.invalid"),
            IdentifierCheck::LooksLikeEmail
        );
        assert_eq!(
            check_identifier("MOCK 0001"),
            IdentifierCheck::ContainsWhitespace
        );
        // Both faults at once: the paste-artefact warning wins.
        assert_eq!(
            check_identifier("mock student@example.invalid"),
            IdentifierCheck::ContainsWhitespace
        );
        assert_eq!(
            check_identifier("MOCK\u{200b}0001"),
            IdentifierCheck::ContainsWhitespace
        );
        // Case preserved: never upper-cased like the copied VTOP code.
        assert_eq!(normalise_identifier("  MockId42 "), "MockId42");
    }
}
