//! Developer launch config, cache scope, in-app WebView session and recent ERP sidebar pages.

use serde::{Deserialize, Serialize};

use crate::client_config::InstallChannel;

/// Signed-in URLs for the in-app ERP WebView.
///
/// `start_url` is a session landing href: its path/query can carry
/// session-shaped values, so `Debug` shows only each URL's origin
/// (scheme + authority, userinfo stripped), never the href itself.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct WebSession {
    pub base_url: String,
    pub start_url: String,
}

/// `url` reduced to its origin label for `Debug`: `scheme://authority`
/// with any userinfo dropped, or `<redacted>` when it has no plain
/// scheme/authority (a relative href, whitespace/control characters).
/// Path, query and fragment — where session values live — never appear.
fn origin_label(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else {
        return "<redacted>".into();
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    let scheme_ok = !scheme.is_empty()
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    let authority_ok = !authority.is_empty()
        && authority
            .chars()
            .all(|c| !c.is_whitespace() && !c.is_control());
    if scheme_ok && authority_ok {
        format!("{scheme}://{authority}")
    } else {
        "<redacted>".into()
    }
}

impl std::fmt::Debug for WebSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("WebSession")
            .field("base_url", &origin_label(&self.base_url))
            .field("start_url", &origin_label(&self.start_url))
            .finish()
    }
}

/// A recently opened in-app ERP sidebar page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ErpRecentPage {
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub section: String,
}

/// Launch-time client tuning configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct DevConfig {
    pub session_reuse_minutes: u32,
    pub request_timeout_s: u32,
    pub debuggable: bool,
    pub clock_shift_min: i64,
}

/// Platform configuration passed into `Core::new` alongside the 4 platform I/O ports.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PlatformConfig {
    pub dev: DevConfig,
    /// The name the server shows for this phone ("OnePlus CPH2573").
    pub device_label: String,
    pub app_version_code: u64,
    pub app_version_name: String,
    pub install_channel: InstallChannel,
}

/// Which cached pages to clear in Developer settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum CacheScope {
    Semester,
    All,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Debug` must never carry the session landing href: origin only,
    /// no path/query/fragment, no userinfo, and a relative href (which
    /// is all path/query) redacts whole.
    #[test]
    fn web_session_debug_shows_origins_only() {
        let session = WebSession {
            base_url: "https://mitaoe.mastersofterp.in".into(),
            start_url:
                "https://user:secret@mitaoe.mastersofterp.in/erp/home?jsessionid=abc123#frag".into(),
        };
        let debug = format!("{session:?}");
        assert_eq!(
            debug,
            "WebSession { base_url: \"https://mitaoe.mastersofterp.in\", \
             start_url: \"https://mitaoe.mastersofterp.in\" }"
        );
        for leaked in ["secret", "jsessionid", "abc123", "/erp/home", "frag"] {
            assert!(!debug.contains(leaked), "Debug leaked {leaked}: {debug}");
        }

        let relative = WebSession {
            base_url: "https://mitaoe.mastersofterp.in/".into(),
            start_url: "/erp/home?token=abc123".into(),
        };
        let debug = format!("{relative:?}");
        assert!(debug.contains("start_url: \"<redacted>\""), "{debug}");
        assert!(!debug.contains("abc123"), "{debug}");
    }
}
