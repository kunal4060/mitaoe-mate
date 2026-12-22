//! Account, session, OTP, semester and web-view exports on [`Core`].

use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use mmate_domain::account::{SavedAccount, SemesterState, SignIn};
use mmate_domain::dev::{ErpRecentPage, WebSession};
use mmate_domain::policy::problem::CoreError;

use crate::{Core, catch_async_result, catch_async_unit, debuggable, log_async_panic};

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

/// Runs the core sign-in on a dedicated thread and answers with its
/// result. The core future is not `Send`: `erp-client` holds a
/// `&dyn CaptchaSolver` (no `Send`/`Sync` bound on the trait) across
/// the captcha-image fetch, so the future can never satisfy
/// BoltFFI's `Send + 'static` export bound. Created, polled and
/// dropped on this one thread instead, it never crosses a thread;
/// only the `Send` inputs (core handle, flow, credentials — dropped
/// with the attempt, never stored or logged here) and the result
/// do. Nothing about the attempt itself changes: the core still
/// decides manual-captcha vs submit, the attempt gate still allows
/// exactly one POST per permit, and no credential is ever replayed
/// automatically. If the caller drops this export's future, the
/// thread still finishes the attempt, so the gate records the
/// outcome exactly once instead of abandoning a POST mid-flight.
/// A spawn failure drops the closure unsent — nothing was submitted.
async fn sign_in_on_thread<F, Fut>(make: F) -> Result<SignIn, CoreError>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = Result<SignIn, CoreError>>,
{
    let (reply, receiver) = futures::channel::oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("erp-sign-in".to_string())
        .spawn(move || {
            let result = std::panic::catch_unwind(AssertUnwindSafe(|| block_on(make())));
            let result = match result {
                Ok(result) => result,
                Err(_) => {
                    log_async_panic("panic in erp-sign-in thread");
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

    // --- Session, OTP & Account ---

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
        // is not `Send` (see `sign_in_on_thread`), so it runs whole
        // on a dedicated thread, like the `erp-login` dance.
        let core = self.0.clone();
        sign_in_on_thread(move || async move { core.sign_in(flow, username, password).await }).await
    }

    pub async fn submit_otp(&self, flow: String, code: String) -> Result<(), CoreError> {
        catch_async_result(self.0.submit_otp(flow, code)).await
    }

    pub async fn resend_otp(&self, flow: String) -> Result<Option<u64>, CoreError> {
        catch_async_result(self.0.resend_otp(flow)).await
    }

    pub async fn cancel_otp(&self, flow: String) -> Result<(), CoreError> {
        catch_async_result(self.0.cancel_otp(flow)).await
    }

    pub async fn await_otp(&self, flow: String) -> Result<(), CoreError> {
        catch_async_result(self.0.await_otp(flow)).await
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

    // --- Web Session & ERP Recent ---

    pub fn erp_recent(&self, flow: String) -> Vec<ErpRecentPage> {
        self.0.erp_recent(flow)
    }

    pub fn erp_visited(&self, flow: String, page: ErpRecentPage) -> Vec<ErpRecentPage> {
        self.0.erp_visited(flow, page)
    }

    pub async fn web_session(&self, flow: String, force: bool) -> Result<WebSession, CoreError> {
        catch_async_result(self.0.web_session(flow, force)).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_send_future_runs_whole_on_the_sign_in_thread() {
        // An `Rc` held across an await makes this future `!Send`,
        // like the core sign-in's `&dyn CaptchaSolver`; it must
        // still run to completion, created and dropped on the one
        // thread, with only the result crossing back.
        let result = block_on(sign_in_on_thread(|| async {
            let held = std::rc::Rc::new(1_u32);
            std::future::ready(()).await;
            assert_eq!(*held, 1);
            Ok(SignIn::Done)
        }));
        assert_eq!(result, Ok(SignIn::Done));
    }

    #[test]
    fn sign_in_error_crosses_back_unchanged() {
        let result = block_on(sign_in_on_thread(|| async {
            Err(CoreError::InvalidCredentials)
        }));
        assert_eq!(result, Err(CoreError::InvalidCredentials));
    }

    #[test]
    fn panic_on_the_sign_in_thread_is_an_error_not_a_hang() {
        let result = block_on(sign_in_on_thread(|| async {
            panic!("boom");
            #[expect(unreachable_code, reason = "the panic above is the test")]
            Ok(SignIn::Done)
        }));
        assert!(matches!(result, Err(CoreError::Other { .. })), "{result:?}");
    }
}
