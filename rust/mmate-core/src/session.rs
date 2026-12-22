//! Sign-in to the real MasterSoft ERP (`erp-client`: manual captcha, one
//! `AttemptGate` permit = one login POST, host-pinned to
//! `https://mitaoe.mastersofterp.in`), and sign-out.
//!
//! The legacy page-client login is gone from this path and must stay gone:
//! it auto-solves captchas, expects an emailed OTP MasterSoft does not
//! send, and replays the saved password when a session expires. A real
//! password now goes only into `erp-client`'s gated submit, typed by the
//! student for that attempt; nothing signs in automatically, ever
//! (`AUTOMATIC_CREDENTIAL_REPLAY = false`). When ERP ends a session, the
//! answer is a manual sign-in again, not a silent replay. Payment is
//! never part of sign-in (fees are read-only display elsewhere).

use std::sync::Arc;

use erp_client::{ChallengeFetch, ClientError, LoginCredentials, SessionState as ErpSessionState};
use page_client::inputs::OtpCode;
use page_client::types::PersistedErpSession;
use tracing::{info, warn};

use crate::remote::route;
use crate::store::account::{AccountFile, PreparedSeal, SavedPassword};
use crate::store::cookies::SessionCookies;
use crate::{
    ACCOUNT, Account, Core, SESSION, STUDENT_FILES, Session, Slot, demo, obs, traced, traced_sync,
};
use mmate_domain::account::SavedAccount;
use mmate_domain::account::SignIn;
use mmate_domain::client_config::SCOPE_ERP_LOGIN;
use mmate_domain::foundations::secret::SecretString;
use mmate_domain::policy::problem::{CoreError, OtpRejection};
use mmate_domain::policy::sync_health::SyncResume;

/// Compile-time guard on the one rule this module exists to keep: no
/// automatic credential replay, in any build.
const _: () = assert!(!erp_proto::auth::AUTOMATIC_CREDENTIAL_REPLAY);

/// A manual-captcha challenge for the sign-in screen: show the image, the
/// student types the answer, [`Core::submit_login`] sends the one gated
/// attempt. No auto-solver pre-fill is surfaced — manual entry is the
/// flow (the solver is uncalibrated and declines; even a future pre-fill
/// would still need the student's tap, never an automatic submit).
#[derive(Clone, PartialEq, Eq)]
pub struct LoginChallengeView {
    pub id: u64,
    pub captcha_image: Option<Vec<u8>>,
    pub captcha_content_type: Option<String>,
    pub has_captcha: bool,
    pub has_remember_me: bool,
}

impl std::fmt::Debug for LoginChallengeView {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("LoginChallengeView")
            .field("id", &self.id)
            .field(
                "captcha_image_len",
                &self.captcha_image.as_ref().map(Vec::len),
            )
            .field("has_captcha", &self.has_captcha)
            .field("has_remember_me", &self.has_remember_me)
            .finish_non_exhaustive()
    }
}

/// What [`Core::fetch_login_challenge`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoginChallengeFetch {
    Challenge(LoginChallengeView),
    /// The ERP jar already authenticates (Remember-Me survived): the
    /// session is installed and saved, no captcha or password was sent.
    AlreadySignedIn,
}

/// The one answer when a session is dead and only the student can revive
/// it: no silent replay of the saved password, ever.
pub(crate) fn manual_sign_in_needed() -> CoreError {
    CoreError::Other {
        reason: "Your ERP sign-in expired. Sign in again to continue.".into(),
    }
}

impl Core {
    /// The saved account's username; None without a saved password (one restored from
    /// another phone, which the student types again). A password the Keystore didn't open just
    /// now still counts: it is there, and opens on a later try.
    pub fn signed_in_user(&self, flow: String) -> Option<String> {
        if self.is_demo_preview() {
            return Some(demo::USERNAME.into());
        }
        traced_sync("signed_in_user", &flow, || Ok(self.read_account()))
            .ok()
            .flatten()
            .filter(|saved| !matches!(saved.password, SavedPassword::Gone))
            .map(|saved| saved.username)
    }

    /// The saved username and the registration number ERP gave (the Gmail sign-in checks the
    /// college account against it). The password is [`Core::saved_password`]'s, and whether
    /// ERP rejected it the [`mmate_domain::account::AccountStatus`].
    pub fn saved_account(&self, flow: String) -> Option<SavedAccount> {
        if self.is_demo_preview() {
            return Some(SavedAccount {
                username: demo::USERNAME.into(),
                registration_number: Some(demo::USERNAME.into()),
            });
        }
        traced_sync("saved_account", &flow, || Ok(self.read_account()))
            .ok()
            .flatten()
            .map(|account| SavedAccount {
                // An account saved before this field: the saved session has it, if it's this
                // student's.
                registration_number: account.registration_number.or_else(|| {
                    self.read::<PersistedErpSession>(SESSION)
                        .filter(|saved| saved.username.eq_ignore_ascii_case(&account.username))
                        .and_then(|saved| saved.registration_number)
                }),
                username: account.username,
            })
    }

    /// The saved password, in debuggable builds only; None when absent, in demo, or in a
    /// non-debuggable (release) build. Never logged. No release screen reveals it (the
    /// Account page deliberately has no saved-password field), so the FFI export must not
    /// hand the plaintext to any release caller that reaches it; a future release reveal
    /// needs a deliberate design (e.g. screen-lock proof checked here), not just a UI gate.
    pub fn saved_password(&self, flow: String) -> Option<String> {
        if self.is_demo_preview() || !crate::dev::debuggable(&self.shared) {
            return None;
        }
        traced_sync("saved_password", &flow, || Ok(self.read_account()))
            .ok()
            .flatten()
            .and_then(|saved| saved.password().map(str::to_owned))
    }

    /// Signs in with username + password in one call, for a login page
    /// that presents no captcha. Serialized on `Shared::session_turn`
    /// like every session transition. When ERP presents a captcha (the
    /// normal MasterSoft case), nothing is submitted: the challenge is
    /// left pending and this answers an error telling the student a
    /// captcha is needed — the sign-in screen then shows
    /// [`Core::fetch_login_challenge`]'s image and sends the typed answer
    /// through [`Core::submit_login`]. The password is never submitted
    /// without that manual step, and never through the legacy client.
    pub async fn sign_in(
        &self,
        flow: String,
        username: String,
        password: String,
    ) -> Result<SignIn, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        let account = Account {
            username: username.trim().to_uppercase(),
            password: SecretString::from(password),
            registration_number: None,
        };
        traced("sign_in", &flow, async {
            if demo::is(&account) {
                // The demo username is reserved: a wrong password for it is
                // refused here, never tried on ERP as a real sign-in.
                if account.password.expose() != demo::PASSWORD {
                    return Err(CoreError::InvalidCredentials);
                }
                return self.sign_in_demo(&flow, account).await;
            }
            self.check_scope(SCOPE_ERP_LOGIN)?;
            match self.fetch_login_challenge_in_turn(&flow, account).await? {
                LoginChallengeFetch::AlreadySignedIn => Ok(SignIn::Done),
                LoginChallengeFetch::Challenge(challenge) if !challenge.has_captcha => {
                    self.submit_login_in_turn(&flow, "", false).await
                }
                LoginChallengeFetch::Challenge(_) => Err(CoreError::Other {
                    reason: "ERP needs the captcha from its login page.                              Enter it to sign in."
                        .into(),
                }),
            }
        })
        .await
    }

    /// Fetches the ERP login page and its captcha image for a manual
    /// sign-in as `username`. Not a credential attempt: no password is
    /// sent and no attempt budget is consumed. The pending session (with
    /// its attempt gate) is kept for [`Core::submit_login`] and reused
    /// across re-fetches, so a wrong captcha cannot reset the gate by
    /// starting over. On `Shared::session_turn` like sign-in/out.
    pub async fn fetch_login_challenge(
        &self,
        flow: String,
        username: String,
        password: String,
    ) -> Result<LoginChallengeFetch, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        let account = Account {
            username: username.trim().to_uppercase(),
            password: SecretString::from(password),
            registration_number: None,
        };
        traced("fetch_login_challenge", &flow, async {
            // The demo account has no ERP challenge; its sign-in is
            // `sign_in`'s local bundle, never a real login page.
            demo::refuse(&account)?;
            self.check_scope(SCOPE_ERP_LOGIN)?;
            self.fetch_login_challenge_in_turn(&flow, account).await
        })
        .await
    }

    /// [`Core::fetch_login_challenge`] with `Shared::session_turn` held.
    async fn fetch_login_challenge_in_turn(
        &self,
        flow: &str,
        account: Account,
    ) -> Result<LoginChallengeFetch, CoreError> {
        if self.is_demo_preview() {
            return Err(CoreError::Other {
                reason: "Exit the demo preview first to sign in.".into(),
            });
        }
        let slot = self.pending_login_slot(account)?;
        let mut session = slot.write().await;
        let now = self.unix_now_u64();
        let fetched = self
            .erp_challenge(flow, &mut session, async move |erp| {
                erp.fetch_login_challenge_default_solver(now).await
            })
            .await;
        match fetched {
            Ok(ChallengeFetch::AlreadySignedIn) => {
                session.erp_signed_in_at = Some(now);
                session.mark_signed_in();
                self.finish_sign_in(&slot, &mut session);
                Ok(LoginChallengeFetch::AlreadySignedIn)
            }
            Ok(ChallengeFetch::Challenge(challenge)) => {
                info!(
                    has_captcha = challenge.has_captcha,
                    "login challenge fetched; waiting for the student"
                );
                Ok(LoginChallengeFetch::Challenge(LoginChallengeView {
                    id: challenge.id,
                    captcha_image: challenge.captcha_image,
                    captcha_content_type: challenge.captcha_content_type,
                    has_captcha: challenge.has_captcha,
                    has_remember_me: challenge.has_remember_me,
                }))
            }
            Err(error) => Err(error),
        }
    }

    /// Runs one login-challenge operation (`fetch_login_challenge` /
    /// `refresh_captcha_image`) on the pending session's ERP client.
    ///
    /// Those futures are not `Send`: `erp-client` holds the captcha
    /// solver as `&dyn CaptchaSolver`, and that trait has no `Sync`
    /// bound, so the reference is held across the page/image hops.
    /// Sign-in itself must stay `Send` (the runtime and the remote
    /// routes drive it across threads), so the operation runs to
    /// completion on a dedicated thread and the client comes back
    /// over a channel; only `Send` values cross either way. The
    /// attempt gate is left in `Shared` as insurance first: if this
    /// call is cancelled or the thread dies, the client is lost but
    /// its gate (cooldown, budget) is not, and the next challenge
    /// fetch rebuilds the client around it
    /// ([`Core::pending_login_slot`]). On success the insurance copy
    /// is taken back, so it can never seed a second client.
    async fn erp_challenge<T, F>(
        &self,
        flow: &str,
        session: &mut Session,
        work: F,
    ) -> Result<T, CoreError>
    where
        T: Send + 'static,
        F: AsyncFnOnce(
                &mut erp_client::ErpClient<crate::transport::ErpTransport>,
            ) -> Result<T, ClientError>
            + Send
            + 'static,
    {
        let unavailable = || CoreError::ErpUnavailable {
            reason: "ERP sign-in isn't available on this device yet.".into(),
        };
        let Some(mut erp) = session.erp.take() else {
            return Err(unavailable());
        };
        let insured = self.shared.keep_erp_gate(erp.login_flow().gate());
        let (done, wait) = async_channel::bounded(1);
        let flow = flow.to_owned();
        let spawned = std::thread::Builder::new()
            .name("erp-login-challenge".into())
            .spawn(move || {
                let result = futures_lite::future::block_on(crate::transport::with_flow(
                    flow,
                    work(&mut erp),
                ));
                // A cancelled caller dropped the receiver: the client
                // goes with this thread, its gate already insured.
                #[expect(
                    clippy::let_underscore_must_use,
                    reason = "a dropped receiver means the caller cancelled; nothing to tell"
                )]
                let _ = done.try_send((erp, result));
            });
        if spawned.is_err() {
            warn!("login challenge thread did not start");
            return Err(unavailable());
        }
        match wait.recv().await {
            Ok((erp, result)) => {
                if let Some(saved) = &insured {
                    self.shared.clear_erp_gate_if(saved);
                }
                session.erp = Some(erp);
                result.map_err(|error| self.erp_client_error(error))
            }
            Err(_) => {
                warn!("login challenge thread died; gate kept for the next fetch");
                Err(unavailable())
            }
        }
    }

    /// The pending sign-in session for `account`, reusing the one a
    /// previous challenge left (its ERP client carries the attempt gate
    /// and the pre-login jar) or building a fresh one. A different
    /// username clears the client's jar/menu first — the gate still
    /// carries over, so switching accounts is not a budget reset either.
    fn pending_login_slot(&self, account: Account) -> Result<Arc<Slot>, CoreError> {
        let existing = self
            .shared
            .pending_login
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(slot) = existing {
            // The caller holds `session_turn`, so no other transition is
            // using this session; a write lock held elsewhere (a fetch
            // that grabbed the pending slot — none should) must not
            // deadlock the turn, so fall through to a fresh session then.
            let reused = match slot.try_write() {
                Some(mut session) => {
                    if !session
                        .account
                        .username
                        .eq_ignore_ascii_case(&account.username)
                        && let Some(erp) = session.erp.as_mut()
                    {
                        erp.sign_out_local();
                    }
                    if session.erp.is_none() && !demo::is(&account) {
                        // A challenge fetch was cancelled (or its thread
                        // died) with the client out on that thread: the
                        // client is gone, but its attempt gate was left
                        // in `Shared` as insurance, and a fresh session
                        // restores it — rebuild just the client around
                        // it, never a fresh gate. No transport on this
                        // device: the fresh client is `None` too and the
                        // fetch answers unavailable, as before.
                        match Session::new(account.clone(), &self.shared) {
                            Ok(mut fresh) => session.erp = fresh.erp.take(),
                            Err(error) => {
                                warn!(error = error.kind(), "pending client not rebuilt");
                            }
                        }
                    }
                    session.account = account.clone();
                    session.phase = crate::SessionPhase::Active;
                    session.erp_signed_in_at = None;
                    true
                }
                None => false,
            };
            if reused {
                return Ok(slot);
            }
            warn!("pending sign-in busy; starting a fresh one");
        }
        let session = Session::new(account, &self.shared)?;
        let slot = Arc::new(crate::RwLock::new(session));
        *self
            .shared
            .pending_login
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(slot.clone());
        Ok(slot)
    }

    /// Submits the one gated login attempt with the captcha answer the
    /// student typed (`remember_me` only when they ticked it and the form
    /// offers it). Exactly one POST per `AttemptGate` permit; a refusal
    /// (cooldown, lockout, attempt in flight) sends nothing. On success
    /// the session is installed and saved. On `Shared::session_turn`.
    pub async fn submit_login(
        &self,
        flow: String,
        captcha_answer: String,
        remember_me: bool,
    ) -> Result<SignIn, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        traced("submit_login", &flow, async {
            self.check_scope(SCOPE_ERP_LOGIN)?;
            self.submit_login_in_turn(&flow, captcha_answer.trim(), remember_me)
                .await
        })
        .await
    }

    /// [`Core::submit_login`] with `Shared::session_turn` held.
    async fn submit_login_in_turn(
        &self,
        flow: &str,
        captcha_answer: &str,
        remember_me: bool,
    ) -> Result<SignIn, CoreError> {
        if self.is_demo_preview() {
            return Err(CoreError::Other {
                reason: "Exit the demo preview first to sign in.".into(),
            });
        }
        let slot = self
            .shared
            .pending_login
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
            .ok_or_else(manual_sign_in_needed)?;
        let mut session = slot.write().await;
        demo::refuse(&session.account)?;
        let now = self.unix_now_u64();
        // Borrow the credentials out of the account, then the client
        // mutably: the password's only destination is this one POST body.
        let identifier = session.account.username.clone();
        let password = session.account.password.clone();
        let Some(erp) = session.erp.as_mut() else {
            return Err(CoreError::ErpUnavailable {
                reason: "ERP sign-in isn't available on this device yet.".into(),
            });
        };
        let credentials = LoginCredentials {
            identifier: &identifier,
            password: password.expose(),
            captcha_answer,
            remember_me,
        };
        match erp.submit_login(&credentials, true, now).await {
            Ok(()) => {
                info!("ERP sign-in accepted");
                session.erp_signed_in_at = Some(now);
                session.mark_signed_in();
                self.finish_sign_in(&slot, &mut session);
                self.change_sync_health(flow, |health| {
                    health.resumed_if(SyncResume::PasswordRejected)
                });
                Ok(SignIn::Done)
            }
            Err(error) => {
                if matches!(
                    error,
                    ClientError::Erp(erp_proto::error::ErpError::InvalidCredentials)
                ) {
                    // ERP judged this password wrong. The pending session
                    // says so (no automatic retry with it, ever); the
                    // student correcting it goes through a fresh
                    // challenge fetch, which resets the phase.
                    session.phase = crate::SessionPhase::PasswordRejected;
                }
                Err(self.erp_client_error(error))
            }
        }
    }

    /// Re-fetches just the captcha image for the pending challenge (the
    /// student tapped refresh). No credential attempt is consumed.
    pub async fn refresh_login_captcha(
        &self,
        flow: String,
    ) -> Result<LoginChallengeView, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        traced("refresh_login_captcha", &flow, async {
            self.check_scope(SCOPE_ERP_LOGIN)?;
            let slot = self
                .shared
                .pending_login
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .clone()
                .ok_or_else(manual_sign_in_needed)?;
            let mut session = slot.write().await;
            demo::refuse(&session.account)?;
            let now = self.unix_now_u64();
            let refreshed = self
                .erp_challenge(&flow, &mut session, async move |erp| {
                    let solver = erp_proto::captcha_solver::TemplateCaptchaSolver::uncalibrated();
                    erp.refresh_captcha_image(&solver, now).await
                })
                .await;
            match refreshed {
                Ok(challenge) => Ok(LoginChallengeView {
                    id: challenge.id,
                    captcha_image: challenge.captcha_image,
                    captcha_content_type: challenge.captcha_content_type,
                    has_captcha: challenge.has_captcha,
                    has_remember_me: challenge.has_remember_me,
                }),
                Err(error) => Err(error),
            }
        })
        .await
    }

    /// ERP accepted the sign-in: bridge its jar into the session's cookie
    /// store (host-pinned lines only, for the shared store/web view),
    /// install the session and save the account. Caller holds
    /// `session_turn` and the session's write lock.
    fn finish_sign_in(&self, slot: &Arc<Slot>, session: &mut Session) {
        if let Some(erp) = session.erp.as_mut()
            && let Some(header) =
                erp.jar_mut()
                    .cookie_header("https", erp_proto::ERP_HOST, "/", self.unix_now_u64())
        {
            let lines: Vec<String> = header
                .split(';')
                .map(str::trim)
                .filter(|pair| pair.contains('='))
                .map(|pair| format!("{pair}; Path=/; Secure"))
                .collect();
            let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
            page_client::session::CookieStore::set_cookies(
                session.cookies.as_ref(),
                &format!("{}/", crate::transport::ERP_ORIGIN),
                &refs,
            );
            // Hand the same cookies to the legacy page client as an
            // unvalidated restored session: without this it holds no
            // CSRF/regno and is not marked external, so its first page
            // fetch answers SessionExpired without ever asking ERP —
            // every page after a MasterSoft sign-in would look expired
            // (and Backup would be offered instead of ERP). As a
            // restored session the first fetch validates the cookies
            // against ERP's content page, which also teaches it the
            // CSRF token and registration number. No password is
            // involved: the legacy client still holds no credentials.
            if let Err(error) = session.client.resume_session(&page_client::SessionState {
                cookies: header,
                csrf_token: None,
                registration_number: session.account.registration_number.clone(),
                otp_issued_at: None,
                logged_in_at: Some(self.unix_now_u64()),
            }) {
                warn!(%error, "legacy page client did not take the ERP cookies");
            }
        }
        // ERP took the password: a rejection the server reported for it is over.
        if self.read_account().is_some_and(|saved| {
            saved
                .username
                .eq_ignore_ascii_case(&session.account.username)
        }) {
            self.set_server_rejected(&session.account.username, false);
        }
        obs::set_regno(
            session
                .account
                .registration_number
                .clone()
                .or_else(|| session.client.registration_number().ok()),
        );
        // Installed only now that ERP accepted: before this the pending
        // session was not the signed-in one, and a kill mid-captcha
        // restarts the previous saved account untouched.
        self.install_slot(slot.clone(), session.account.username.clone());
        {
            let mut pending = self
                .shared
                .pending_login
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if pending.as_ref().is_some_and(|held| Arc::ptr_eq(held, slot)) {
                *pending = None;
            }
        }
        self.save(slot, session);
    }

    /// Installs an existing slot as the signed-in session (a pending
    /// sign-in ERP just accepted).
    fn install_slot(&self, slot: Arc<Slot>, username: String) {
        self.put(crate::Signed::In { slot, username });
    }

    fn unix_now_u64(&self) -> u64 {
        u64::try_from(self.shared.unix_now()).unwrap_or(0)
    }

    /// An `erp-client` failure as the student should see it. Gate
    /// refusals and outcome-unknown say plainly that nothing / one
    /// attempt was sent, so the student never retries blind.
    fn erp_client_error(&self, error: ClientError) -> CoreError {
        use erp_proto::error::ErpError as ProtoError;
        match error {
            ClientError::Gate(refusal) => CoreError::Other {
                reason: match refusal {
                    erp_proto::auth::GateRefusal::AttemptInFlight => {
                        "A sign-in attempt is already in progress.".into()
                    }
                    erp_proto::auth::GateRefusal::UserActionRequired => {
                        "Sign-in always needs your tap.".into()
                    }
                    erp_proto::auth::GateRefusal::CoolingDown { until_unix } => {
                        let wait = until_unix.saturating_sub(self.unix_now_u64());
                        format!("Too many attempts. Try again in {wait} seconds.")
                    }
                    erp_proto::auth::GateRefusal::LockedOut { until_unix } => match until_unix {
                        Some(until) => {
                            let wait = until.saturating_sub(self.unix_now_u64());
                            format!("Your ERP account is locked. Try again in {wait} seconds.")
                        }
                        None => "Your ERP account is locked. Try again later or                                  contact the college office."
                            .into(),
                    },
                },
            },
            ClientError::OutcomeUnknown => CoreError::Other {
                reason: "The sign-in was sent but ERP's answer couldn't be                          confirmed. Check ERP before trying again."
                    .into(),
            },
            ClientError::Erp(ProtoError::NetworkError) => {
                let validated = self
                    .shared
                    .system
                    .as_ref()
                    .is_some_and(|system| system.connectivity().validated);
                if validated {
                    CoreError::ErpUnavailable {
                        reason: "ERP can't be reached right now".into(),
                    }
                } else {
                    CoreError::Offline
                }
            }
            ClientError::Erp(ProtoError::InvalidCredentials) => CoreError::InvalidCredentials,
            ClientError::Erp(ProtoError::CaptchaRequired) => CoreError::Other {
                reason: "ERP needs the captcha from its login page. Enter it to sign in.".into(),
            },
            ClientError::Erp(ProtoError::CaptchaWrong) => CoreError::Other {
                reason: "That captcha was incorrect. Enter the new one.".into(),
            },
            ClientError::Erp(ProtoError::SessionExpired) => manual_sign_in_needed(),
            ClientError::Erp(ProtoError::ErpServerError(reason)) => {
                CoreError::ErpUnavailable { reason }
            }
            ClientError::Erp(error) => CoreError::Other {
                reason: error.to_string(),
            },
        }
    }

    /// Legacy emailed-OTP entry point, kept only so old callers fail
    /// honestly: MasterSoft sign-in has no emailed OTP, so a code is
    /// never sent anywhere and no fresh sign-in is started for one
    /// (that was the legacy client's silent credential replay). A
    /// malformed code, the demo account and a rejected password answer
    /// as they always did; a session already signed in needs no code;
    /// anything else is told to sign in manually with the captcha.
    pub async fn submit_otp(&self, flow: String, code: String) -> Result<(), CoreError> {
        if !OtpCode::is_valid(code.trim()) {
            return Err(CoreError::OtpRejected {
                kind: OtpRejection::Wrong,
                reason: "That code doesn't look like the one ERP mailed.".into(),
            });
        }
        let _turn = self.shared.session_turn.lock().await;
        traced("submit_otp", &flow, async {
            let slot = self.current()?;
            let session = slot.read().await;
            demo::refuse(&session.account)?;
            if session.is_password_rejected() {
                return Err(CoreError::InvalidCredentials);
            }
            if !session.is_awaiting_otp() && self.session_is_signed_in(&session) {
                info!("otp no longer needed: signed in");
                return Ok(());
            }
            Err(manual_sign_in_needed())
        })
        .await
    }

    /// Legacy OTP resend, likewise: nothing is mailed and no sign-in is
    /// started. `Ok(None)` only when already signed in (nothing to
    /// resend), as before.
    pub async fn resend_otp(&self, flow: String) -> Result<Option<u64>, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        traced("resend_otp", &flow, async {
            let slot = self.current()?;
            let session = slot.read().await;
            demo::refuse(&session.account)?;
            if session.is_password_rejected() {
                return Err(CoreError::InvalidCredentials);
            }
            if !session.is_awaiting_otp() && self.session_is_signed_in(&session) {
                info!("otp resend no longer needed: signed in");
                return Ok(None);
            }
            Err(manual_sign_in_needed())
        })
        .await
    }

    /// Whether ERP currently accepts this session: the `erp-client`
    /// state for a real sign-in, the legacy client's word for a restored
    /// one (its cookies may still be live until a fetch proves otherwise).
    fn session_is_signed_in(&self, session: &Session) -> bool {
        session
            .erp
            .as_ref()
            .is_some_and(|erp| erp.state() == ErpSessionState::Active)
            || session.client.is_authenticated()
    }

    /// Drops a re-login's pending OTP challenge (the student cancelled the prompt), so the next
    /// fetch that needs a session signs in afresh and ERP mails a new code, instead of reopening
    /// a challenge ERP may have dropped meanwhile. The prompt closes, and the calls waiting on
    /// it fail with `OtpRequired`. Nothing pending: the session stays as it is.
    /// On `Shared::session_turn`: dropping the challenge restarts the session, whose
    /// fresh cookies are activated in place (see [`Core::submit_otp`]).
    pub async fn cancel_otp(&self, flow: String) -> Result<(), CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        self.cancel_otp_in_turn(flow).await
    }

    /// [`Core::cancel_otp`] with `Shared::session_turn` already held. The turn is not
    /// re-entrant, and [`Core::sign_out`] holds it while [`Core::forget_student`]
    /// drops the pending challenge — that path must come here, never through
    /// [`Core::cancel_otp`], or sign-out deadlocks against itself.
    pub(crate) async fn cancel_otp_in_turn(&self, flow: String) -> Result<(), CoreError> {
        traced("cancel_otp", &flow, async {
            let slot = self.current()?;
            let mut session = slot.write().await;
            // The demo session is never restarted for an OTP it cannot have;
            // closing its prompt below is the whole cancel.
            if session.is_awaiting_otp() && !demo::is(&session.account) {
                session.restart(&self.shared)?;
                info!("pending otp dropped");
            }
            session.otp.close(session.otp_session);
            Ok(())
        })
        .await
    }

    /// Signs in again when the session signed in over `max_age_secs` ago (or when that is
    /// unknown), so a long fetch starts on a fresh one; a newer session asks ERP nothing.
    /// `OtpRequired` when ERP wants the emailed code.
    pub async fn ensure_fresh_session(
        &self,
        flow: String,
        max_age_secs: u64,
    ) -> Result<(), CoreError> {
        traced("ensure_fresh_session", &flow, async {
            let slot = self.current()?;
            let mut session = slot.write().await;
            if demo::is(&session.account) {
                return Ok(());
            }
            // A `logged_in_at` in the future (clock set back, a corrupt
            // restore) is unknown age, not age zero: saturating the
            // subtraction would call the session fresh until real time
            // caught up with the stamp.
            let age = match (
                u64::try_from(self.shared.unix_now()).ok(),
                session.erp_signed_in_at.or(session.client.logged_in_at()),
            ) {
                (Some(now), Some(at)) if at <= now => Some(now - at),
                _ => None,
            };
            // A pending OTP or a rejected password is never "fresh" however
            // recent the last sign-in: the caller must hear of the code (or
            // the rejection), not proceed as if signed in.
            if !session.is_awaiting_otp()
                && !session.is_password_rejected()
                && age.is_some_and(|age| age <= max_age_secs)
            {
                return Ok(());
            }
            info!(age, max_age_secs, "session older than asked");
            let result = self.sign_in_again(&slot, &mut session).await;
            let logins = session.logins;
            drop(session);
            self.after_sign_in_again(&slot, &flow, logins, result).await
        })
        .await
    }

    /// Signs out, in the one order that leaves nothing behind: off the server while the identity
    /// lasts ([`Core::sign_out_of_server`], for every phone on the account with `everywhere`) and
    /// off Backup,
    /// then everything on this phone ([`Core::sign_out_here`]), then off the forwarding
    /// addresses left behind ([`Core::leave_old_forwarding`]), then what was kept for the student
    /// ([`Core::forget_student`]) and the web view's cookies. Each server step is best effort
    /// and queued for later when offline, so this always ends signed out here. Serialized
    /// against every other session transition (`Shared::session_turn`, see
    /// [`Core::sign_in`]): a transition already under way (a sign-in, an OTP answer
    /// restarting its session, a Developer credential swap, entering demo preview)
    /// finishes first, and one started meanwhile waits, so uninstall and the cookie
    /// clear in [`Core::sign_out_here`] can never land between another session's
    /// cookie activation and its install, nor before an in-place restart's activation
    /// that would then resurrect cookies signed-out. The synchronous
    /// [`Core::current`] restore is the one transition that cannot wait on the turn;
    /// its epoch-conditional activation is atomic against this clear instead.
    pub async fn sign_out(&self, flow: String, everywhere: bool) {
        let _turn = self.shared.session_turn.lock().await;
        if self.exit_demo_preview() {
            return;
        }
        // The attempt gate outlives the session: harvest it (and drop any
        // pending captcha sign-in) before the session goes, so signing
        // back in cannot reset the credential budget or a cooldown.
        self.harvest_erp_gate().await;
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced already logs the error, and each step is best effort"
        )]
        let _ = traced("sign_out", &flow, async {
            let (server, ()) = futures::join!(
                self.sign_out_of_server(flow.clone(), everywhere),
                self.backup_log_out(),
            );
            if let Err(error) = server {
                info!(error = error.kind(), "server sign-out not done");
            }
            self.sign_out_here(&flow);
            if let Err(error) = self.leave_old_forwarding(flow.clone()).await {
                info!(error = error.kind(), "old addresses not left yet");
            }
            Ok(())
        })
        .await;
        // In-turn: forget_student drops the pending OTP challenge, and the public
        // cancel_otp would wait on the turn this call already holds.
        self.forget_student_in_turn(&flow).await;
        // Rust cleared ERP's cookies; the web view may hold others from this session.
        self.platform_cleanup(crate::host::PlatformCleanup::ClearWebViewCookies);
    }
}

impl Core {
    /// Forgets the account, session, cache, change inbox, connection choice and mail-forwarding address, and queues the
    /// address to be left on the edge (a sign-in can join it again there). Logs stay.
    /// Leaves the installed/pending session's attempt gate in `Shared`
    /// for the next real sign-in, and drops the pending sign-in. Caller
    /// holds `session_turn`.
    async fn harvest_erp_gate(&self) {
        let pending = self
            .shared
            .pending_login
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        let installed = match &*self
            .slot
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            crate::Signed::In { slot, .. } => Some(slot.clone()),
            _ => None,
        };
        // The installed session's gate is the live one; a pending
        // sign-in's only when nothing is installed.
        for slot in [installed, pending].into_iter().flatten() {
            let session = slot.read().await;
            if let Some(erp) = &session.erp {
                drop(self.shared.keep_erp_gate(erp.login_flow().gate()));
                return;
            }
        }
    }

    pub(crate) fn sign_out_here(&self, flow: &str) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("sign_out_here", flow, || {
            self.uninstall();
            *self
                .shared
                .pending_login
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
            self.schedule.cancel_all();
            // Left on the edge by `leave_old_forwarding`, which `sign_out` calls next.
            self.queue_leave();
            self.shared.cookies.sign_out();
            self.forget(&[&STUDENT_FILES[..], &[ACCOUNT, SESSION, route::FILE]].concat());
            route::forget(&self.shared);
            obs::set_regno(None);
            self.push_forwarding();
            Ok(())
        });
    }

    pub(crate) async fn relogin(&self, slot: &Arc<Slot>, seen: u64) -> Result<(), CoreError> {
        let (logins, result) = {
            let mut session = slot.write().await;
            if session.logins != seen {
                return Ok(()); // Another call already signed in again.
            }
            info!("session expired");
            let result = self.sign_in_again(slot, &mut session).await;
            (session.logins, result)
        };
        self.after_sign_in_again(slot, &crate::transport::flow(), logins, result)
            .await
    }

    /// A sign-in again's `result`, with the session's lock let go: one that wants the OTP
    /// waits for it when the student watches `flow` ([`Core::wait_for_otp`]).
    async fn after_sign_in_again(
        &self,
        slot: &Arc<Slot>,
        flow: &str,
        logins: u64,
        result: Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        match result {
            Err(failed @ CoreError::OtpRequired { .. }) => {
                self.wait_for_otp(slot, flow, logins, failed).await
            }
            result => result,
        }
    }

    /// The session expired (or is older than asked): the student signs
    /// in again manually. The saved password is NEVER replayed
    /// automatically (`AUTOMATIC_CREDENTIAL_REPLAY = false`) — the old
    /// silent re-login through the legacy client is gone. An open OTP
    /// challenge (a legacy restore) or a rejected password still
    /// answers without asking ERP, and a paused login scope still
    /// pauses first, so callers' error handling is unchanged.
    pub(crate) async fn sign_in_again(
        &self,
        slot: &Arc<Slot>,
        session: &mut Session,
    ) -> Result<(), CoreError> {
        if !self.is_current(slot) {
            // Replaced or signed out meanwhile: its cookies are gone; never sign it in.
            return Err(CoreError::NotSignedIn);
        }
        if let Some((message, sent_at)) = session.otp_challenge() {
            return Err(CoreError::OtpRequired {
                reason: message.to_owned(),
                issued_at: Some(sent_at),
            });
        }
        demo::refuse(&session.account)?;
        self.require_scope(SCOPE_ERP_LOGIN)?;
        if session.is_password_rejected() {
            info!("the saved password was rejected, not signing in again");
            return Err(CoreError::InvalidCredentials);
        }
        info!("session needs a manual sign-in; not replaying credentials");
        Err(manual_sign_in_needed())
    }

    /// Saves the regno ERP gave `slot`'s session (on checking restored cookies, say) when the
    /// account has none or another: it's the student's id wherever the regno counts, never the
    /// username.
    pub(crate) async fn keep_regno(&self, slot: &Arc<Slot>) {
        let session = slot.read().await;
        // The demo username is not a regno ERP gave: in the RAM preview it
        // differs from the real student's saved regno, so saving it here
        // would run `save`'s another-student teardown over their files.
        if demo::is(&session.account) {
            return;
        }
        // Don't persist or announce a half-done sign-in before ERP accepts its OTP.
        if session.is_awaiting_otp() {
            return;
        }
        let Some(regno) = (session.client.registration_number().ok())
            .or_else(|| session.account.registration_number.clone())
        else {
            return;
        };
        if self.saved_regno().as_deref() != Some(regno.as_str()) {
            info!("saving the regno ERP gave");
            self.save(slot, &session);
            self.on_access_regno_updated(&regno);
        }
    }

    pub(crate) fn save(&self, slot: &Arc<Slot>, session: &Session) {
        // The preview is 100% RAM: its session is the installed one, so the
        // current-slot check below cannot tell it from a real sign-in, and
        // `save_held` would forget the real student's files and write the
        // demo account/session over theirs. Never save in a preview.
        if self.is_demo_preview() {
            warn!("save refused in demo preview");
            return;
        }
        // Seal password outside `locks.account` so Keystore JNI never runs while holding a lock.
        let sealed = self.prepare_sealed(&session.account.password);
        // Captured before the writes: the cookie activation below lands only while
        // no session transition (sign-out, another install, a restart) has bumped
        // the epoch since, checked under the cookie gate as in
        // [`Core::finish_restore_cookies_if`].
        let epoch = self
            .shared
            .session_epoch
            .load(std::sync::atomic::Ordering::Acquire);
        let should_flush = {
            // Strict L2 (`self.slot`) → L3 (`locks.account`) order: a sign-out after this check
            // waits for the writes below and forgets them; one before leaves nothing to write
            // — and nothing to announce: a replaced/signed-out session must not
            // flip the source plan or re-push forwarding as if it had signed in.
            let Some(file) = self.lock_account_if_current(slot) else {
                // `prepare_sealed` above may have (re)cached this session's plain
                // password after a sign-out/switch already cleared the cache
                // (a relogin save races sign-out: it holds no session turn).
                // Nothing was written, so the plain text must not stay behind;
                // clearing also drops a newer student's cache, which only
                // costs one Keystore open on the next read.
                self.shared.sealed.clear();
                return;
            };
            self.save_held(&file, session, sealed)
        };
        // This account and session are the saved ones now, so a session still on
        // its own jar (a sign-in, its OTP just answered, the demo account) becomes
        // the shared store's — never before the writes, or a kill in between would
        // restart the previous saved account over this student's cookies. The
        // epoch check keeps a sign-out that landed during the writes from being
        // undone by the activation: its clear either waits on the gate and wipes
        // what this carried, or already ran and the activation is skipped (and
        // this session's jar revoked). A half-done sign-in (OTP pending, password
        // rejected) and the RAM-only demo preview never activate.
        let activate = !session.cookies.is_shared()
            && !session.is_awaiting_otp()
            && !session.is_password_rejected()
            && !self.is_demo_preview()
            && (session.client.is_authenticated()
                || session
                    .erp
                    .as_ref()
                    .is_some_and(|erp| erp.state() == ErpSessionState::Active)
                || demo::is(&session.account));
        if activate {
            let shared = &self.shared;
            let activated = session.cookies.activate_if(&shared.cookies, true, || {
                shared
                    .session_epoch
                    .load(std::sync::atomic::Ordering::Acquire)
                    == epoch
            });
            if activated && session.cookies.is_shared() {
                // The shared store holds (and flushes) the cookies now; drop the
                // header copy `save_held` kept in `session.json` for the kill
                // window above, as a save of an already-shared session does.
                // (No shared store: the jar is this session's own and the header
                // copy is the only persisted one, so it stays.)
                if let Some(_file) = self.lock_account_if_current(slot) {
                    let saved_at_ms =
                        u64::try_from(self.shared.runtime.clock().now_ms()).unwrap_or(0);
                    let mut saved = Self::persisted_session(session, saved_at_ms);
                    saved.cookies = None;
                    self.write(SESSION, &saved);
                }
                session.cookies.flush();
            }
        } else if should_flush {
            // Flush CookieManager outside `locks.account` so CookiePort JNI never runs under a lock.
            session.cookies.flush();
        }
        if self.session_is_signed_in(session) {
            // Every sign-in ends here: ERP comes before its backup again.
            self.erp_answered();
        }
        self.account_changed();
        self.push_forwarding();
    }

    /// `session` as `session.json` holds it. The legacy client holds
    /// no credentials any more, so its export cannot name the
    /// student; the account is the name of record. Every write of
    /// the file goes through here — the post-activation rewrite in
    /// [`Core::save`] once exported raw and left `username` empty,
    /// which the next launch read as another student's session.
    fn persisted_session(session: &Session, saved_at_ms: u64) -> PersistedErpSession {
        #[expect(
            clippy::disallowed_methods,
            reason = "saved to session.json on the phone; nothing leaves it"
        )]
        let mut saved = session.client.export_persisted_session(saved_at_ms);
        if saved.username.is_empty() {
            saved.username.clone_from(&session.account.username);
        }
        if saved.registration_number.is_none() {
            saved
                .registration_number
                .clone_from(&session.account.registration_number);
        }
        saved
    }

    fn save_held(&self, file: &AccountFile<'_>, session: &Session, sealed: PreparedSeal) -> bool {
        // Another student signed in over the saved one ("Sign in again"): the last one's
        // semesters, pick and pages are not theirs. Check `saved_username()` (no Keystore JNI).
        if self
            .saved_username()
            .is_some_and(|saved| !saved.eq_ignore_ascii_case(&session.account.username))
        {
            info!("another account signed in: cached pages and forwarding address dropped");
            self.queue_leave();
            self.schedule.cancel_all();
            self.forget_held(file, &STUDENT_FILES);
            // The JWT names the last student: set aside to sign out of their account, while the
            // next server call proves this one.
            self.set_aside_identity();
        }
        let saved_at_ms = u64::try_from(self.shared.runtime.clock().now_ms()).unwrap_or(0);
        let mut account = session.account.clone();
        if let Ok(regno) = session.client.registration_number() {
            account.registration_number = Some(regno);
        }
        self.write_account_held(file, &account, session.is_password_rejected(), sealed);
        let mut saved = Self::persisted_session(session, saved_at_ms);
        let should_flush = session.cookies.is_shared();
        if should_flush {
            // The shared store keeps (and saves) them; flush runs after releasing `locks.account`.
            saved.cookies = None;
        }
        self.write(SESSION, &saved);
        should_flush
    }

    /// Restores `saved` into `session`'s in-memory client without calling `CookiePort` or writing
    /// `session.json`, returning the cookie activation work for [`Core::finish_restore_cookies`].
    pub(crate) fn restore_client_only(
        &self,
        session: &Session,
        saved: Option<PersistedErpSession>,
    ) -> PendingCookieRestore {
        let carry = saved.as_ref().is_none_or(|saved| saved.cookies.is_some());
        if let Some(saved) = &saved {
            obs::set_regno(saved.registration_number.clone());
            match session.client.restore_persisted_session(saved) {
                Ok(()) => info!(
                    cookies_in_file = saved.cookies.is_some(),
                    "session restored"
                ),
                Err(error) => warn!(%error, "saved session not restored"),
            }
        }
        PendingCookieRestore {
            cookies: session.cookies.clone(),
            carry,
            // Without cookies in the file they are the shared store's,
            // which this session cannot read until activation: the
            // restore above judged `has_cookies` on its still-empty
            // own jar and marked nothing authenticated, so the client
            // is resumed again once the store is its (see
            // `resume_after_activation`).
            saved: saved.filter(|saved| saved.cookies.is_none()),
        }
    }

    /// Completes cookie activation (calling `CookiePort`) outside `self.slot`.
    /// Unconditional: callers are pre-publication or hold `Shared::session_turn`
    /// (see [`Core::restore_saved`]). `session` is the restored session
    /// when the caller can reach it, for the post-activation resume.
    pub(crate) fn finish_restore_cookies(
        &self,
        pending: PendingCookieRestore,
        session: Option<&Session>,
    ) {
        pending
            .cookies
            .activate(&self.shared.cookies, pending.carry);
        self.resume_after_activation(&pending, session);
    }

    /// Resumes the client from the saved session now that the shared
    /// store is this session's: only then can it see the store's
    /// cookies and judge itself authenticated (CSRF + regno + a cookie
    /// to send them with), instead of reporting the restored session
    /// expired and signing in afresh on every launch. No saved session
    /// (cookies were in the file, or none was saved), no reachable
    /// session, or a superseded activation: nothing to resume.
    fn resume_after_activation(&self, pending: &PendingCookieRestore, session: Option<&Session>) {
        let (Some(saved), Some(session)) = (&pending.saved, session) else {
            return;
        };
        match session.client.restore_persisted_session(saved) {
            Ok(()) => info!(
                authenticated = session.client.is_authenticated(),
                "session resumed on the shared store"
            ),
            Err(error) => warn!(%error, "saved session not resumed"),
        }
    }

    /// [`Self::finish_restore_cookies`] for the synchronous [`Core::current`]
    /// restore: activates only while `epoch` is still the session epoch, checked
    /// under the cookie gate, so a sign-out or another install that landed after
    /// this restore installed its session is never overwritten (see
    /// [`Core::current`]).
    pub(crate) fn finish_restore_cookies_if(
        &self,
        pending: PendingCookieRestore,
        epoch: u64,
        session: Option<&Session>,
    ) {
        let shared = &self.shared;
        let activated = pending
            .cookies
            .activate_if(&shared.cookies, pending.carry, || {
                shared
                    .session_epoch
                    .load(std::sync::atomic::Ordering::Acquire)
                    == epoch
            });
        if activated {
            self.resume_after_activation(&pending, session);
        } else {
            info!("restored session superseded before its cookies activated; not activating");
        }
    }

    /// Restores `saved` into `session` (not installed yet) and makes it the shared store's
    /// session. Without cookies in `saved`, the store's are this session's and stay; no `saved`:
    /// the store starts empty.
    pub(crate) fn restore(&self, session: &Session, saved: Option<PersistedErpSession>) {
        let pending = self.restore_client_only(session, saved);
        self.finish_restore_cookies(pending, Some(session));
    }
}

/// Cookie activation deferred until after `self.slot` is released.
pub(crate) struct PendingCookieRestore {
    cookies: Arc<SessionCookies>,
    carry: bool,
    /// The saved session when its cookies are the shared store's
    /// (`cookies: None`): resumed into the client after activation,
    /// the first moment it can see them.
    saved: Option<PersistedErpSession>,
}

#[cfg(test)]
mod tests;
