//! The in-app ERP web view's session. The web view shares the app's cookie store
//! (`CookieManager`, see [`crate::store::cookies`]), so nothing is copied: this only makes sure the
//! session is signed in before the view loads ERP.

use page_client::ErpError;
use page_client::config::DEFAULT_BASE_URL;
use tracing::info;

use crate::{Core, traced};
use mmate_domain::dev::WebSession;
use mmate_domain::policy::problem::CoreError;

/// ERP's signed-in dashboard, opened first in the web view.
const START_PATH: &str = "/erp/content?";

impl Core {
    /// The signed-in session for the web view, after ERP confirmed it (signing in again with
    /// the saved password when it had expired). With `force`, signs in again first (the web
    /// view landed on ERP's login page, or the student asked). Fails like a fetch: OTP
    /// pending, password rejected, offline.
    pub async fn web_session(&self, flow: String, force: bool) -> Result<WebSession, CoreError> {
        traced("web_session", &flow, async {
            if force {
                let slot = self.current()?;
                // The demo account has no ERP session and asks the ERP
                // nothing: refuse before `relogin`, whose login would send
                // the demo credentials to the real ERP. `signed_in!`
                // refuses too, but only after this forced sign-in ran.
                crate::demo::refuse(&slot.read().await.account)?;
                let seen = slot.read().await.logins;
                self.relogin(&slot, seen).await?;
            }
            signed_in!(self, |client| client.verify_session())?;
            info!(force, "web session");
            Ok(WebSession {
                base_url: DEFAULT_BASE_URL.to_string(),
                start_url: format!("{DEFAULT_BASE_URL}{START_PATH}"),
            })
        })
        .await
    }
}

#[cfg(test)]
mod tests;
