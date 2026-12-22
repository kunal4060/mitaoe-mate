//! Login that answers ERP's security OTP by itself: from a code source,
//! or (feature `reqwest`) from Gmail.

#[cfg(feature = "reqwest")]
use std::collections::HashSet;
use std::future::Future;
use std::time::{Duration, Instant};

use log::Level;

use super::PageClient;
use crate::error::{ErpError, ErpResult};
#[cfg(feature = "reqwest")]
use crate::gmail::{self, GmailAccess, GmailOtpError};

/// What [`PageClient::login_with_gmail_otp`] did.
#[cfg(feature = "reqwest")]
#[derive(Debug)]
pub struct EmailOtpLogin {
    /// `Ok` when signed in. `Err(OTPRequired)` when the OTP still has to be
    /// entered (Gmail had no usable email); the session is then waiting for
    /// [`PageClient::submit_security_otp`] as after a plain login.
    pub result: ErpResult<()>,
    /// Why Gmail could not supply the OTP, if it was asked.
    pub gmail_error: Option<GmailOtpError>,
}

#[cfg(feature = "reqwest")]
impl PageClient {
    /// Logs in, and if ERP asks for the emailed security OTP, reads it from
    /// Gmail with `gmail` (waiting up to `wait` for the email) and submits
    /// it. A code ERP rejects is skipped and the next email is tried.
    pub async fn login_with_gmail_otp(
        &mut self,
        gmail: Option<&GmailAccess>,
        wait: Duration,
    ) -> EmailOtpLogin {
        let (message, mut issued_at) = match self.login().await {
            Err(ErpError::OTPRequired(message, issued_at)) => (message, issued_at),
            other => {
                return EmailOtpLogin {
                    result: other,
                    gmail_error: None,
                };
            }
        };
        let otp_required = |issued_at| Err(ErpError::OTPRequired(message.clone(), issued_at));
        let Some(gmail) = gmail else {
            return EmailOtpLogin {
                result: otp_required(issued_at),
                gmail_error: None,
            };
        };

        let deadline = Instant::now().checked_add(wait);
        let mut tried = HashSet::new();
        let mut tried_codes = HashSet::new();
        let mut submissions = 0usize;
        loop {
            let remaining =
                deadline.map_or(wait, |end| end.saturating_duration_since(Instant::now()));
            // One look even with `wait` zero, but no further code is read
            // or submitted once the deadline has passed.
            if remaining.is_zero() && !tried.is_empty() {
                return EmailOtpLogin {
                    result: otp_required(issued_at),
                    gmail_error: None,
                };
            }
            let found = match gmail::wait_for_otp(gmail, issued_at, remaining, &tried).await {
                Ok(found) => found,
                Err(error) => {
                    self.auth_log(
                        Level::Info,
                        "otp.gmail",
                        format!("no OTP from Gmail: {}", error.code()),
                    );
                    return EmailOtpLogin {
                        result: otp_required(issued_at),
                        gmail_error: Some(error),
                    };
                }
            };
            let remaining =
                deadline.map_or(wait, |end| end.saturating_duration_since(Instant::now()));
            if remaining.is_zero() && !(wait.is_zero() && tried.is_empty()) {
                return EmailOtpLogin {
                    result: otp_required(issued_at),
                    gmail_error: None,
                };
            }
            // The same rejected code in another email must not be
            // submitted again: each rejection may count against the
            // challenge. Skip to the next message instead.
            if tried_codes.contains(&found.code) {
                if tried.len() >= 10 || !tried.insert(found.message_id) {
                    return EmailOtpLogin {
                        result: otp_required(issued_at),
                        gmail_error: None,
                    };
                }
                continue;
            }
            submissions += 1;
            match self.submit_security_otp(&found.code).await {
                Ok(()) => {
                    gmail::tidy_up(gmail, &found.message_id).await;
                    self.auth_log(Level::Info, "otp.gmail", "OTP read from Gmail and accepted");
                    return EmailOtpLogin {
                        result: Ok(()),
                        gmail_error: None,
                    };
                }
                // An older email's code: ERP rejects it and the challenge
                // stays open, so look for a newer one.
                Err(ErpError::AuthenticationFailed(_)) => {
                    // ERP may have re-issued the code on the rejected
                    // submit; search from the new issue time, not the old.
                    if let Some(updated) = self.otp_issued_at() {
                        issued_at = updated;
                    }
                    tried_codes.insert(found.code);
                    // At the cap (or if Gmail hands back a message already
                    // rejected) the challenge is still open for a code
                    // entered by hand, so say so rather than reporting a
                    // failed login, and never spin on the same message.
                    // The cap counts submissions, so it is 10, not 11.
                    if submissions >= 10 || !tried.insert(found.message_id) {
                        return EmailOtpLogin {
                            result: otp_required(issued_at),
                            gmail_error: None,
                        };
                    }
                }
                Err(error) => {
                    return EmailOtpLogin {
                        result: Err(error),
                        gmail_error: None,
                    };
                }
            }
        }
    }
}

impl PageClient {
    /// Logs in, and if ERP asks for the emailed security OTP, asks
    /// `next_code` for one (with when the OTP was issued, how long is left,
    /// and the codes ERP already rejected) and submits it, until ERP takes
    /// one or `wait` runs out. `Err(OTPRequired)` when no code came: the
    /// session is then waiting for [`PageClient::submit_security_otp`].
    pub async fn login_with_otp_from<F, Fut>(
        &mut self,
        wait: Duration,
        mut next_code: F,
    ) -> ErpResult<()>
    where
        F: FnMut(u64, Duration, Vec<String>) -> Fut,
        Fut: Future<Output = Option<String>>,
    {
        let (message, mut issued_at) = match self.login().await {
            Err(ErpError::OTPRequired(message, issued_at)) => (message, issued_at),
            other => return other,
        };
        let deadline = Instant::now().checked_add(wait);
        let mut tried: Vec<String> = Vec::new();
        loop {
            let remaining =
                deadline.map_or(wait, |end| end.saturating_duration_since(Instant::now()));
            if remaining.is_zero() || tried.len() >= 10 {
                return Err(ErpError::OTPRequired(message, issued_at));
            }
            let Some(code) = next_code(issued_at, remaining, tried.clone()).await else {
                self.auth_log(Level::Info, "otp.forwarded", "no OTP arrived in time");
                return Err(ErpError::OTPRequired(message, issued_at));
            };
            // The submit trims the code, so the duplicate check must too:
            // " 123456 " after "123456" is the same rejected code, and
            // resubmitting it may count against the challenge.
            let code = code.trim().to_string();
            // A code ERP already rejected must not be submitted again:
            // each rejection may count against the challenge. (The Gmail
            // path above skips duplicates the same way.)
            if tried.contains(&code) {
                return Err(ErpError::OTPRequired(message, issued_at));
            }
            if deadline.is_some_and(|end| Instant::now() >= end) {
                self.auth_log(Level::Info, "otp.forwarded", "OTP arrived after the wait");
                return Err(ErpError::OTPRequired(message, issued_at));
            }
            match self.submit_security_otp(&code).await {
                Ok(()) => {
                    self.auth_log(Level::Info, "otp.forwarded", "forwarded OTP accepted");
                    return Ok(());
                }
                // An older mail's code: the challenge stays open. A code
                // already rejected (or not even well-formed, which fails
                // before any request) must not spin this loop until the
                // deadline, growing `tried` without bound.
                Err(ErpError::AuthenticationFailed(_)) => {
                    if let Some(updated) = self.otp_issued_at() {
                        issued_at = updated;
                    }
                    if !tried.contains(&code) {
                        tried.push(code);
                    } else {
                        return Err(ErpError::OTPRequired(message, issued_at));
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }
}
