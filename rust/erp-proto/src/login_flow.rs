//! Phase F login flow, captcha leg: auto-solve first, manual fallback
//! always, one permit = one POST.
//!
//! Wired 22 Dec 2026 on Kunal's activation order (*"login me AUTO
//! CAPTCHA laga do"*). This is the sans-I/O orchestration the clean
//! core drives when the ERP presents a captcha challenge
//! (`docs/PHASE-F-AUTH-DESIGN.md` §3 `CaptchaChallenge`,
//! `docs/AUTO-CAPTCHA-PREP.md` §3 plug-point):
//!
//! 1. Challenge arrives → [`LoginFlow::on_captcha_challenge`] runs the
//!    solver **first, once per challenge image**. The solver sees only
//!    the image — never username, password, cookies or session state.
//! 2. Confident + calibrated → the answer is **pre-filled** for the
//!    student to review/edit; anything else (low confidence,
//!    unsupported image, not yet calibrated, auto budget spent) →
//!    manual entry. Manual is a permanent fallback, never removed.
//! 3. The student taps sign-in → [`LoginFlow::submit`] takes the one
//!    [`AttemptPermit`] from [`AttemptGate`]. The solver never
//!    submits, never holds a permit, never triggers a POST. A second
//!    submit while one is in flight is refused by the gate.
//! 4. Outcome is recorded by value. A wrong **auto-filled** captcha
//!    consumes credential budget like any wrong captcha and disables
//!    auto-fill for the rest of this login session; the next challenge
//!    is typed manually. No retry loop exists at any layer.
//!
//! Honest current state: real ERP login is still hard-disabled in the
//! app (demo-only) and no captcha sample has been captured, so the
//! shipped solver declines and every challenge lands on manual entry.
//! This module is the wiring that makes calibration a data step, not
//! a redesign. Payment is permanently out of scope and absent here.

use crate::auth::{AttemptGate, AttemptPermit, FailureKind, GateRefusal};
use crate::captcha_solver::{
    AUTO_CAPTCHA_CALIBRATED, AUTO_CAPTCHA_ENABLED, CaptchaDecision, CaptchaImage, CaptchaSolver,
    MAX_AUTO_ATTEMPTS_PER_LOGIN, SolveOutcome, decide_with_policy,
};

/// Why a challenge went to manual entry. UI copy keys off this; none
/// of these is an error the student caused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManualReason {
    /// Master switch off (not the shipped state since 22 Dec 2026).
    AutoDisabled,
    /// Solver ran, but accuracy is unmeasured — no labelled samples
    /// yet, so nothing auto-filled may be submitted. **Today's reason
    /// for every challenge.**
    NotCalibrated,
    /// Solver answered below the confidence threshold, or the glyph
    /// segmentation did not match the expected shape.
    LowConfidence,
    /// Solver cannot read this image (undecoded format, oversized,
    /// blank, or no templates trained yet).
    Unsupported,
    /// The one auto attempt for this login was already submitted;
    /// further challenges are typed manually.
    AutoAlreadyUsed,
    /// An auto-filled answer came back wrong earlier in this login
    /// session; auto-fill is off until the next login.
    AutoDisabledAfterWrongAnswer,
    /// Solver already ran on this exact challenge image; it does not
    /// re-run (one run per image — no challenge-farming).
    SolverAlreadyRanForChallenge,
}

/// What the UI should show for a captcha challenge. `AutoFilled` is a
/// pre-fill the student reviews and may edit; submission is still
/// their tap through [`LoginFlow::submit`]. The answer is never
/// logged — `Debug` redacts it to its length.
#[derive(Clone, PartialEq, Eq)]
pub enum ChallengeOutcome {
    AutoFilled {
        answer: String,
        confidence_milli: u32,
    },
    ManualRequired {
        reason: ManualReason,
    },
}

impl core::fmt::Debug for ChallengeOutcome {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ChallengeOutcome::AutoFilled {
                answer,
                confidence_milli,
            } => f
                .debug_struct("AutoFilled")
                .field("answer_len", &answer.chars().count())
                .field("confidence_milli", confidence_milli)
                .finish(),
            ChallengeOutcome::ManualRequired { reason } => f
                .debug_struct("ManualRequired")
                .field("reason", reason)
                .finish(),
        }
    }
}

struct PendingAuto {
    answer: String,
    confidence_milli: u32,
    challenge_id: u64,
}

/// One login session's captcha orchestration + attempt gate.
///
/// The gate is the same [`AttemptGate`] the manual flow uses —
/// auto-fill changes who typed the answer, nothing about submission:
/// user-initiated only, one in flight, cooldowns, lockout exits,
/// serialisable budget. Persist the gate across process death via
/// [`LoginFlow::gate`]/[`LoginFlow::from_gate`]; auto-attempt state
/// is per login session and resets only via
/// [`LoginFlow::reset_for_new_login`].
pub struct LoginFlow {
    gate: AttemptGate,
    enabled: bool,
    calibrated: bool,
    auto_attempts_used: u32,
    auto_disabled_after_wrong: bool,
    last_challenge_id: Option<u64>,
    pending_auto: Option<PendingAuto>,
    in_flight_was_auto: bool,
}

impl Default for LoginFlow {
    fn default() -> Self {
        Self::new()
    }
}

impl LoginFlow {
    /// Shipped policy: enabled (Kunal, 22 Dec 2026 08:20 IST), not yet
    /// calibrated (no labelled samples), fresh gate.
    pub fn new() -> Self {
        Self::with_policy(
            AttemptGate::new(),
            AUTO_CAPTCHA_ENABLED,
            AUTO_CAPTCHA_CALIBRATED,
        )
    }

    /// Restore around a persisted gate (budget/cooldown/lock survive
    /// process death; auto-attempt state starts fresh for the new
    /// login session).
    pub fn from_gate(gate: AttemptGate) -> Self {
        Self::with_policy(gate, AUTO_CAPTCHA_ENABLED, AUTO_CAPTCHA_CALIBRATED)
    }

    /// Explicit switches, for the calibration evaluation harness and
    /// tests of the full policy truth table. Production code uses
    /// [`LoginFlow::new`]/[`LoginFlow::from_gate`]; passing
    /// `calibrated = true` anywhere else would assert measured
    /// accuracy that does not exist yet.
    pub fn with_policy(gate: AttemptGate, enabled: bool, calibrated: bool) -> Self {
        Self {
            gate,
            enabled,
            calibrated,
            auto_attempts_used: 0,
            auto_disabled_after_wrong: false,
            last_challenge_id: None,
            pending_auto: None,
            in_flight_was_auto: false,
        }
    }

    pub fn gate(&self) -> &AttemptGate {
        &self.gate
    }

    pub fn auto_attempts_used(&self) -> u32 {
        self.auto_attempts_used
    }

    pub fn auto_disabled_after_wrong(&self) -> bool {
        self.auto_disabled_after_wrong
    }

    /// A captcha challenge arrived (login page + image fetched; no
    /// credential submitted yet, no budget consumed). Runs the solver
    /// first — once per `challenge_id` — and decides pre-fill vs
    /// manual. A fresh challenge (student refreshed, or wrong-captcha
    /// re-challenge) carries a new `challenge_id` and gets its one
    /// solver run, subject to the per-login auto budget.
    pub fn on_captcha_challenge(
        &mut self,
        challenge_id: u64,
        solver: &dyn CaptchaSolver,
        image: &CaptchaImage<'_>,
    ) -> ChallengeOutcome {
        if self.last_challenge_id == Some(challenge_id) {
            // Same image again (UI re-entry): never re-run the solver.
            // A pending pre-fill for this challenge is still valid.
            if let Some(pending) = &self.pending_auto
                && pending.challenge_id == challenge_id
            {
                return ChallengeOutcome::AutoFilled {
                    answer: pending.answer.clone(),
                    confidence_milli: pending.confidence_milli,
                };
            }
            return ChallengeOutcome::ManualRequired {
                reason: ManualReason::SolverAlreadyRanForChallenge,
            };
        }
        self.last_challenge_id = Some(challenge_id);
        self.pending_auto = None;

        if !self.enabled {
            return ChallengeOutcome::ManualRequired {
                reason: ManualReason::AutoDisabled,
            };
        }
        if self.auto_disabled_after_wrong {
            return ChallengeOutcome::ManualRequired {
                reason: ManualReason::AutoDisabledAfterWrongAnswer,
            };
        }
        if self.auto_attempts_used >= MAX_AUTO_ATTEMPTS_PER_LOGIN {
            return ChallengeOutcome::ManualRequired {
                reason: ManualReason::AutoAlreadyUsed,
            };
        }

        // Auto first: exactly one solver run for this image.
        let outcome = solver.solve(image);
        if decide_with_policy(
            self.enabled,
            self.calibrated,
            &outcome,
            self.auto_attempts_used,
        ) == CaptchaDecision::SubmitAuto
            && let SolveOutcome::Solved {
                answer,
                confidence_milli,
            } = outcome
        {
            self.pending_auto = Some(PendingAuto {
                answer: answer.clone(),
                confidence_milli,
                challenge_id,
            });
            return ChallengeOutcome::AutoFilled {
                answer,
                confidence_milli,
            };
        }

        let reason = if !self.calibrated {
            // The solver may even have solved it — unmeasured accuracy
            // still spends no credential budget.
            ManualReason::NotCalibrated
        } else {
            match outcome {
                SolveOutcome::Solved { .. } | SolveOutcome::LowConfidence => {
                    ManualReason::LowConfidence
                }
                SolveOutcome::Unsupported | SolveOutcome::Disabled => ManualReason::Unsupported,
            }
        };
        ChallengeOutcome::ManualRequired { reason }
    }

    /// The student tapped sign-in with `answer` in the captcha field
    /// (auto-filled, edited, or typed — the gate does not care, and
    /// neither does the ERP). Grants the one [`AttemptPermit`] for
    /// the one POST, or refuses with the gate's typed reason and
    /// sends nothing.
    ///
    /// The auto attempt is counted only when a permit is actually
    /// granted for the unedited auto-filled answer: a gate refusal
    /// (cooldown/lockout) spends nothing, and a student-edited answer
    /// is a manual attempt.
    pub fn submit(
        &mut self,
        user_initiated: bool,
        now_unix: u64,
        answer: &str,
    ) -> Result<AttemptPermit, GateRefusal> {
        let was_auto = !self.auto_disabled_after_wrong
            && self
                .pending_auto
                .as_ref()
                .is_some_and(|pending| pending.answer == answer)
            && self.auto_attempts_used < MAX_AUTO_ATTEMPTS_PER_LOGIN;
        let permit = self.gate.begin(user_initiated, now_unix)?;
        if was_auto {
            self.auto_attempts_used += 1;
        }
        self.in_flight_was_auto = was_auto;
        self.pending_auto = None;
        Ok(permit)
    }

    /// Record a successful login (permit consumed by value). A
    /// foreign/stale permit records nothing — including here: it
    /// must not clear `in_flight_was_auto` for the real attempt,
    /// or that attempt's wrong-captcha outcome would fail to
    /// disable auto-fill.
    pub fn record_success(&mut self, permit: AttemptPermit) {
        if !self.gate.owns(&permit) {
            return;
        }
        self.in_flight_was_auto = false;
        // A pre-fill fetched while this attempt was in flight does
        // not survive its outcome: the next challenge is fresh, and
        // a wrong auto answer must not leave a ready-made second
        // auto-fill behind it.
        self.pending_auto = None;
        self.gate.record_success(permit);
    }

    /// Record a failed attempt. `CaptchaWrong` on an auto-filled
    /// answer disables auto-fill for the rest of this login session —
    /// one wrong solve must not become a pattern of wasted attempts.
    /// Budget/cooldown/lockout handling is the gate's, unchanged.
    pub fn record_failure(
        &mut self,
        permit: AttemptPermit,
        kind: FailureKind,
        retry_after_secs: Option<u64>,
        now_unix: u64,
    ) {
        if !self.gate.owns(&permit) {
            // Foreign/stale permit: the gate ignores it, and so does
            // the auto state — it must neither disable auto-fill for
            // an attempt this flow never made nor clear the flag
            // that disables it for the real one.
            return;
        }
        if self.in_flight_was_auto && kind == FailureKind::CaptchaWrong {
            self.auto_disabled_after_wrong = true;
        }
        self.in_flight_was_auto = false;
        self.pending_auto = None;
        self.gate
            .record_failure(permit, kind, retry_after_secs, now_unix);
    }

    /// Student backed out mid-attempt: base cooldown applies (the ERP
    /// may have counted it), per gate semantics.
    pub fn abandon(&mut self, permit: AttemptPermit, now_unix: u64) {
        if !self.gate.owns(&permit) {
            return;
        }
        self.in_flight_was_auto = false;
        self.pending_auto = None;
        self.gate.abandon(permit, now_unix);
    }

    /// Start a genuinely new login session (sign-out, or a fresh
    /// user-initiated sign-in after the previous one ended): the
    /// per-login auto budget and self-disable reset. The
    /// [`AttemptGate`] budget/cooldown/lock deliberately do **not**
    /// reset — this is never a budget-reset button, and calling it
    /// mid-session to farm another auto attempt still faces the
    /// gate's cooldown after any credential failure.
    ///
    /// Refused (no-op) while an attempt is in flight: resetting
    /// mid-flight would clear `in_flight_was_auto` and the auto
    /// budget before the outcome is recorded, so a wrong
    /// auto-filled answer would neither disable auto-fill nor
    /// count against the per-login cap — farming a second auto
    /// attempt inside the same login. Record or abandon the
    /// attempt first, then reset.
    pub fn reset_for_new_login(&mut self) {
        if self.gate.attempt_in_flight() {
            return;
        }
        self.auto_attempts_used = 0;
        self.auto_disabled_after_wrong = false;
        self.last_challenge_id = None;
        self.pending_auto = None;
        self.in_flight_was_auto = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::captcha_solver::SolveOutcome;

    struct SolvedSolver;

    impl CaptchaSolver for SolvedSolver {
        fn solve(&self, _image: &CaptchaImage<'_>) -> SolveOutcome {
            SolveOutcome::Solved {
                answer: "AB12".to_string(),
                confidence_milli: 990,
            }
        }
    }

    fn image() -> CaptchaImage<'static> {
        CaptchaImage {
            encoded: &[1, 2, 3],
            gray: None,
            width: 0,
            height: 0,
        }
    }

    fn calibrated_flow() -> LoginFlow {
        LoginFlow::with_policy(AttemptGate::new(), true, true)
    }

    #[test]
    fn foreign_permit_and_mid_flight_reset_cannot_farm_auto_attempts() {
        let mut flow = calibrated_flow();
        let solver = SolvedSolver;
        let _ = flow.on_captcha_challenge(1, &solver, &image());
        let permit = flow.submit(true, 1_000, "AB12").expect("auto submit");
        assert_eq!(flow.auto_attempts_used(), 1);

        // Reset mid-flight is a no-op: budget and flag survive.
        flow.reset_for_new_login();
        assert_eq!(flow.auto_attempts_used(), 1);

        // A foreign permit's wrong-captcha outcome disables nothing
        // and clears nothing; the real attempt is still in flight.
        let mut other = calibrated_flow();
        let foreign = other.submit(true, 1_000, "typed").expect("foreign");
        flow.record_failure(foreign, FailureKind::CaptchaWrong, None, 1_000);
        assert!(!flow.auto_disabled_after_wrong());
        assert!(flow.gate().attempt_in_flight());

        // The real wrong auto answer still disables auto-fill and
        // consumes budget exactly once.
        flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);
        assert!(flow.auto_disabled_after_wrong());
        assert_eq!(flow.gate().consecutive_credential_failures(), 1);

        // After recording, reset works again (gate cooldown stays).
        flow.reset_for_new_login();
        assert_eq!(flow.auto_attempts_used(), 0);
        assert!(!flow.auto_disabled_after_wrong());
        assert_eq!(flow.gate().cooldown_until_unix(), 1_030);
    }

    #[test]
    fn prefill_fetched_mid_flight_does_not_survive_the_outcome() {
        let mut flow = calibrated_flow();
        let solver = SolvedSolver;
        // Manual attempt in flight; a challenge fetched meanwhile
        // pre-fills, but recording the outcome clears that pre-fill
        // so submitting the same text afterwards is a manual
        // attempt, not a counted (or uncounted) auto one.
        let permit = flow.submit(true, 1_000, "typed").expect("manual submit");
        let _ = flow.on_captcha_challenge(7, &solver, &image());
        flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);
        let permit = flow
            .submit(true, 1_030, "AB12")
            .expect("manual resubmit after cooldown");
        assert_eq!(flow.auto_attempts_used(), 0);
        flow.record_success(permit);
    }
}
