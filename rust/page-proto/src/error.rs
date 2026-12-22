use serde::Serialize;

/// Every failure the ERP client can report.
///
/// The variants and their payloads are part of the Dart API (mirrored by the
/// FFI crate), so add new variants rather than reshaping existing ones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum ErpError {
    #[error("Network connection error")]
    NetworkError,
    #[error("ERP server error: {0}")]
    ErpServerError(String),
    #[error("Authentication failed: {0}")]
    AuthenticationFailed(String),
    #[error("Couldn't read your registration number from ERP.")]
    RegistrationParsingError,
    #[error("Invalid username or password")]
    InvalidCredentials,
    #[error("Your ERP sign-in expired.")]
    SessionExpired,
    #[error("Couldn't read ERP's response.")]
    ParseError(String),
    #[error("{0}")]
    ConfigurationError(String),
    #[error("Captcha verification required")]
    CaptchaRequired,
    #[error("Invalid response from server")]
    InvalidResponse,
    /// ERP wants the emailed security OTP. Carries a message and the unix
    /// time (seconds) the challenge was issued.
    #[error("Verification code required: {0}")]
    OTPRequired(String, u64),
    /// ERP is down or too slow to answer, as opposed to the phone being
    /// offline. Carries what happened, worded for the user.
    #[error("ERP is unavailable: {0}")]
    ErpUnavailable(String),
    /// ERP said the submitted security OTP has expired; carries ERP's text.
    #[error("OTP expired: {0}")]
    OtpExpired(String),
}

pub type ErpResult<T> = Result<T, ErpError>;
