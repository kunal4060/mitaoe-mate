//! Gmail OAuth grant handed to the server for offline sign-in (secrets redacted).
//! The connected-account / OTP auto-fill types are gone with the core Gmail flow;
//! this grant remains for the frozen remote-server surface.

use std::fmt;

/// Gmail OAuth grant handed to the server for offline sign-in.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub struct GmailGrant {
    pub refresh_token: String,
    pub client_id: String,
    pub client_secret: Option<String>,
    pub delete_after_reading: bool,
}

impl fmt::Debug for GmailGrant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GmailGrant")
            .field("delete_after_reading", &self.delete_after_reading)
            .field("has_secret", &self.client_secret.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gmail_grant_secrets_are_redacted_in_debug() {
        let grant = GmailGrant {
            refresh_token: "gmail-refresh-secret".into(),
            client_id: "123.apps.googleusercontent.com".into(),
            client_secret: Some("gmail-client-secret".into()),
            delete_after_reading: true,
        };
        let rendered = format!("{grant:?}");
        assert!(!rendered.contains("gmail-refresh-secret"));
        assert!(!rendered.contains("gmail-client-secret"));
    }
}
