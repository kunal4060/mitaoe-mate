//! Sign-in, the OTP prompt, signing in again when ERP ends the session, and sign-out.

use std::sync::Arc;

use page_client::ErpError;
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

    /// Signs in, serialized against every other session transition
    /// (`Shared::session_turn`): installing the new session and (in `save`)
    /// activating its cookies are two steps, and a sign-out (uninstall, then clear)
    /// or another sign-in landing between them would leave the installed session's
    /// cookies `Gone`, or the shared store holding a session that is not the
    /// installed one. The turn is held
    /// for the whole call, login included, so transitions never overlap at all; an OTP
    /// answer is not part of it (`SignIn::NeedsOtp` returns, freeing the turn, and
    /// [`Core::submit_otp`] takes its own).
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
            let mut session = Session::new(account, &self.shared)?;
            let outcome = match Box::pin(session.client.login()).await {
                Ok(()) => SignIn::Done,
                Err(ErpError::OTPRequired(message, issued_at)) => {
                    session.begin_otp(message.clone(), issued_at);
                    SignIn::NeedsOtp { message, issued_at }
                }
                Err(error) => return Err(self.erp_error(error)),
            };
            // ERP asks for the OTP only after it accepted the password. For the saved
            // account (the Account page fixing a password), keep the new password now, so
            // a cancelled OTP doesn't leave the old, rejected one on disk.
            if outcome != SignIn::Done {
                self.keep_accepted_password(&session.account);
            }
            // ERP took the password: a rejection the server reported for it is over.
            if self.read_account().is_some_and(|saved| {
                saved
                    .username
                    .eq_ignore_ascii_case(&session.account.username)
            }) {
                self.set_server_rejected(&session.account.username, false);
            }
            // Installed on its own jar, not yet the shared store's: activation waits
            // for `save` (below, or after the OTP), once this account and session are
            // the saved ones. Activating here would flush another student's cookies
            // into the shared store while the previous account is still the saved
            // one, and a kill during the OTP wait would restart that account over
            // this student's session.
            let slot = self.install(session);
            if outcome == SignIn::Done {
                let session = slot.read().await;
                obs::set_regno(session.client.registration_number().ok());
                self.save(&slot, &session);
                self.change_sync_health(&flow, |health| {
                    health.resumed_if(SyncResume::PasswordRejected)
                });
            }
            Ok(outcome)
        })
        .await
    }

    /// Answers the pending OTP challenge. Serialized on `Shared::session_turn` like
    /// sign-in/out: a dropped challenge restarts the session
    /// ([`Core::fresh_challenge`]), whose fresh cookies are activated in place, and a
    /// sign-out interleaving there (uninstall, then clear, then the activation
    /// landing) would leave cookies active signed-out. No deadlock with the sign-in
    /// that asked for the code: `SignIn::NeedsOtp` returned and freed the turn before
    /// any answer can arrive, and nothing holding the turn calls this.
    pub async fn submit_otp(&self, flow: String, code: String) -> Result<(), CoreError> {
        // A malformed code never reaches ERP (or, with no challenge left,
        // triggers a fresh sign-in mailing a new code): auto-fill or a
        // stray paste must not burn an attempt or a mail.
        if !OtpCode::is_valid(code.trim()) {
            return Err(CoreError::OtpRejected {
                kind: OtpRejection::Wrong,
                reason: "That code doesn't look like the one ERP mailed.".into(),
            });
        }
        let _turn = self.shared.session_turn.lock().await;
        traced("submit_otp", &flow, async {
            let slot = self.current()?;
            let mut session = slot.write().await;
            // The demo account has no ERP challenge to answer: without this,
            // a stray code (auto-fill, a stale prompt) fell into
            // `fresh_challenge` and tried the reserved demo credentials on
            // ERP — and in the RAM preview a rejection there wrote the demo
            // account over the real student's saved one.
            demo::refuse(&session.account)?;
            if session.client.otp_issued_at().is_none() {
                // Another call (auto-fill, the prompt) already got in with a code.
                // A rejected password never counts, however authenticated the
                // restored client still looks (as in `resend_otp`/`await_otp`):
                // answering Ok would close the prompt on a dead sign-in.
                if !session.is_awaiting_otp()
                    && !session.is_password_rejected()
                    && session.client.is_authenticated()
                {
                    info!("otp no longer needed: signed in");
                    return Ok(());
                }
                return self.fresh_challenge(&slot, &mut session).await;
            }
            match session.client.submit_security_otp(code.trim()).await {
                Ok(()) => {}
                Err(ErpError::AuthenticationFailed(reason)) => {
                    return Err(CoreError::OtpRejected {
                        kind: OtpRejection::Wrong,
                        reason,
                    });
                }
                Err(ErpError::OtpExpired(reason)) => {
                    return Err(CoreError::OtpRejected {
                        kind: OtpRejection::Expired,
                        reason,
                    });
                }
                // ERP dropped the sign-in while the prompt was open: start a new one.
                Err(ErpError::SessionExpired) => {
                    return self.fresh_challenge(&slot, &mut session).await;
                }
                Err(error) => return Err(self.erp_error(error)),
            }
            session.mark_signed_in();
            obs::set_regno(session.client.registration_number().ok());
            self.save(&slot, &session);
            self.change_sync_health(&flow, |health| {
                health.resumed_if(SyncResume::PasswordRejected)
            });
            Ok(())
        })
        .await
    }

    /// Has ERP mail a new code: when it was mailed (unix seconds), which an open prompt shows
    /// too; None when signing in afresh needed no code. On `Shared::session_turn` for
    /// the same reason as [`Core::submit_otp`]: signing in afresh restarts the session
    /// and activates its fresh cookies in place.
    pub async fn resend_otp(&self, flow: String) -> Result<Option<u64>, CoreError> {
        let _turn = self.shared.session_turn.lock().await;
        traced("resend_otp", &flow, async {
            let slot = self.current()?;
            let mut session = slot.write().await;
            // As in `submit_otp`: no demo challenge exists to resend, and
            // signing in afresh would try the demo credentials on ERP.
            demo::refuse(&session.account)?;
            // A code accepted elsewhere (auto-fill, another route) already
            // signed this session in: resending must not restart it and mail
            // a new code, as `submit_otp`'s already-signed-in answer.
            if !session.is_awaiting_otp()
                && !session.is_password_rejected()
                && session.client.is_authenticated()
            {
                info!("otp resend no longer needed: signed in");
                return Ok(None);
            }
            if session.client.otp_issued_at().is_some() {
                match session.client.resend_security_otp().await {
                    Ok(sent_at) => {
                        session.otp_resent(sent_at);
                        return Ok(Some(sent_at));
                    }
                    // ERP dropped the sign-in: start a new one below.
                    Err(ErpError::SessionExpired) => {}
                    Err(error) => return Err(self.erp_error(error)),
                }
            }
            // Signing in afresh mails the new code.
            match self.fresh_challenge(&slot, &mut session).await {
                Ok(()) | Err(CoreError::OtpRejected { .. }) => Ok(session.otp_sent_at()),
                Err(error) => Err(error),
            }
        })
        .await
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
                session.client.logged_in_at(),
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
    pub(crate) fn sign_out_here(&self, flow: &str) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("sign_out_here", flow, || {
            self.uninstall();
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

    /// The client has no OTP challenge left to take a code for (the app restarted, or a call
    /// dropped it): signs in afresh. Ok when ERP lets it in without a code; when ERP mails a
    /// new one, `OtpRejected` saying so, so the prompt stays open and auto-fill takes the new
    /// code instead of failing on a challenge that is gone. A rejected password asks ERP
    /// nothing. Callers hold `Shared::session_turn` ([`Core::submit_otp`]/
    /// [`Core::resend_otp`]): the restart activates fresh cookies in place.
    pub(crate) async fn fresh_challenge(
        &self,
        slot: &Arc<Slot>,
        session: &mut Session,
    ) -> Result<(), CoreError> {
        // Defence in depth behind the OTP entry points: the reserved demo
        // credentials are never tried on ERP, and its session not restarted.
        demo::refuse(&session.account)?;
        warn!("no otp challenge left to answer; signing in again");
        session.restart(&self.shared)?;
        match self.log_in(slot, session).await {
            Err(CoreError::OtpRequired { .. }) => Err(CoreError::OtpRejected {
                kind: OtpRejection::SignInEnded,
                reason: "That sign-in had ended. ERP sent a new code; use the newest email.".into(),
            }),
            result => result,
        }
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

    /// Signs `session` in again with the saved password; an open OTP challenge or a
    /// rejected password answers without asking ERP.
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
            // The challenge still open (no new mail): its issue time, so auto-fill knows how
            // long its code is good.
            return Err(CoreError::OtpRequired {
                reason: message.to_owned(),
                issued_at: Some(sent_at),
            });
        }
        self.log_in(slot, session).await
    }

    /// One sign-in with the saved password, shared by [`Core::sign_in_again`] and
    /// [`Core::fresh_challenge`]: none for a rejected password or a session signed out
    /// meanwhile; ERP's OTP opens the prompt (`OtpRequired`), and its no marks the password
    /// rejected ([`Core::reject_password`]).
    async fn log_in(&self, slot: &Arc<Slot>, session: &mut Session) -> Result<(), CoreError> {
        // The one sign-in-again choke point (`sign_in_again`,
        // `fresh_challenge`): the demo account never signs in to ERP.
        demo::refuse(&session.account)?;
        self.is_current(slot).ok_or(CoreError::NotSignedIn)?;
        // A paused sign-in never retries in the background: repeated failures lock the account.
        self.require_scope(SCOPE_ERP_LOGIN)?;
        if session.is_password_rejected() {
            info!("the saved password was rejected, not signing in again");
            return Err(CoreError::InvalidCredentials);
        }
        info!("signing in again");
        match Box::pin(session.client.login()).await {
            Ok(()) => {}
            Err(ErpError::OTPRequired(message, issued_at)) => {
                session.begin_otp(message.clone(), issued_at);
                return Err(ErpError::OTPRequired(message, issued_at).into());
            }
            Err(ErpError::InvalidCredentials) => {
                self.reject_password(slot, session);
                return Err(CoreError::InvalidCredentials);
            }
            Err(error) => return Err(self.erp_error(error)),
        }
        session.mark_signed_in();
        obs::set_regno(session.client.registration_number().ok());
        self.save(slot, session);
        Ok(())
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
            && (session.client.is_authenticated() || demo::is(&session.account));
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
                    #[expect(
                        clippy::disallowed_methods,
                        reason = "saved to session.json on the phone; nothing leaves it"
                    )]
                    let mut saved = session.client.export_persisted_session(saved_at_ms);
                    saved.cookies = None;
                    self.write(SESSION, &saved);
                }
                session.cookies.flush();
            }
        } else if should_flush {
            // Flush CookieManager outside `locks.account` so CookiePort JNI never runs under a lock.
            session.cookies.flush();
        }
        if session.client.is_authenticated() {
            // Every sign-in ends here: ERP comes before its backup again.
            self.erp_answered();
        }
        self.account_changed();
        self.push_forwarding();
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
        #[expect(
            clippy::disallowed_methods,
            reason = "saved to session.json on the phone; nothing leaves it"
        )]
        let mut saved = session.client.export_persisted_session(saved_at_ms);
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

    /// Saves `account`'s password over the saved account's when it's the same username
    /// (another username is another account, saved only once signed in).
    pub(crate) fn keep_accepted_password(&self, account: &Account) {
        // Open and seal outside `locks.account` so Keystore JNI never runs under a file lock.
        let Some(saved) = self.read_account() else {
            return;
        };
        // Case-insensitive like every other saved-account match: sign-in
        // upper-cases the typed username, a legacy save may not be.
        if !saved.username.eq_ignore_ascii_case(&account.username)
            || (saved.password() == Some(account.password.expose()) && !saved.rejected)
        {
            return;
        }
        let sealed = self.prepare_sealed(&account.password);
        {
            // Re-check username under `locks.account`: a sign-out meanwhile leaves nothing to
            // save over (no Keystore JNI needed for the username check).
            let file = self.lock_account();
            if !self
                .saved_username()
                .is_some_and(|saved| saved.eq_ignore_ascii_case(&account.username))
            {
                // Signed out or switched while sealing: as in `save`, the plain
                // password `prepare_sealed` cached must not outlive the account.
                self.shared.sealed.clear();
                return;
            }
            info!("password accepted before the otp: saved");
            self.write_account_held(&file, account, false, sealed);
        }
        self.account_changed();
        self.push_forwarding();
    }

    /// ERP rejected `session`'s saved password: its cookies go, no sign-in is tried with it
    /// again, its prompt closes (the calls waiting on it end) and, unless it was signed out or
    /// replaced meanwhile, the saved account says so.
    pub(crate) fn reject_password(&self, slot: &Arc<Slot>, session: &mut Session) {
        // ERP never judged the demo password; writing it rejected would
        // overwrite the real student's account from inside the preview.
        if demo::is(&session.account) {
            return;
        }
        warn!("ERP rejected the saved password; no more sign-ins with it");
        session.mark_password_rejected();
        self.write_account_of(slot, &session.account, true);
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
