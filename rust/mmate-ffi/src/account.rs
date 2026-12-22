//! Account, session, semester and ERP-recent exports on [`Core`].

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use mmate_core::LoginChallengeFetch;
use mmate_domain::account::{SavedAccount, SemesterState, SignIn};
use mmate_domain::dev::{ErpRecentPage, WebSession};
use mmate_domain::policy::problem::CoreError;

use crate::{
    Core, LoginCaptchaOutcome, LoginChallengeView, LoginFetch, LoginManualReason,
    catch_async_result, catch_async_unit, debuggable, log_async_panic,
};

/// Poll one sign-in to completion on its dedicated thread. The
/// foreign `NetPort` future (and any lock waiter) wakes this thread
/// through the waker when it can make progress. Same pattern as the
/// `erp-login` thread in `login.rs`.
fn block_on<F: Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Wake};
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
        fn wake_by_ref(self: &Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::park(),
        }
    }
}

/// Runs one core login operation (`sign_in`, `fetch_login_challenge`,
/// `submit_login`, `refresh_login_captcha`) on a dedicated thread and
/// answers with its result. The core futures are not `Send`:
/// `erp-client` holds a `&dyn CaptchaSolver` (no `Send`/`Sync` bound
/// on the trait) across the captcha-image fetch, so they can never
/// satisfy BoltFFI's `Send + 'static` export bound. Created, polled
/// and dropped on this one thread instead, a future never crosses a
/// thread; only the `Send` inputs (core handle, flow, credentials —
/// dropped with the attempt, never stored or logged here) and the
/// result do. Nothing about the attempt itself changes: the core
/// still decides manual-captcha vs submit, the attempt gate still
/// allows exactly one POST per permit, and no credential is ever
/// replayed automatically. If the caller drops this export's future,
/// the thread still finishes the operation, so the gate records the
/// outcome exactly once instead of abandoning a POST mid-flight.
/// A spawn failure drops the closure unsent — nothing was submitted.
async fn login_on_thread<T, F, Fut>(thread_name: &'static str, make: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<T, CoreError>>,
{
    let (reply, receiver) = futures::channel::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name(thread_name.to_string())
        .spawn(move || {
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| block_on(make())));
            let result = match result {
                Ok(result) => result,
                Err(_) => {
                    log_async_panic("panic in erp login thread");
                    Err(CoreError::Other {
                        reason: "Sign-in failed unexpectedly.".into(),
                    })
                }
            };
            // Caller may have dropped the export future; the attempt
            // still finished above and its outcome is recorded.
            drop(reply.send(result));
        });
    if spawned.is_err() {
        return Err(CoreError::Other {
            reason: "Sign-in couldn't start on this device.".into(),
        });
    }
    receiver.await.unwrap_or_else(|_| {
        Err(CoreError::Other {
            reason: "Sign-in failed unexpectedly.".into(),
        })
    })
}

/// The core's challenge as the FFI view the Kotlin login gateway
/// already maps (`login.rs`). The core surfaces no auto-solver
/// pre-fill — its solver is uncalibrated and declines — so the
/// outcome is always manual entry for that reason, never a
/// synthesised answer. Image bytes pass through unlogged (the
/// view's `Debug` shows only their length).
fn challenge_view(challenge: mmate_core::LoginChallengeView) -> LoginChallengeView {
    LoginChallengeView {
        challenge_id: challenge.id,
        captcha_image: challenge.captcha_image,
        captcha_content_type: challenge.captcha_content_type,
        has_captcha: challenge.has_captcha,
        has_remember_me: challenge.has_remember_me,
        outcome: LoginCaptchaOutcome::ManualRequired {
            reason: LoginManualReason::NotCalibrated,
        },
    }
}

fn login_fetch(fetched: LoginChallengeFetch) -> LoginFetch {
    match fetched {
        LoginChallengeFetch::Challenge(challenge) => LoginFetch::Challenge {
            challenge: challenge_view(challenge),
        },
        LoginChallengeFetch::AlreadySignedIn => LoginFetch::AlreadySignedIn,
    }
}

#[boltffi::export]
impl Core {
    // --- Semesters ---

    pub fn semester_read_cache(&self, flow: String) -> SemesterState {
        self.0.semester_read_cache(flow)
    }

    pub async fn semester_refresh(&self, flow: String, trigger: String) {
        catch_async_unit(self.0.semester_refresh(flow, trigger)).await;
    }

    pub fn semester_pick(&self, flow: String, id: String) -> Result<bool, CoreError> {
        self.0.semester_pick(flow, id)
    }

    // --- Session & Account ---

    pub fn signed_in_user(&self, flow: String) -> Option<String> {
        self.0.signed_in_user(flow)
    }

    pub fn saved_account(&self, flow: String) -> Option<SavedAccount> {
        self.0.saved_account(flow)
    }

    /// Debuggable-only (Developer → Set credentials prefill); the core
    /// refuses in release too, this keeps the bindings surface closed even
    /// if that check regresses.
    pub fn saved_password(&self, flow: String) -> Option<String> {
        if !debuggable() {
            return None;
        }
        self.0.saved_password(flow)
    }

    pub async fn sign_in(
        &self,
        flow: String,
        username: String,
        password: String,
    ) -> Result<SignIn, CoreError> {
        // Not `catch_async_result(self.0.sign_in(..))`: that future
        // is not `Send` (see `login_on_thread`), so it runs whole
        // on a dedicated thread, like the `erp-login` dance.
        let core = self.0.clone();
        login_on_thread("erp-sign-in", move || async move {
            core.sign_in(flow, username, password).await
        })
        .await
    }

    /// Fetch the ERP login page + captcha image for a manual sign-in
    /// as `username`, through the core session owner: on success the
    /// pending session (attempt gate, pre-login jar, typed
    /// credentials) is held by the core for [`Core::submit_login`],
    /// and `AlreadySignedIn` means the core already installed and
    /// saved the session. Not a credential attempt: no password is
    /// submitted and no attempt budget is consumed. This is the
    /// session-adopting path the Kotlin gateway switches to; the
    /// standalone `ErpLoginFlow` exports stay until that switch
    /// lands. Unreachable while the Kotlin real-login gate is
    /// closed. Errors are the core's student-facing `CoreError`,
    /// exactly as `sign_in` returns them.
    pub async fn fetch_login_challenge(
        &self,
        flow: String,
        username: String,
        password: String,
    ) -> Result<LoginFetch, CoreError> {
        let core = self.0.clone();
        login_on_thread("erp-fetch-challenge", move || async move {
            core.fetch_login_challenge(flow, username, password)
                .await
                .map(login_fetch)
        })
        .await
    }

    /// Submit the one gated login attempt for the pending challenge
    /// with the captcha answer the student typed (`remember_me`
    /// only when they ticked it and the form offers it). Exactly
    /// one POST per attempt-gate permit; a refusal (cooldown,
    /// lockout, attempt in flight) sends nothing and answers the
    /// core's `CoreError`. On success the core installs and saves
    /// the session — this handle is signed in, no separate adoption
    /// step. Call only from the student's sign-in tap; there is no
    /// retry at any layer.
    pub async fn submit_login(
        &self,
        flow: String,
        captcha_answer: String,
        remember_me: bool,
    ) -> Result<SignIn, CoreError> {
        let core = self.0.clone();
        login_on_thread("erp-submit-login", move || async move {
            core.submit_login(flow, captcha_answer, remember_me).await
        })
        .await
    }

    /// Re-fetch just the captcha image for the pending challenge
    /// (the student's "New image" tap), through the core session
    /// owner. New challenge id; the old answer belongs to the old
    /// image and is discarded by the UI. No credential attempt is
    /// consumed.
    pub async fn refresh_login_captcha(
        &self,
        flow: String,
    ) -> Result<LoginChallengeView, CoreError> {
        let core = self.0.clone();
        login_on_thread("erp-refresh-captcha", move || async move {
            core.refresh_login_captcha(flow).await.map(challenge_view)
        })
        .await
    }

    pub async fn sign_out(&self, flow: String, everywhere: bool) {
        catch_async_unit(self.0.sign_out(flow, everywhere)).await;
    }

    pub async fn enter_demo_preview(&self, flow: String) -> Result<(), CoreError> {
        catch_async_result(self.0.enter_demo_preview(flow)).await
    }

    pub fn password_rejected_on_server(&self, flow: String) {
        self.0.password_rejected_on_server(flow);
    }

    pub fn follow_account(&self, flow: String) {
        self.0.clone().follow_account(flow);
    }

    pub fn onboarding_done(&self, flow: String) {
        self.0.onboarding_done(flow);
    }

    // --- ERP Recent ---

    pub fn erp_recent(&self, flow: String) -> Vec<ErpRecentPage> {
        self.0.erp_recent(flow)
    }

    pub fn erp_visited(&self, flow: String, page: ErpRecentPage) -> Vec<ErpRecentPage> {
        self.0.erp_visited(flow, page)
    }

    /// A confirmed session for the in-app ERP WebView (clean
    /// `erp-client` confirmation; `force` re-confirms after a login
    /// bounce). Never replays credentials and never hands out a
    /// payment page. On the dedicated thread like the other
    /// `erp-client`-touching exports (see `login_on_thread`).
    pub async fn web_session(&self, flow: String, force: bool) -> Result<WebSession, CoreError> {
        let core = self.0.clone();
        login_on_thread("erp-web-session", move || async move {
            core.web_session(flow, force).await
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_send_future_runs_whole_on_the_login_thread() {
        // An `Rc` held across an await makes this future `!Send`,
        // like the core sign-in's `&dyn CaptchaSolver`; it must
        // still run to completion, created and dropped on the one
        // thread, with only the result crossing back.
        let result = block_on(login_on_thread("erp-sign-in", || async {
            let held = std::rc::Rc::new(1_u32);
            std::future::ready(()).await;
            assert_eq!(*held, 1);
            Ok(SignIn::Done)
        }));
        assert_eq!(result, Ok(SignIn::Done));
    }

    #[test]
    fn login_error_crosses_back_unchanged() {
        let result: Result<SignIn, CoreError> =
            block_on(login_on_thread("erp-submit-login", || async {
                Err(CoreError::InvalidCredentials)
            }));
        assert_eq!(result, Err(CoreError::InvalidCredentials));
    }

    #[test]
    fn panic_on_the_login_thread_is_an_error_not_a_hang() {
        let result = block_on(login_on_thread("erp-fetch-challenge", || async {
            panic!("boom");
            #[expect(unreachable_code, reason = "the panic above is the test")]
            Ok(SignIn::Done)
        }));
        assert!(matches!(result, Err(CoreError::Other { .. })), "{result:?}");
    }

    fn core_challenge() -> mmate_core::LoginChallengeView {
        mmate_core::LoginChallengeView {
            id: 7,
            captcha_image: Some(vec![1, 2, 3]),
            captcha_content_type: Some("image/png".to_string()),
            has_captcha: true,
            has_remember_me: false,
        }
    }

    #[test]
    fn core_challenge_maps_to_manual_ffi_view() {
        // Every field crosses unchanged; the outcome is manual entry
        // (uncalibrated solver), never a synthesised auto answer.
        let view = challenge_view(core_challenge());
        assert_eq!(view.challenge_id, 7);
        assert_eq!(view.captcha_image, Some(vec![1, 2, 3]));
        assert_eq!(view.captcha_content_type.as_deref(), Some("image/png"));
        assert!(view.has_captcha);
        assert!(!view.has_remember_me);
        assert_eq!(
            view.outcome,
            LoginCaptchaOutcome::ManualRequired {
                reason: LoginManualReason::NotCalibrated
            }
        );
        // The image bytes stay out of Debug, as in `login.rs`.
        let shown = format!("{view:?}");
        assert!(shown.contains("captcha_image_len: Some(3)"), "{shown}");
    }

    #[test]
    fn core_fetch_maps_both_arms() {
        assert_eq!(
            login_fetch(LoginChallengeFetch::AlreadySignedIn),
            LoginFetch::AlreadySignedIn
        );
        assert_eq!(
            login_fetch(LoginChallengeFetch::Challenge(core_challenge())),
            LoginFetch::Challenge {
                challenge: challenge_view(core_challenge())
            }
        );
    }
}
