//! Password + CAPTCHA login and session validation.

use log::Level;

use super::{AuthStage, MAX_PAGE_BYTES, PageClient, same_origin, send_error, strip_query};
use crate::error::{ErpError, ErpResult};
use crate::login::{self, Login, SignIn};

/// Resets `AuthStage::LoggingIn` back to `Idle` if `login` exits via an error or cancellation.
struct LoggingInGuard<'a> {
    client: &'a PageClient,
    active: bool,
}

impl<'a> LoggingInGuard<'a> {
    fn new(client: &'a PageClient) -> Self {
        Self {
            client,
            active: true,
        }
    }

    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for LoggingInGuard<'_> {
    fn drop(&mut self) {
        if self.active {
            let mut state = self.client.state();
            if matches!(state.auth_stage, AuthStage::LoggingIn) {
                state.auth_stage = AuthStage::Idle;
            }
        }
    }
}

impl PageClient {
    fn begin_auth_flow(&mut self, reason: &str) {
        self.auth_flow_id = self.auth_flow_id.saturating_add(1);
        self.state().auth_stage = AuthStage::LoggingIn;
        self.auth_log(Level::Info, "start", reason);
    }

    fn finish_login(&self, message: &str) {
        let mut state = self.state();
        state.session.set_authenticated(true);
        state.session.set_cookie_external(false);
        state.auth_stage = AuthStage::Idle;
        state.logged_in_at = Some(self.clock.now_unix());
        drop(state);
        self.auth_log(Level::Info, "finish", message);
    }

    /// Signs in, reusing restored cookies when ERP still accepts them and
    /// otherwise running the CAPTCHA login. Fails with
    /// [`ErpError::OTPRequired`] when ERP wants the emailed code; follow up
    /// with [`PageClient::submit_security_otp`].
    pub async fn login(&mut self) -> ErpResult<()> {
        let credentials = self.credentials.clone().ok_or_else(|| {
            ErpError::ConfigurationError("this client has no credentials to log in with".into())
        })?;
        self.begin_auth_flow("login requested");
        let mut guard = LoggingInGuard::new(self);

        if self.state().session.is_cookie_external() {
            self.auth_log(
                Level::Info,
                "session.restore",
                "validating restored session before fresh login",
            );
            match self.try_restore_existing_session().await {
                Ok(true) => {
                    self.state().auth_stage = AuthStage::Idle;
                    guard.disarm();
                    return Ok(());
                }
                Ok(false) => self.auth_log(
                    Level::Warn,
                    "session.restore",
                    "restored session could not be verified, falling back to full login",
                ),
                Err(error) => self.auth_log(
                    Level::Warn,
                    "session.restore",
                    format!(
                        "restored session validation failed, falling back to fresh login: {error}"
                    ),
                ),
            }
        }

        let mut machine = Login::new(
            &self.config.base_url,
            credentials.username.as_str(),
            credentials.password.as_str(),
            page_proto::captcha::solve_data_url,
            self.clock.now_unix(),
        );
        let result = self.run("login", &mut machine).await;
        self.auth_log(
            Level::Info,
            "login.attempt",
            format!(
                "{} login attempt(s), {} prelogin reload(s) in the last",
                machine.attempts(),
                machine.reloads()
            ),
        );
        let result = match result {
            Ok(result) => result,
            Err(error) => {
                // The attempt may have rotated the jar to a pre-login
                // session; the old authenticated state (CSRF/regno) no
                // longer describes the cookies held.
                self.reset_auth_state();
                return Err(error);
            }
        };
        match result {
            SignIn::SignedIn {
                csrf,
                registration_number,
            } => {
                let csrf = csrf.trim().to_string();
                if csrf.is_empty() || csrf.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
                    // No usable token: finishing would either report Ok
                    // unauthenticated or authenticate on a stale token
                    // left from the previous session.
                    self.reset_auth_state();
                    return Err(ErpError::SessionExpired);
                }
                let mut state = self.state();
                state.session.set_csrf_token(csrf);
                state.session.set_registration_number(registration_number);
                drop(state);
                self.finish_login("login completed successfully");
                guard.disarm();
                Ok(())
            }
            SignIn::OtpRequired { csrf, issued_at } => {
                let mut state = self.state();
                if let Some(csrf) = csrf {
                    state.session.set_csrf_token(csrf);
                }
                // A re-login that now wants the OTP is not signed in, even
                // if the session it replaced was: leaving it Authenticated
                // would let a fetch use (and, on the login bounce, clear)
                // the very challenge waiting for its code.
                state.session.set_authenticated(false);
                state.auth_stage = AuthStage::AwaitingOtp {
                    issued_at_unix_seconds: issued_at,
                };
                drop(state);
                guard.disarm();
                self.auth_log(Level::Info, "otp", "security OTP verification is required");
                Err(ErpError::OTPRequired(
                    "Additional verification is required.".to_string(),
                    issued_at,
                ))
            }
        }
    }

    pub async fn verify_session(&self) -> ErpResult<String> {
        let _validation = self.validation.write().await;
        self.check_authenticated_session(true)
            .await?
            .ok_or(ErpError::SessionExpired)?;
        self.registration_number()
    }

    /// Clears local auth state and the shared cookie jar (used after an out-of-band direct
    /// logout confirms ERP ended the session).
    pub fn clear_session(&mut self) {
        self.reset_session_state();
    }

    /// Sends `POST /erp/logout` with `_csrf` (and `authorizedID` when known) using the
    /// explicit `Cookie: JSESSIONID=<session_id>` header, never falling back to
    /// `external_cookie_header` or an empty jar, and never clearing `self.jar` on a transient
    /// 5xx before [`Self::confirm_logged_out_session`] confirms ERP invalidated the session.
    pub async fn logout_session(&mut self, session_id: &str) -> ErpResult<()> {
        let cookie = session_cookie_header(session_id)?;
        let own = self.is_own_session(session_id);
        self.logout_with_cookie(&cookie, own, own).await
    }

    /// Probes `GET /erp/content` with the explicit `Cookie: JSESSIONID=<session_id>` header
    /// in a single raw hop (without following redirects or falling back to
    /// `external_cookie_header`/empty jar) and returns `Ok(true)` ONLY if ERP affirmatively
    /// answers signed-out (a redirect to login, or a concrete ERP login form without
    /// `authorizedIDX`). Returns `Ok(false)` on any authenticated or ambiguous response so
    /// burn-after-proving fails closed.
    pub async fn confirm_logged_out_session(&self, session_id: &str) -> ErpResult<bool> {
        let cookie = session_cookie_header(session_id)?;
        let own = self.is_own_session(session_id);
        self.confirm_logged_out_with_cookie(&cookie, own).await
    }

    /// Whether `session_id` is the session this client itself holds. An
    /// explicit logout/confirm for some other session must neither use this
    /// client's CSRF/regno nor clear its (unrelated) session state.
    fn is_own_session(&self, session_id: &str) -> bool {
        self.current_session_cookie().is_some_and(|header| {
            crate::session::parse_cookie_pairs(&header)
                .iter()
                // Cookie names are case-sensitive: `jsessionid` is a
                // different cookie and must not claim this client's CSRF.
                .any(|(name, value)| name == "JSESSIONID" && value == session_id)
        })
    }

    /// Sends `POST /erp/logout` with `_csrf` (and `authorizedID` when known) using the
    /// current session cookies and transport, without mutating the cookie jar so
    /// [`Self::confirm_logged_out`] can verify that ERP actually invalidated this session.
    pub async fn logout(&self) -> ErpResult<()> {
        let cookie = self.current_session_cookie();
        let Some(cookie) = cookie else {
            self.reset_auth_state();
            return Ok(());
        };
        // An imported (external) cookie may belong to a different session
        // than the CSRF/regno still held from before the import: those
        // must not be posted with it. Fetch the token for this cookie
        // instead; the state cleared on success is still this client's.
        let trust_known_csrf = !self.state().session.is_cookie_external();
        self.logout_with_cookie(&cookie, true, trust_known_csrf)
            .await
    }

    /// Probes `GET /erp/content` with the current session cookies in a single raw hop
    /// (without following redirects) and returns `Ok(true)` ONLY if ERP affirmatively
    /// answers signed-out (a redirect to login, or a concrete ERP login form without
    /// `authorizedIDX`). Returns `Ok(false)` if ERP still serves an authenticated
    /// `/erp/content` page or any ambiguous non-signed-out response, so a burn-after-proving
    /// flow fails closed.
    pub async fn confirm_logged_out(&self) -> ErpResult<bool> {
        let Some(cookie) = self.current_session_cookie() else {
            return Ok(false);
        };
        self.confirm_logged_out_with_cookie(&cookie, true).await
    }

    fn current_session_cookie(&self) -> Option<String> {
        let external = {
            let state = self.state();
            state
                .session
                .is_cookie_external()
                .then(|| state.session.external_cookie_header().map(str::to_owned))
                .flatten()
        };
        external.or_else(|| self.cookie_header())
    }

    async fn logout_with_cookie(
        &self,
        cookie: &str,
        own: bool,
        trust_known_csrf: bool,
    ) -> ErpResult<()> {
        let (mut csrf, mut regno) = if own {
            let state = self.state();
            (
                state.session.csrf_token(),
                state
                    .session
                    .registration_number()
                    .map(|n| n.as_str().to_string()),
            )
        } else {
            (None, None)
        };
        if csrf.is_none() || !trust_known_csrf {
            // Probe /erp/content with the explicit cookie in a single hop without mutating
            // `self.jar`: a transient 5xx MUST fail closed and keep `self.jar` intact.
            match self.fetch_logout_csrf_single_hop(cookie).await? {
                LogoutCsrf::Found {
                    csrf: found_csrf,
                    regno: found_regno,
                } => {
                    csrf = Some(found_csrf);
                    // The probed page's regno replaces any held one: an
                    // untrusted held regno must not ride along just
                    // because the page did not repeat it.
                    if trust_known_csrf {
                        if found_regno.is_some() {
                            regno = found_regno;
                        }
                    } else {
                        regno = found_regno;
                    }
                }
                LogoutCsrf::AlreadyLoggedOut => {
                    if own {
                        let mut state = self.state();
                        state.session.set_authenticated(false);
                        state.auth_stage = AuthStage::Idle;
                        state.logged_in_at = None;
                    }
                    return Ok(());
                }
            }
        }
        let csrf = csrf.ok_or_else(|| super::missing_csrf_error("logout"))?;
        let mut body = format!("_csrf={}", page_proto::http::url_encode(&csrf));
        if let Some(regno) = regno {
            body.push_str("&authorizedID=");
            body.push_str(&page_proto::http::url_encode(&regno));
        }
        let request = page_proto::http::Request::post(self.config.url("/erp/logout"), body)
            .once()
            .header("Cookie", cookie);
        Self::log_request("logout.send", "POST", &request.url);
        let response = self
            .send_single_hop(request)
            .await
            .map_err(|error| send_error("logout.send", error))?;
        if let Some(error) = page_proto::http::erp_outage_error(response.status) {
            return Err(error);
        }
        match response.status {
            // A redirect counts only when it lands on the signed-out
            // pages; any other 3xx (304, a bounce elsewhere) proves
            // nothing about the session having ended.
            200..=299 => {
                // A 2xx alone proves nothing: a rejected CSRF can answer
                // 200 with the signed-in page, and marking the session
                // unauthenticated then would report a logout ERP never
                // did. Only a body with no signed-in markers counts.
                let response = response
                    .read_limited(MAX_PAGE_BYTES)
                    .await
                    .map_err(|error| send_error("logout.body", error))?;
                let text = response.text();
                let (_, regno) = page_proto::parser::page::extract_session_fields(&text);
                if regno.is_some() || text.contains("authorizedIDX") {
                    return Err(ErpError::ErpServerError(
                        "ERP still serves the signed-in page on logout".to_string(),
                    ));
                }
                if own {
                    let mut state = self.state();
                    state.session.set_authenticated(false);
                    state.auth_stage = AuthStage::Idle;
                    state.logged_in_at = None;
                }
                Ok(())
            }
            301 | 302 | 303 | 307 | 308
                if response.header("location").is_some_and(|location| {
                    is_logged_out_redirect(&self.config.base_url, location)
                }) =>
            {
                if own {
                    let mut state = self.state();
                    state.session.set_authenticated(false);
                    state.auth_stage = AuthStage::Idle;
                    state.logged_in_at = None;
                }
                Ok(())
            }
            status => Err(ErpError::ErpServerError(format!(
                "ERP returned HTTP {status} on logout"
            ))),
        }
    }

    async fn fetch_logout_csrf_single_hop(&self, cookie: &str) -> ErpResult<LogoutCsrf> {
        let request = login::content(&self.config.base_url, Some(cookie));
        Self::log_request("logout.csrf.send", "GET", &request.url);
        let response = self
            .send_single_hop(request)
            .await
            .map_err(|error| send_error("logout.csrf.send", error))?;
        if let Some(error) = page_proto::http::erp_outage_error(response.status) {
            return Err(error);
        }
        match response.status {
            500..=599 => Err(ErpError::ErpServerError(format!(
                "ERP returned HTTP {} loading logout CSRF",
                response.status
            ))),
            301 | 302 | 303 | 307 | 308 => {
                if response
                    .header("location")
                    .is_some_and(|location| is_logged_out_redirect(&self.config.base_url, location))
                {
                    Ok(LogoutCsrf::AlreadyLoggedOut)
                } else {
                    Err(ErpError::ErpServerError(format!(
                        "ERP returned unexpected HTTP {} redirect loading logout CSRF",
                        response.status
                    )))
                }
            }
            200 => {
                let response = response
                    .read_limited(MAX_PAGE_BYTES)
                    .await
                    .map_err(|error| send_error("logout.csrf.body", error))?;
                if !same_origin(&self.config.base_url, &response.url) {
                    // A transport that followed a redirect off-origin: its
                    // page (CSRF token or login form alike) is not ERP's.
                    return Err(ErpError::ErpServerError(
                        "ERP answered from another origin loading logout CSRF".to_string(),
                    ));
                }
                let text = response.text();
                let (csrf, regno) = page_proto::parser::page::extract_session_fields(&text);
                // A signed-out login form carries its own `_csrf`: check
                // for it first, or that token is posted to /erp/logout
                // (and rejected) instead of reporting already-logged-out.
                if regno.is_none()
                    && !text.contains("authorizedIDX")
                    && (page_proto::machine::is_login_url(&response.url)
                        || looks_like_login_html(&text))
                {
                    return Ok(LogoutCsrf::AlreadyLoggedOut);
                }
                if let Some(csrf) = csrf {
                    return Ok(LogoutCsrf::Found { csrf, regno });
                }
                Err(super::missing_csrf_error("logout"))
            }
            status => Err(ErpError::ErpServerError(format!(
                "ERP returned HTTP {status} loading logout CSRF"
            ))),
        }
    }

    async fn confirm_logged_out_with_cookie(&self, cookie: &str, own: bool) -> ErpResult<bool> {
        let request = login::content(&self.config.base_url, Some(cookie));
        Self::log_request("confirm_logged_out.send", "GET", &request.url);
        let response = self
            .send_single_hop(request)
            .await
            .map_err(|error| send_error("confirm_logged_out.send", error))?;
        if let Some(error) = page_proto::http::erp_outage_error(response.status) {
            return Err(error);
        }
        match response.status {
            500..=599 => Err(ErpError::ErpServerError(format!(
                "ERP returned HTTP {} checking logout",
                response.status
            ))),
            301 | 302 | 303 | 307 | 308 => {
                if response
                    .header("location")
                    .is_some_and(|location| is_logged_out_redirect(&self.config.base_url, location))
                {
                    if own {
                        self.reset_session_state();
                    }
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            200 => {
                let response = response
                    .read_limited(MAX_PAGE_BYTES)
                    .await
                    .map_err(|error| send_error("confirm_logged_out.body", error))?;
                if !same_origin(&self.config.base_url, &response.url) {
                    return Ok(false);
                }
                let text = response.text();
                let (_, regno) = page_proto::parser::page::extract_session_fields(&text);
                if regno.is_some() || text.contains("authorizedIDX") {
                    return Ok(false);
                }
                if page_proto::machine::is_login_url(&response.url) || looks_like_login_html(&text)
                {
                    if own {
                        self.reset_session_state();
                    }
                    return Ok(true);
                }
                Ok(false)
            }
            _ => Ok(false),
        }
    }

    /// Loads `/erp/content` with the current cookies. On success, stores the
    /// page's CSRF token and registration number and marks the session
    /// signed in. A bounce to the login page clears the session and returns
    /// `Ok(false)`.
    pub(super) async fn validate_authenticated_session(&self) -> ErpResult<bool> {
        self.check_authenticated_session(false).await
    }

    /// As [`Self::validate_authenticated_session`]; with
    /// `server_error_is_error`, an HTTP 5xx is `ErpServerError` instead of
    /// an expired session, so callers can tell an outage from a dead login.
    async fn check_authenticated_session(&self, server_error_is_error: bool) -> ErpResult<bool> {
        self.log_cookie_names("validate_authenticated_session.before_request");
        let external_header = {
            let state = self.state();
            state
                .session
                .is_cookie_external()
                .then(|| state.session.external_cookie_header().map(str::to_owned))
                .flatten()
        };
        let request = login::content(&self.config.base_url, external_header.as_deref());
        Self::log_request("validate_authenticated_session.send", "GET", &request.url);
        let response = self
            .send_request(request)
            .await
            .map_err(|error| send_error("validate_authenticated_session.send", error))?
            .read_limited(MAX_PAGE_BYTES)
            .await
            .map_err(|error| send_error("validate_authenticated_session.text", error))?;
        let checked =
            login::read_content(&response, server_error_is_error).inspect_err(|error| {
                log::warn!(target: super::NETWORK, "validate_authenticated_session: {error}");
            })?;
        let Some((csrf, registration_number)) = checked else {
            self.mark_session_expired(
                "validate_authenticated_session",
                &format!(
                    "ERP returned HTTP {} at {}",
                    response.status,
                    strip_query(&response.url)
                ),
            );
            return Ok(false);
        };
        let csrf = csrf.trim().to_string();
        if csrf.is_empty() || csrf.bytes().any(|byte| byte <= b' ' || byte == 0x7f) {
            // The page was served but its token is unusable: reporting
            // `true` would leave the session unauthenticated (or on a
            // stale token) while callers believe it validated.
            return Err(ErpError::ParseError(
                "ERP didn't respond as expected. Please try again.".into(),
            ));
        }
        let mut state = self.state();
        state.session.set_csrf_token(csrf);
        state.session.set_registration_number(registration_number);
        state.session.set_authenticated(true);
        if matches!(state.auth_stage, AuthStage::AwaitingOtp { .. }) {
            // ERP served the signed-in page, so no OTP is outstanding;
            // a snapshot must not resurrect the challenge.
            state.auth_stage = AuthStage::Idle;
        }
        Ok(true)
    }

    /// True when the session is signed in, validating restored cookies with
    /// ERP first if needed.
    pub(super) async fn ensure_authenticated_session(&self) -> ErpResult<bool> {
        if self.has_usable_session() {
            return Ok(true);
        }
        let _validation = self.validation.write().await;
        // Another request may have validated while this one waited.
        if self.has_usable_session() {
            return Ok(true);
        }
        let (authenticated, external) = {
            let state = self.state();
            (
                state.session.is_authenticated(),
                state.session.is_cookie_external(),
            )
        };
        if authenticated {
            log::info!(
                target: super::AUTH,
                "authenticated session is missing CSRF token or registration number, refreshing from ERP content"
            );
            return self.validate_authenticated_session().await;
        }
        if !external {
            return Ok(false);
        }
        self.try_restore_existing_session().await
    }

    fn has_usable_session(&self) -> bool {
        let state = self.state();
        state.session.is_authenticated()
            && state.session.csrf_token().is_some()
            && state.session.registration_number().is_some()
    }

    async fn try_restore_existing_session(&self) -> ErpResult<bool> {
        // Only an affirmative bounce to the login page (`Ok(false)`) ends
        // the restored session. A transport failure or a ERP 5xx says
        // nothing about the cookies: propagate it and keep them, or one
        // flaky-network fetch would wipe a saved session and force a fresh
        // password + OTP login.
        match self.validate_authenticated_session().await {
            Ok(true) => {
                self.state().session.set_cookie_external(false);
                self.auth_log(
                    Level::Info,
                    "session.restore",
                    "restored session validation succeeded",
                );
                Ok(true)
            }
            Ok(false) => {
                self.auth_log(
                    Level::Warn,
                    "session.restore",
                    "restored session was not accepted by ERP",
                );
                self.reset_session_state();
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }
}

enum LogoutCsrf {
    Found { csrf: String, regno: Option<String> },
    AlreadyLoggedOut,
}

fn session_cookie_header(session_id: &str) -> ErpResult<String> {
    let valid = !session_id.is_empty()
        && session_id.len() <= 512
        && session_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.');
    if !valid {
        return Err(ErpError::ConfigurationError(
            "invalid JSESSIONID for explicit logout".into(),
        ));
    }
    Ok(format!("JSESSIONID={session_id}"))
}

fn is_logged_out_redirect(base_url: &str, location: &str) -> bool {
    // A redirect to some other host's `/erp/login` proves nothing about
    // this session: only a same-origin target counts, and only on a path
    // segment boundary (`/erp/sessionXYZ` is not the session page).
    let Some(joined) = page_proto::http::join_url(base_url, location) else {
        return false;
    };
    if !same_origin(base_url, &joined) {
        return false;
    }
    if page_proto::machine::is_login_url(&joined) {
        return true;
    }
    let path = joined
        .split_once("://")
        .map_or(joined.as_str(), |(_, rest)| {
            rest.find('/')
                .and_then(|at| rest.get(at..))
                .unwrap_or_default()
        })
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    ["/erp/open/page", "/erp/session"].iter().any(|prefix| {
        path == *prefix
            || path
                .strip_prefix(prefix)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// Concrete ERP login form markers only: generic error pages mentioning "login" or "sign in"
/// must never be misclassified as a confirmed logout.
fn looks_like_login_html(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    // Each marker must end on a boundary: `/erp/loginXYZ`,
    // `/erp/prelogin/setupXYZ` and `erpLoginFormXYZ` are other pages,
    // and counting them would confirm a logout that never happened.
    let bounded = |marker: &str| {
        lower.match_indices(marker).any(|(at, _)| {
            matches!(
                lower
                    .get(at + marker.len()..)
                    .unwrap_or_default()
                    .chars()
                    .next(),
                None | Some('"' | '\'' | '?' | '#' | '/' | '>' | ' ' | '\t' | '\r' | '\n')
            )
        })
    };
    let form_id = lower.match_indices("erploginform").any(|(at, _)| {
        let before_ok = lower
            .get(..at)
            .unwrap_or_default()
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')));
        before_ok && bounded("erploginform")
    });
    form_id
        || bounded("/erp/prelogin/setup")
        || bounded("action=\"/erp/login")
        || bounded("action='/erp/login")
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::client::transport::{Hop, HopFuture, HopResponse, Transport, TransportError};
    use crate::config::ErpConfig;
    use crate::inputs::{Password, Username};
    use crate::session::SessionState;

    #[derive(Debug)]
    struct FailingTransport;

    impl Transport for FailingTransport {
        fn send(&self, _hop: Hop) -> HopFuture<'_> {
            Box::pin(async { Err(TransportError::Connect("offline".into())) })
        }

        fn pause(
            &self,
            _duration: std::time::Duration,
        ) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> {
            Box::pin(async {})
        }
    }

    struct ScriptedTransport {
        responses: Mutex<VecDeque<HopResponse>>,
        cookies_seen: Mutex<Vec<Option<String>>>,
    }

    impl std::fmt::Debug for ScriptedTransport {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            // Never the cookie values seen.
            formatter
                .debug_struct("ScriptedTransport")
                .field("responses", &self.responses)
                .field("cookies_seen", &"<redacted>")
                .finish()
        }
    }

    impl ScriptedTransport {
        fn new(responses: Vec<HopResponse>) -> Arc<Self> {
            Arc::new(Self {
                responses: Mutex::new(responses.into()),
                cookies_seen: Mutex::new(Vec::new()),
            })
        }
    }

    impl Transport for ScriptedTransport {
        fn send(&self, hop: Hop) -> HopFuture<'_> {
            let cookie = hop
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("cookie"))
                .map(|(_, v)| v.clone());
            self.cookies_seen.lock().unwrap().push(cookie);
            let resp = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("scripted response");
            Box::pin(async move { Ok(resp) })
        }
    }

    #[tokio::test]
    async fn failed_login_resets_auth_stage_to_idle() {
        let mut client = PageClient::builder()
            .transport(Arc::new(FailingTransport))
            .with_credentials(
                Username::parse("22BCE0001").unwrap(),
                Password::parse("pw").unwrap(),
            )
            .unwrap();
        assert!(client.login().await.is_err());
        assert_eq!(client.state().auth_stage, AuthStage::Idle);
    }

    #[tokio::test]
    async fn a_network_failure_keeps_the_restored_session() {
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(Arc::new(FailingTransport))
            .with_session(&SessionState {
                cookies: "JSESSIONID=restored".into(),
                csrf_token: None,
                registration_number: None,
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        assert!(client.ensure_authenticated_session().await.is_err());
        // The cookies survive for the next attempt; only a login bounce
        // from ERP itself may clear them.
        assert_eq!(
            client.cookie_header().as_deref(),
            Some("JSESSIONID=restored")
        );
    }

    #[tokio::test]
    async fn explicit_logout_and_confirm_ignore_stale_external_cookie_header() {
        let transport = ScriptedTransport::new(vec![
            HopResponse::whole(
                302,
                vec![("Location".into(), "/erp/login".into())],
                "https://portal.example/erp/logout".into(),
                Vec::new(),
            ),
            HopResponse::whole(
                302,
                vec![("Location".into(), "/erp/login".into())],
                "https://portal.example/erp/content".into(),
                Vec::new(),
            ),
        ]);
        let mut client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport.clone())
            .with_session(&SessionState {
                cookies: "JSESSIONID=STALE000000000000000000000000000".into(),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        // Force a stale external header that disagrees with the real session id.
        client
            .import_cookie_header("JSESSIONID=STALE000000000000000000000000000")
            .unwrap();

        let real_sid = "0123456789ABCDEF0123456789ABCDEF";
        client.logout_session(real_sid).await.unwrap();
        assert!(client.confirm_logged_out_session(real_sid).await.unwrap());
        assert_eq!(
            *transport.cookies_seen.lock().unwrap(),
            vec![
                Some(format!("JSESSIONID={real_sid}")),
                Some(format!("JSESSIONID={real_sid}")),
            ]
        );
    }

    #[tokio::test]
    async fn logout_session_with_missing_csrf_and_transient_500_fails_closed_and_keeps_jar() {
        let transport = ScriptedTransport::new(vec![HopResponse::whole(
            500,
            Vec::new(),
            "https://portal.example/erp/content".into(),
            b"Internal Server Error".to_vec(),
        )]);
        let sid = "0123456789ABCDEF0123456789ABCDEF";
        let mut client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport.clone())
            .with_session(&SessionState {
                cookies: format!("JSESSIONID={sid}"),
                csrf_token: None,
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();

        let err = client.logout_session(sid).await.unwrap_err();
        assert!(matches!(err, ErpError::ErpServerError(_)), "{err:?}");
        // Must NOT wipe the cookie jar on a transient 500!
        assert_eq!(
            client.cookie_header().as_deref(),
            Some("JSESSIONID=0123456789ABCDEF0123456789ABCDEF")
        );
        assert_eq!(
            *transport.cookies_seen.lock().unwrap(),
            vec![Some(format!("JSESSIONID={sid}"))]
        );
    }

    #[tokio::test]
    async fn confirm_logged_out_rejects_http_200_error_page_mentioning_login() {
        let error_html =
            b"<html><body><h1>Service Error</h1><p>Please login again later.</p></body></html>";
        let transport = ScriptedTransport::new(vec![HopResponse::whole(
            200,
            vec![("Content-Type".into(), "text/html".into())],
            "https://portal.example/erp/content".into(),
            error_html.to_vec(),
        )]);
        let sid = "0123456789ABCDEF0123456789ABCDEF";
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport)
            .with_session(&SessionState {
                cookies: format!("JSESSIONID={sid}"),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();

        assert!(!client.confirm_logged_out_session(sid).await.unwrap());
        assert!(client.cookie_header().is_some());
    }

    #[test]
    fn logged_out_redirect_must_be_same_origin_on_a_segment_boundary() {
        let base = "https://portal.example";
        assert!(is_logged_out_redirect(base, "/erp/login"));
        assert!(is_logged_out_redirect(base, "/erp/session/expired"));
        assert!(!is_logged_out_redirect(
            base,
            "https://evil.example/erp/login"
        ));
        assert!(!is_logged_out_redirect(base, "//evil.example/erp/login"));
        assert!(!is_logged_out_redirect(base, "/erp/sessionXYZ"));
        assert!(!is_logged_out_redirect(base, "/erp/content"));
    }

    #[test]
    fn looks_like_login_html_requires_concrete_erp_markers() {
        assert!(looks_like_login_html(
            r#"<form id="erpLoginForm" method="post"></form>"#
        ));
        assert!(looks_like_login_html(
            r#"<form action="/erp/prelogin/setup"></form>"#
        ));
        assert!(looks_like_login_html(
            r#"<form action="/erp/login">Sign in</form>"#
        ));
        assert!(!looks_like_login_html(
            r#"<html><body><h1>500 Error</h1><p>Please login or sign in again.</p></body></html>"#
        ));
        assert!(!looks_like_login_html(
            r#"<html><body>Session timed out error</body></html>"#
        ));
        // Prefixes of other pages are not the login form.
        assert!(!looks_like_login_html(
            r#"<form action="/erp/loginHelp">Help</form>"#
        ));
        assert!(!looks_like_login_html(
            r#"<form action="/erp/prelogin/setupHelp"></form>"#
        ));
        assert!(!looks_like_login_html(
            r#"<form id="noterploginformx"></form>"#
        ));
        assert!(looks_like_login_html(
            r#"<form action="/erp/login?next=/erp/content">Sign in</form>"#
        ));
    }

    #[tokio::test]
    async fn logout_200_with_signed_in_page_is_not_a_logout() {
        let content_html = br#"<html><input name="_csrf" value="csrf-2"><input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;
        let transport = ScriptedTransport::new(vec![HopResponse::whole(
            200,
            vec![("Content-Type".into(), "text/html".into())],
            "https://portal.example/erp/logout".into(),
            content_html.to_vec(),
        )]);
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport)
            .with_session(&SessionState {
                cookies: "JSESSIONID=abc".into(),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        assert!(client.logout().await.is_err());
        assert!(client.is_authenticated());
        assert_eq!(client.cookie_header().as_deref(), Some("JSESSIONID=abc"));
    }

    #[tokio::test]
    async fn verify_session_uses_rotated_jar_cookie_after_external_resume() {
        let content_html = br#"<html><input name="_csrf" value="csrf-2"><input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;
        let transport = ScriptedTransport::new(vec![
            HopResponse::whole(
                200,
                vec![
                    ("Content-Type".into(), "text/html".into()),
                    ("Set-Cookie".into(), "JSESSIONID=ROTATED; Path=/".into()),
                ],
                "https://portal.example/erp/content".into(),
                content_html.to_vec(),
            ),
            HopResponse::whole(
                200,
                vec![("Content-Type".into(), "text/html".into())],
                "https://portal.example/erp/content".into(),
                content_html.to_vec(),
            ),
        ]);
        // Bare external cookie resume: first verify sends the external cookie, receives
        // a rotated Set-Cookie into the jar, and marks the session authenticated.
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport.clone())
            .with_session(&SessionState {
                cookies: "JSESSIONID=INITIAL".into(),
                csrf_token: None,
                registration_number: None,
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();

        assert_eq!(client.verify_session().await.unwrap(), "22BCE0001");
        assert!(client.is_authenticated());
        assert!(!client.state().session.is_cookie_external());
        assert_eq!(client.state().session.external_cookie_header(), None);

        // Second verify_session must use the rotated jar cookie, never the stale initial header.
        assert_eq!(client.verify_session().await.unwrap(), "22BCE0001");
        assert_eq!(
            *transport.cookies_seen.lock().unwrap(),
            vec![
                Some("JSESSIONID=INITIAL".into()),
                Some("JSESSIONID=ROTATED".into()),
            ]
        );
    }

    #[tokio::test]
    async fn verify_session_after_authenticated_resume_does_not_shadow_rotated_cookie() {
        let content_html = br#"<html><input name="_csrf" value="csrf-2"><input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;
        let transport = ScriptedTransport::new(vec![
            HopResponse::whole(
                200,
                vec![
                    ("Content-Type".into(), "text/html".into()),
                    ("Set-Cookie".into(), "JSESSIONID=ROTATED; Path=/".into()),
                ],
                "https://portal.example/erp/content".into(),
                content_html.to_vec(),
            ),
            HopResponse::whole(
                200,
                vec![("Content-Type".into(), "text/html".into())],
                "https://portal.example/erp/content".into(),
                content_html.to_vec(),
            ),
        ]);
        // Authenticated resume (has csrf_token + registration_number): set_authenticated(true)
        // clears external_cookie_header immediately so subsequent rotations are never shadowed.
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport.clone())
            .with_session(&SessionState {
                cookies: "JSESSIONID=INITIAL".into(),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();

        assert!(client.is_authenticated());
        assert_eq!(client.state().session.external_cookie_header(), None);

        assert_eq!(client.verify_session().await.unwrap(), "22BCE0001");
        assert_eq!(client.verify_session().await.unwrap(), "22BCE0001");
        assert_eq!(
            *transport.cookies_seen.lock().unwrap(),
            vec![
                Some("JSESSIONID=INITIAL".into()),
                Some("JSESSIONID=ROTATED".into()),
            ]
        );
    }
}
