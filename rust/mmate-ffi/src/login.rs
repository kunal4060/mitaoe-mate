//! Login data types crossing the FFI boundary for the core-owned
//! manual-captcha login exports on `Core` (`account.rs`:
//! `fetch_login_challenge` / `refresh_login_captcha` /
//! `submit_login`), mapped by the Kotlin `LoginFlowGateway`
//! implementation in `features/login`.
//!
//! Types only — there is deliberately no standalone login handle
//! here. The earlier `ErpLoginFlow` export ran its own
//! `erp-client` on its own thread, which meant a second attempt
//! gate (budget/cooldown) split from the core session owner's
//! persisted gate, and a successful submit that authenticated
//! only that handle instead of adopting the session into the
//! core account state. Once the Kotlin gateway switched to the
//! core-owned exports, nothing called it, so it was removed
//! rather than left as a second, divergent login path. The one
//! attempt gate now lives in the core pending session.
//!
//! Auto-captcha is not used: the core's solver is uncalibrated
//! and declines, so every challenge is manual entry
//! (`NotCalibrated`); the `AutoFilled` arm stays only so the
//! mirrored contract the Kotlin gateway maps is total, and the
//! gateway additionally maps any auto outcome to manual while
//! uncalibrated. Submission is the student's tap only, through
//! `Core::submit_login`, and payment is absent by construction.

/// Why a challenge went to manual entry. Mirrors the manual
/// reasons the login flow distinguishes, plus the gateway-side
/// failure the Kotlin seam already names. With the declining
/// solver and uncalibrated policy, every real challenge today is
/// `NotCalibrated`; the rest exist so the mapping is total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginManualReason {
    AutoDisabled,
    NotCalibrated,
    LowConfidence,
    Unsupported,
    AutoAlreadyUsed,
    AutoDisabledAfterWrongAnswer,
    SolverAlreadyRanForChallenge,
    GatewayFailed,
}

/// What the UI should show for a challenge. `AutoFilled` is part
/// of the mirrored contract but unreachable through the
/// core-owned exports: the declining solver never produces an
/// answer, and the Kotlin gateway additionally maps any auto
/// outcome to manual while uncalibrated. `Debug` redacts the
/// answer to its length.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginCaptchaOutcome {
    AutoFilled {
        answer: String,
        confidence_milli: u32,
    },
    ManualRequired {
        reason: LoginManualReason,
    },
}

impl std::fmt::Debug for LoginCaptchaOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AutoFilled {
                answer,
                confidence_milli,
            } => f
                .debug_struct("AutoFilled")
                .field("answer_len", &answer.chars().count())
                .field("confidence_milli", confidence_milli)
                .finish(),
            Self::ManualRequired { reason } => f
                .debug_struct("ManualRequired")
                .field("reason", reason)
                .finish(),
        }
    }
}

/// One fetched challenge for the UI: image bytes to render (never
/// logged; `Debug` shows the length) and which fields the served
/// form actually carries. Form internals (action, hidden tokens,
/// field names) stay inside the core.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub struct LoginChallengeView {
    pub challenge_id: u64,
    pub captcha_image: Option<Vec<u8>>,
    pub captcha_content_type: Option<String>,
    pub has_captcha: bool,
    pub has_remember_me: bool,
    pub outcome: LoginCaptchaOutcome,
}

impl std::fmt::Debug for LoginChallengeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginChallengeView")
            .field("challenge_id", &self.challenge_id)
            .field(
                "captcha_image_len",
                &self.captcha_image.as_ref().map(Vec::len),
            )
            .field("has_captcha", &self.has_captcha)
            .field("has_remember_me", &self.has_remember_me)
            .field("outcome", &self.outcome)
            .finish()
    }
}

/// Why a login operation failed, at the granularity the UI's next
/// step needs. No variant carries ERP wording, a URL, or anything
/// the student typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginFailureKind {
    /// Never reached the ERP (offline/DNS/TLS). Nothing consumed.
    Network,
    InvalidCredentials,
    CaptchaWrong,
    CaptchaRequired,
    PasswordExpired,
    /// ERP-side lockout; the wait rides the core's error.
    LockedOut,
    /// Attempt-gate cooldown; the wait rides the core's error.
    CoolingDown,
    /// A submit is already in flight; this tap sent nothing.
    AttemptInFlight,
    /// The POST was sent but its outcome is unconfirmed. The gate
    /// already applied the abandon cooldown; never auto-retried.
    OutcomeUnknown,
    /// ERP answered with a server error or rejected the login for
    /// an unclassified reason (budget-counted by the gate).
    ErpUnavailable,
    /// The login page/response no longer matches a known layout.
    LayoutChanged,
    /// Refused before anything was sent (blank fields, no pending
    /// challenge, non-user-initiated submit).
    InvalidArgument,
    /// Panic across the boundary or another unexpected failure.
    Other,
}

/// Result of fetching a challenge through the core session
/// owner. A data enum, not a thrown error, so the Kotlin gateway
/// maps every arm exactly; fetch failures themselves throw the
/// core's `CoreError`, so `Failed` is not produced today — the
/// arm stays because the gateway already maps it, and removing
/// it would be a contract change for no gain.
#[derive(Debug, Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginFetch {
    Challenge {
        challenge: LoginChallengeView,
    },
    /// The core already holds an authenticated session; no
    /// captcha needed.
    AlreadySignedIn,
    Failed {
        kind: LoginFailureKind,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_view_redacts_image_and_answer() {
        let view = LoginChallengeView {
            challenge_id: 7,
            captcha_image: Some(vec![1, 2, 3]),
            captcha_content_type: Some("image/png".to_string()),
            outcome: LoginCaptchaOutcome::AutoFilled {
                answer: "Ab3d".to_string(),
                confidence_milli: 990,
            },
            has_captcha: true,
            has_remember_me: false,
        };
        let shown = format!("{view:?}");
        assert!(!shown.contains("Ab3d"), "{shown}");
        assert!(shown.contains("answer_len: 4"), "{shown}");
        assert!(shown.contains("captcha_image_len: Some(3)"), "{shown}");
    }
}
