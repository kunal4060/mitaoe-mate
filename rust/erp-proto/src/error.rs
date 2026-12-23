use serde::Serialize;

/// Every failure the ERP data layer can report.
///
/// Variants are part of the app-facing API (mirrored by the FFI layer when
/// this crate joins the workspace), so add new variants rather than
/// reshaping existing ones. Payloads must never carry a password, cookie or
/// session token.
///
/// The auth-relevant variants are deliberately distinct (RED-TEAM-2 P0-4):
/// captcha-required, captcha-wrong, locked-out, session-expired,
/// invalid-credentials and password-expired must never collapse into one
/// "retry" — a misclassified failure replaying the same credentials is the
/// fastest route to a real ERP lockout. [`crate::auth`] classifies every
/// variant into a [`crate::auth::FailureKind`] with exactly one next step,
/// and no next step replays credentials automatically.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum ErpError {
    /// The transport could not reach the ERP (offline, DNS, TLS).
    #[error("Network connection error")]
    NetworkError,
    /// The ERP answered with a server-side failure; carries a user-safe note.
    #[error("ERP server error: {0}")]
    ErpServerError(String),
    /// Login was rejected for a reason other than wrong credentials
    /// (disabled login, unprovisioned account, …); carries the ERP's
    /// wording. A recognised lockout is [`ErpError::LockedOut`], not this.
    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("Invalid username or password")]
    InvalidCredentials,
    /// The ERP says the password itself has expired / must be changed.
    /// Distinct from [`ErpError::InvalidCredentials`]: replaying the same
    /// password can never succeed, so the only exit is changing it on the
    /// ERP. Whether MasterSoft prints such a signal is unverified \[O\];
    /// the variant exists so the signal, once captured, has somewhere
    /// exact to land instead of being folded into "wrong password".
    #[error("Your ERP password has expired. Change it on the ERP portal.")]
    PasswordExpired,
    /// The account is locked out (too many failed attempts, or an
    /// administrative lock). `retry_after_secs` is the ERP-printed wait
    /// when it prints one; `None` means the duration is unknown and the
    /// app must not guess one — the attempt gate blocks login for a
    /// bounded cap ([`crate::auth::UNKNOWN_LOCKOUT_CAP_SECS`], 30
    /// minutes) and then allows exactly one user-initiated attempt.
    /// Lockout policy itself is
    /// unverified and must be sourced by asking, never by probing with
    /// failed logins (docs/ERP-MECHANICS.md §1.8).
    #[error("Your ERP account is locked. Try again later or contact the college office.")]
    LockedOut { retry_after_secs: Option<u64> },
    /// The session cookie jar no longer authenticates; re-login is needed.
    /// Caches stay valid and keep rendering; this is a nudge, not a wipe.
    #[error("Your ERP sign-in expired.")]
    SessionExpired,
    /// The ERP wants a captcha solved before login proceeds. The app shows
    /// the challenge image to the student; the auto-solver
    /// ([`crate::captcha_solver`]) is wired in but uncalibrated and
    /// declines, so manual entry is the only path that can submit
    /// until measured accuracy meets its enable bar.
    /// This is not a failure of the student and does not consume the
    /// credential attempt budget (see [`crate::auth::AttemptGate`]).
    #[error("Captcha verification required")]
    CaptchaRequired,
    /// The captcha answer was wrong. Distinct from
    /// [`ErpError::InvalidCredentials`] (the password may be fine) and
    /// from [`ErpError::CaptchaRequired`] (a fresh challenge is needed).
    /// Whether a wrong captcha counts toward ERP lockout is unverified
    /// \[O\], so the attempt gate treats it as credential-adjacent:
    /// explicit user action plus backoff before any new attempt.
    #[error("The captcha answer was incorrect")]
    CaptchaWrong,
    /// The response body did not match any layout the parser knows.
    /// `page` is the `PageSpec` name; `detail` says what was missing.
    /// This is the "ERP layout changed" signal — never parse empty silently.
    /// Classified as drift: keep the good cache, warn, do not retry-storm.
    #[error("Couldn't read the ERP {page} page: {detail}")]
    UnrecognisedLayout { page: String, detail: String },
    /// A required `PageSpec` argument was missing or malformed. Raised
    /// before any sign-in or network use.
    #[error("Invalid argument: {0}")]
    InvalidArgument(String),
    /// The page's request builder is still a stub. ERP structure and menu
    /// labels are recon-verified, but paths are session-encrypted and the
    /// request mechanics (form fields, popup endpoints, toggle posts) are
    /// not captured yet, so no request may be sent for this page.
    #[error("ERP request mechanics pending capture for page: {0}")]
    ReconPending(String),
    #[error("{0}")]
    ConfigurationError(String),
}

pub type ErpResult<T> = Result<T, ErpError>;

impl ErpError {
    /// Convenience constructor for parser layout failures.
    pub fn layout(page: &str, detail: impl Into<String>) -> Self {
        ErpError::UnrecognisedLayout {
            page: page.to_string(),
            detail: detail.into(),
        }
    }
}
