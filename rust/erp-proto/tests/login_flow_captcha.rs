//! Login-flow captcha wiring tests (Kunal activation, 22 Dec 2026):
//! solver tries first once per challenge, manual fallback always,
//! max one auto attempt per login, one permit = one POST, no retry
//! loop. Fake solvers only — no ERP contact, no credentials.

use std::cell::Cell;

use erp_proto::auth::{AttemptGate, FailureKind, GateRefusal};
use erp_proto::captcha_solver::{CaptchaImage, CaptchaSolver, SolveOutcome};
use erp_proto::login_flow::{ChallengeOutcome, LoginFlow, ManualReason};

struct CountingSolver {
    calls: Cell<usize>,
    outcome: SolveOutcome,
}

impl CountingSolver {
    fn solved(confidence_milli: u32) -> Self {
        Self {
            calls: Cell::new(0),
            outcome: SolveOutcome::Solved {
                answer: "AB12".to_string(),
                confidence_milli,
            },
        }
    }

    fn declining(outcome: SolveOutcome) -> Self {
        Self {
            calls: Cell::new(0),
            outcome,
        }
    }
}

impl CaptchaSolver for CountingSolver {
    fn solve(&self, _image: &CaptchaImage<'_>) -> SolveOutcome {
        self.calls.set(self.calls.get() + 1);
        self.outcome.clone()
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
fn shipped_flow_tries_solver_first_then_falls_back_to_manual() {
    // Shipped policy: enabled, uncalibrated. Even a perfect solver
    // proposal goes manual — but the solver DID run first, once.
    let mut flow = LoginFlow::new();
    let solver = CountingSolver::solved(1000);
    assert_eq!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::ManualRequired {
            reason: ManualReason::NotCalibrated
        }
    );
    assert_eq!(solver.calls.get(), 1, "auto tried first, exactly once");
    // Same challenge image again: solver does not re-run.
    assert_eq!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::ManualRequired {
            reason: ManualReason::SolverAlreadyRanForChallenge
        }
    );
    assert_eq!(solver.calls.get(), 1, "one run per challenge image");

    // Manual fallback proof: student types the answer, one permit,
    // one POST; a second submit while in flight is refused.
    let permit = flow
        .submit(true, 1_000, "typed-by-student")
        .expect("manual submit");
    assert_eq!(
        flow.submit(true, 1_000, "typed-by-student").err(),
        Some(GateRefusal::AttemptInFlight),
        "one permit = one POST"
    );
    assert_eq!(flow.auto_attempts_used(), 0);
    flow.record_success(permit);
}

#[test]
fn calibrated_flow_prefills_and_counts_one_auto_attempt() {
    let mut flow = calibrated_flow();
    let solver = CountingSolver::solved(960);
    assert_eq!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::AutoFilled {
            answer: "AB12".to_string(),
            confidence_milli: 960
        }
    );
    // Student reviews and taps sign-in; solver never submits itself.
    let permit = flow.submit(true, 1_000, "AB12").expect("auto submit");
    assert_eq!(flow.auto_attempts_used(), 1);
    flow.record_success(permit);

    // Per-login cap: a later challenge in the same login session is
    // manual, and the solver is not even run for it.
    assert_eq!(
        flow.on_captcha_challenge(2, &solver, &image()),
        ChallengeOutcome::ManualRequired {
            reason: ManualReason::AutoAlreadyUsed
        }
    );
    assert_eq!(solver.calls.get(), 1);
}

#[test]
fn wrong_auto_answer_disables_auto_for_rest_of_login() {
    let mut flow = calibrated_flow();
    let solver = CountingSolver::solved(990);
    assert!(matches!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::AutoFilled { .. }
    ));
    let permit = flow.submit(true, 1_000, "AB12").expect("auto submit");
    flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);
    assert!(flow.auto_disabled_after_wrong());
    // Wrong captcha consumed credential budget + cooldown (gate).
    assert_eq!(flow.gate().consecutive_credential_failures(), 1);
    assert_eq!(flow.gate().cooldown_until_unix(), 1_030);

    // Fresh challenge: manual, solver not re-run, no retry loop.
    assert_eq!(
        flow.on_captcha_challenge(2, &solver, &image()),
        ChallengeOutcome::ManualRequired {
            reason: ManualReason::AutoDisabledAfterWrongAnswer
        }
    );
    assert_eq!(solver.calls.get(), 1);
    // Manual resubmit inside cooldown is refused; after it, allowed.
    assert_eq!(
        flow.submit(true, 1_010, "typed").err(),
        Some(GateRefusal::CoolingDown { until_unix: 1_030 })
    );
    let permit = flow
        .submit(true, 1_030, "typed")
        .expect("manual after cooldown");
    flow.record_success(permit);
}

#[test]
fn low_confidence_and_unsupported_fall_back_to_manual() {
    for (solver, reason) in [
        (CountingSolver::solved(899), ManualReason::LowConfidence),
        (
            CountingSolver::declining(SolveOutcome::LowConfidence),
            ManualReason::LowConfidence,
        ),
        (
            CountingSolver::declining(SolveOutcome::Unsupported),
            ManualReason::Unsupported,
        ),
    ] {
        let mut flow = calibrated_flow();
        assert_eq!(
            flow.on_captcha_challenge(1, &solver, &image()),
            ChallengeOutcome::ManualRequired { reason }
        );
        assert_eq!(solver.calls.get(), 1);
        let permit = flow.submit(true, 500, "typed").expect("manual submit");
        assert_eq!(flow.auto_attempts_used(), 0);
        flow.record_success(permit);
    }
}

#[test]
fn edited_auto_answer_is_a_manual_attempt() {
    let mut flow = calibrated_flow();
    let solver = CountingSolver::solved(960);
    // The pre-fill must actually happen, else this test passes
    // vacuously as a plain manual attempt with nothing edited.
    assert!(matches!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::AutoFilled { .. }
    ));
    // Student corrected the pre-fill: not an auto attempt.
    let permit = flow.submit(true, 1_000, "AB13").expect("edited submit");
    assert_eq!(flow.auto_attempts_used(), 0);
    flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);
    assert!(
        !flow.auto_disabled_after_wrong(),
        "student's own typo must not disable auto-fill"
    );
}

#[test]
fn gate_refusal_and_non_user_submit_spend_no_auto_attempt() {
    let mut flow = calibrated_flow();
    // Burn a manual failure to start a cooldown.
    let solver = CountingSolver::declining(SolveOutcome::Unsupported);
    let _ = flow.on_captcha_challenge(1, &solver, &image());
    let permit = flow.submit(true, 1_000, "typed").expect("manual submit");
    flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);

    // Fresh challenge auto-fills, but submission is gate-refused
    // during cooldown and non-user submission is always refused;
    // neither spends the one auto attempt.
    let solver = CountingSolver::solved(970);
    let _ = flow.on_captcha_challenge(2, &solver, &image());
    assert_eq!(
        flow.submit(false, 1_031, "AB12").err(),
        Some(GateRefusal::UserActionRequired),
        "solver/background can never submit"
    );
    assert_eq!(
        flow.submit(true, 1_010, "AB12").err(),
        Some(GateRefusal::CoolingDown { until_unix: 1_030 })
    );
    assert_eq!(flow.auto_attempts_used(), 0);
    let permit = flow
        .submit(true, 1_030, "AB12")
        .expect("auto after cooldown");
    assert_eq!(flow.auto_attempts_used(), 1);
    flow.record_success(permit);
}

#[test]
fn reset_for_new_login_resets_auto_but_never_the_gate() {
    let mut flow = calibrated_flow();
    let solver = CountingSolver::solved(990);
    assert!(matches!(
        flow.on_captcha_challenge(1, &solver, &image()),
        ChallengeOutcome::AutoFilled { .. }
    ));
    let permit = flow.submit(true, 1_000, "AB12").expect("auto submit");
    flow.record_failure(permit, FailureKind::CaptchaWrong, None, 1_000);
    assert!(flow.auto_disabled_after_wrong());

    flow.reset_for_new_login();
    assert_eq!(flow.auto_attempts_used(), 0);
    assert!(!flow.auto_disabled_after_wrong());
    // Gate budget/cooldown survive: reset is not a budget-reset button.
    assert_eq!(flow.gate().consecutive_credential_failures(), 1);
    assert_eq!(
        flow.submit(true, 1_010, "typed").err(),
        Some(GateRefusal::CoolingDown { until_unix: 1_030 })
    );
}

#[test]
fn challenge_outcome_debug_never_contains_the_answer() {
    let outcome = ChallengeOutcome::AutoFilled {
        answer: "SECRET9".to_string(),
        confidence_milli: 960,
    };
    let debug = format!("{outcome:?}");
    assert!(!debug.contains("SECRET9"), "debug leaked answer: {debug}");
}
