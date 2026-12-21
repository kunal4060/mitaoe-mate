use serde::Serialize;

/// Every failure the ERP data layer can report.
///
/// Variants are part of the app-facing API (mirrored by the FFI layer when
/// this crate joins the workspace), so add new variants rather than
/// reshaping existing ones. Payloads must never carry a password, cookie or
/// session token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum ErpError {
    /// The transport could not reach the ERP (offline, DNS, TLS).
    #[error("Network connection error")]
    NetworkError,
    /// The ERP answered with a server-side failure; carries a user-safe note.
    #[error("ERP server error: {0}")]
    ErpServerError(String),
    /// Login was rejected for a reason other than wrong credentials
    /// (locked account, disabled login, …); carries the ERP's wording.
    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("Invalid username or password")]
    InvalidCredentials,
    /// The session cookie jar no longer authenticates; re-login is needed.
    #[error("Your ERP sign-in expired.")]
    SessionExpired,
    /// The ERP wants a captcha solved before login proceeds. The app shows
    /// the challenge image to the student; this crate never solves one.
    #[error("Captcha verification required")]
    CaptchaRequired,
    /// The response body did not match any layout the parser knows.
    /// `page` is the `PageSpec` name; `detail` says what was missing.
    /// This is the "ERP layout changed" signal — never parse empty silently.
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
