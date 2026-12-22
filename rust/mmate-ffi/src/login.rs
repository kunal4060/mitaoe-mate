//! Real ERP login exports: the manual-captcha login dance
//! (`erp-client`) over the host's [`NetPort`], for the Kotlin
//! `LoginFlowGateway` implementation in `features/login`.
//!
//! Wiring only — this surface is unreachable in the shipped app:
//! the Kotlin gate (`REAL_ERP_LOGIN_ENABLED` in
//! `features/login/.../CaptchaChallenge.kt`) is still `false`, so
//! no credential field renders and nothing here is ever called.
//! The gate may flip only when, in order: (1) the legacy ERP path
//! in `mmate-core` is replaced and adopts this flow's session
//! (cookie jar + menu) into the core account state — today a
//! successful submit authenticates only this handle; (2) the
//! attempt gate's budget/cooldown is persisted across process
//! death by that core owner; (3) the manual flow is verified
//! end-to-end against the real ERP with a consented account.
//! Auto-captcha is deliberately not used here at all: the solver
//! handed to `erp-client` always declines
//! ([`DisabledSolver`]), because the classifier is uncalibrated
//! (`AUTO_CAPTCHA_CALIBRATED` is false — no labelled ERP captcha
//! sample exists). Manual entry is the only path, submission is
//! the student's tap only (`user_initiated` must be true or the
//! attempt gate refuses and nothing is sent), and payment is
//! absent by construction (`erp-client` never navigates it).
//!
//! One process-wide client on one dedicated thread: the attempt
//! gate's budget/cooldown and the pending challenge must survive
//! handle recreation (rotation, shell recomposition), and two
//! handles must never fan one tap into parallel POSTs. The
//! transport is the [`NetPort`] recorded by `Core::new` (one
//! `Core` per process in production; the first recorded port
//! wins, mirroring the debuggable latch in `lib.rs`).

use std::sync::{Arc, OnceLock};

use erp_client::{
    ChallengeFetch, ClientError, ErpClient, ErpClientConfig, LoginChallenge, LoginCredentials,
    Transport,
};
use erp_proto::auth::GateRefusal;
use erp_proto::captcha_solver::DisabledSolver;
use erp_proto::error::ErpError;
use erp_proto::http::{Method, Request, Response};
use erp_proto::login_flow::{ChallengeOutcome, ManualReason};
use mmate_domain::host::{Header, HttpRequest, TransportError as HostTransportError};

use crate::NetPort;

/// Why a challenge went to manual entry. Mirrors
/// `erp_proto::login_flow::ManualReason` plus the gateway-side
/// failure the Kotlin seam already names. With the declining
/// solver and uncalibrated policy, every real challenge today is
/// `NotCalibrated`; the rest exist so the mapping is total.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginManualReason {
    AutoDisabled,
    NotCalibrated,
    LowConfidence,
    Unsupported,
    AutoAlreadyUsed,
    AutoDisabledAfterWrongAnswer,
    SolverAlreadyRanForChallenge,
    GatewayFailed,
}

/// What the UI should show for a challenge. `AutoFilled` is part
/// of the mirrored contract but unreachable through this surface:
/// the declining solver never produces an answer, and the Kotlin
/// gateway additionally maps any auto outcome to manual while
/// uncalibrated. `Debug` redacts the answer to its length.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginCaptchaOutcome {
    AutoFilled {
        answer: String,
        confidence_milli: u32,
    },
    ManualRequired {
        reason: LoginManualReason,
    },
}

impl std::fmt::Debug for LoginCaptchaOutcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AutoFilled {
                answer,
                confidence_milli,
            } => f
                .debug_struct("AutoFilled")
                .field("answer_len", &answer.chars().count())
                .field("confidence_milli", confidence_milli)
                .finish(),
            Self::ManualRequired { reason } => f
                .debug_struct("ManualRequired")
                .field("reason", reason)
                .finish(),
        }
    }
}

/// One fetched challenge for the UI: image bytes to render (never
/// logged; `Debug` shows the length) and which fields the served
/// form actually carries. Form internals (action, hidden tokens,
/// field names) stay inside `erp-client`.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub struct LoginChallengeView {
    pub challenge_id: u64,
    pub captcha_image: Option<Vec<u8>>,
    pub captcha_content_type: Option<String>,
    pub has_captcha: bool,
    pub has_remember_me: bool,
    pub outcome: LoginCaptchaOutcome,
}

impl std::fmt::Debug for LoginChallengeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoginChallengeView")
            .field("challenge_id", &self.challenge_id)
            .field(
                "captcha_image_len",
                &self.captcha_image.as_ref().map(Vec::len),
            )
            .field("has_captcha", &self.has_captcha)
            .field("has_remember_me", &self.has_remember_me)
            .field("outcome", &self.outcome)
            .finish()
    }
}

/// Why a login operation failed, at the granularity the UI's next
/// step needs. No variant carries ERP wording, a URL, or anything
/// the student typed: payloads from `ErpError` are dropped here,
/// not forwarded across the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginFailureKind {
    /// Never reached the ERP (offline/DNS/TLS). Nothing consumed.
    Network,
    InvalidCredentials,
    CaptchaWrong,
    CaptchaRequired,
    PasswordExpired,
    /// ERP-side lockout; `retry_after_secs` when the ERP printed one.
    LockedOut,
    /// Attempt-gate cooldown; `until_unix` says when a tap may retry.
    CoolingDown,
    /// A submit is already in flight; this tap sent nothing.
    AttemptInFlight,
    /// The POST was sent but its outcome is unconfirmed. The gate
    /// already applied the abandon cooldown; never auto-retried.
    OutcomeUnknown,
    /// ERP answered with a server error or rejected the login for
    /// an unclassified reason (budget-counted by the gate).
    ErpUnavailable,
    /// The login page/response no longer matches a known layout.
    LayoutChanged,
    /// Refused before anything was sent (blank fields, no pending
    /// challenge, non-user-initiated submit).
    InvalidArgument,
    /// Panic across the boundary or another unexpected failure.
    Other,
}

/// Result of fetching/refreshing a challenge. A data enum, not a
/// thrown error, so the Kotlin gateway maps every arm exactly.
#[derive(Debug, Clone, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginFetch {
    Challenge {
        challenge: LoginChallengeView,
    },
    /// The jar already authenticates; no captcha needed.
    AlreadySignedIn,
    Failed {
        kind: LoginFailureKind,
    },
}

/// Result of the one gated submit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[boltffi::data]
pub enum LoginSubmitOutcome {
    Success,
    Failed {
        kind: LoginFailureKind,
        retry_after_secs: Option<u64>,
        until_unix: Option<u64>,
    },
}

impl LoginSubmitOutcome {
    fn failed(kind: LoginFailureKind) -> Self {
        Self::Failed {
            kind,
            retry_after_secs: None,
            until_unix: None,
        }
    }
}

/// The host [`NetPort`] as an `erp-client` [`Transport`]: one hop,
/// no redirect following, no cookie store (the client's
/// host-pinned jar is the only jar) — exactly the port's existing
/// contract. Two honest limits of that contract: the body cap is
/// enforced on the received body (the port has no streaming cap
/// parameter; its own in-memory bound still applies underneath),
/// and a host timeout cannot be classified never-sent vs
/// sent-unknown, so it maps to sent-unknown — the safe side for
/// the attempt gate (abandon cooldown, never a free replay). A
/// connect failure is never-sent by definition.
struct NetPortTransport(Arc<dyn NetPort>);

/// Whole-hop timeout for login traffic. Matches the core's
/// default ERP request timeout (30 s, see `sanitize_dev_config`).
const LOGIN_TIMEOUT_MS: u32 = 30_000;
const LOGIN_CONNECT_TIMEOUT_MS: u32 = 10_000;

impl Transport for NetPortTransport {
    async fn send(
        &self,
        request: Request,
        body_limit: usize,
    ) -> Result<Response, erp_client::TransportError> {
        let host_request = HttpRequest {
            method: match request.method {
                Method::Get => "GET".to_string(),
                Method::Post => "POST".to_string(),
            },
            url: request.url,
            headers: request
                .headers
                .into_iter()
                .map(|(name, value)| Header { name, value })
                .collect(),
            body: request.body,
            timeout_ms: LOGIN_TIMEOUT_MS,
            connect_timeout_ms: LOGIN_CONNECT_TIMEOUT_MS,
            download_to: None,
        };
        let response = self.0.http_send(host_request).await.map_err(|error| {
            // Reason text is dropped: host diagnostics can embed a
            // URL path (session-encrypted hrefs) and must not ride
            // into client errors.
            match error {
                HostTransportError::Connect { .. } => {
                    erp_client::TransportError::never_sent("connect failed")
                }
                HostTransportError::Timeout { .. } | HostTransportError::Other { .. } => {
                    erp_client::TransportError::sent_unknown("hop outcome unknown")
                }
            }
        })?;
        if response.body.len() > body_limit {
            return Err(erp_client::TransportError::new(
                erp_client::TransportErrorKind::TooLarge,
                "response body over cap",
            ));
        }
        let set_cookies = response
            .headers
            .iter()
            .filter(|header| header.name.eq_ignore_ascii_case("set-cookie"))
            .map(|header| header.value.clone())
            .collect();
        Ok(Response {
            status: response.status,
            headers: response
                .headers
                .into_iter()
                .map(|header| (header.name, header.value))
                .collect(),
            set_cookies,
            body: response.body,
        })
    }
}

type LoginClient = ErpClient<NetPortTransport>;

/// One command for the login thread. Credentials move by value into
/// the submit command and are dropped with it after the attempt;
/// they are never stored on the thread beyond the call.
enum LoginCommand {
    Fetch(futures::channel::oneshot::Sender<LoginFetch>),
    Refresh(futures::channel::oneshot::Sender<LoginFetch>),
    Submit {
        username: String,
        password: String,
        captcha_answer: String,
        remember_me: bool,
        user_initiated: bool,
        reply: futures::channel::oneshot::Sender<LoginSubmitOutcome>,
    },
    Reset(futures::channel::oneshot::Sender<()>),
}

/// The login thread's command sender. The client itself never
/// leaves that thread: `erp-client`'s futures borrow a
/// `&dyn CaptchaSolver`, which is not `Send`, so the dance cannot
/// run inside a BoltFFI async export directly. One thread also
/// serialises fetch/refresh/submit/reset by construction — two
/// handles can never fan one tap into parallel POSTs — and the
/// attempt gate's budget/cooldown survive handle recreation.
static LOGIN_THREAD: OnceLock<std::sync::Mutex<std::sync::mpsc::Sender<LoginCommand>>> =
    OnceLock::new();
static LOGIN_NET: OnceLock<Arc<dyn NetPort>> = OnceLock::new();

/// Record the host transport at `Core::new`. First core wins:
/// production has one `Core` per process, and silently swapping
/// the transport under a live attempt gate would be worse than
/// keeping the original.
pub(crate) fn record_net_port(net: Arc<dyn NetPort>) {
    drop(LOGIN_NET.set(net));
}

fn login_sender() -> Option<std::sync::mpsc::Sender<LoginCommand>> {
    let net = LOGIN_NET.get()?.clone();
    let sender = LOGIN_THREAD.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<LoginCommand>();
        // A failed spawn leaves a sender whose commands all fail
        // closed (reply channels drop, callers map that to Other)
        // rather than panicking across the boundary.
        drop(
            std::thread::Builder::new()
                .name("erp-login".to_string())
                .spawn(move || login_thread(net, rx)),
        );
        std::sync::Mutex::new(tx)
    });
    Some(
        sender
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_else(|poisoned| poisoned.into_inner().clone()),
    )
}

/// Poll one login operation to completion on the login thread.
/// The foreign `NetPort` future wakes this thread through the
/// waker when the host hop answers.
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

fn login_thread(net: Arc<dyn NetPort>, rx: std::sync::mpsc::Receiver<LoginCommand>) {
    let mut client = ErpClient::new(NetPortTransport(net), ErpClientConfig::default());
    while let Ok(command) = rx.recv() {
        // A panic inside one operation must not kill the thread (and
        // with it every later login): reply Other, drop the pending
        // challenge/session, keep the attempt gate's budget.
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            run_command(&mut client, command)
        }));
        if outcome.is_err() {
            crate::log_async_panic("panic in erp-login thread");
            client.sign_out_local();
        }
    }
}

fn run_command(client: &mut LoginClient, command: LoginCommand) {
    match command {
        LoginCommand::Fetch(reply) => {
            let result = block_on(client.fetch_login_challenge(&DisabledSolver, now_unix()));
            drop(reply.send(match result {
                Ok(ChallengeFetch::Challenge(challenge)) => LoginFetch::Challenge {
                    challenge: challenge_view(challenge),
                },
                Ok(ChallengeFetch::AlreadySignedIn) => LoginFetch::AlreadySignedIn,
                Err(error) => LoginFetch::Failed {
                    kind: failure_kind(&error),
                },
            }));
        }
        LoginCommand::Refresh(reply) => {
            let result = block_on(client.refresh_captcha_image(&DisabledSolver, now_unix()));
            drop(reply.send(match result {
                Ok(challenge) => LoginFetch::Challenge {
                    challenge: challenge_view(challenge),
                },
                Err(error) => LoginFetch::Failed {
                    kind: failure_kind(&error),
                },
            }));
        }
        LoginCommand::Submit {
            username,
            password,
            captcha_answer,
            remember_me,
            user_initiated,
            reply,
        } => {
            let credentials = LoginCredentials {
                identifier: &username,
                password: &password,
                captcha_answer: &captcha_answer,
                remember_me,
            };
            let result = block_on(client.submit_login(&credentials, user_initiated, now_unix()));
            #[expect(
                clippy::let_underscore_must_use,
                reason = "caller may have dropped the export future; the attempt already finished"
            )]
            let _ = reply.send(submit_outcome(result));
        }
        LoginCommand::Reset(reply) => {
            client.sign_out_local();
            #[expect(
                clippy::let_underscore_must_use,
                reason = "caller may have dropped the export future; the reset already ran"
            )]
            let _ = reply.send(());
        }
    }
}

fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}

fn manual_reason(reason: ManualReason) -> LoginManualReason {
    match reason {
        ManualReason::AutoDisabled => LoginManualReason::AutoDisabled,
        ManualReason::NotCalibrated => LoginManualReason::NotCalibrated,
        ManualReason::LowConfidence => LoginManualReason::LowConfidence,
        ManualReason::Unsupported => LoginManualReason::Unsupported,
        ManualReason::AutoAlreadyUsed => LoginManualReason::AutoAlreadyUsed,
        ManualReason::AutoDisabledAfterWrongAnswer => {
            LoginManualReason::AutoDisabledAfterWrongAnswer
        }
        ManualReason::SolverAlreadyRanForChallenge => {
            LoginManualReason::SolverAlreadyRanForChallenge
        }
    }
}

fn challenge_view(challenge: LoginChallenge) -> LoginChallengeView {
    LoginChallengeView {
        challenge_id: challenge.id,
        captcha_image: challenge.captcha_image,
        captcha_content_type: challenge.captcha_content_type,
        has_captcha: challenge.has_captcha,
        has_remember_me: challenge.has_remember_me,
        outcome: match challenge.outcome {
            ChallengeOutcome::AutoFilled {
                answer,
                confidence_milli,
            } => LoginCaptchaOutcome::AutoFilled {
                answer,
                confidence_milli,
            },
            ChallengeOutcome::ManualRequired { reason } => LoginCaptchaOutcome::ManualRequired {
                reason: manual_reason(reason),
            },
        },
    }
}

fn failure_kind(error: &ClientError) -> LoginFailureKind {
    match error {
        ClientError::OutcomeUnknown => LoginFailureKind::OutcomeUnknown,
        ClientError::Gate(GateRefusal::AttemptInFlight) => LoginFailureKind::AttemptInFlight,
        ClientError::Gate(GateRefusal::CoolingDown { .. }) => LoginFailureKind::CoolingDown,
        ClientError::Gate(GateRefusal::LockedOut { .. }) => LoginFailureKind::LockedOut,
        // A non-user-initiated submit is a caller bug refused
        // before anything was sent.
        ClientError::Gate(GateRefusal::UserActionRequired) => LoginFailureKind::InvalidArgument,
        ClientError::Erp(error) => match error {
            ErpError::NetworkError => LoginFailureKind::Network,
            ErpError::InvalidCredentials => LoginFailureKind::InvalidCredentials,
            ErpError::CaptchaWrong => LoginFailureKind::CaptchaWrong,
            ErpError::CaptchaRequired => LoginFailureKind::CaptchaRequired,
            ErpError::PasswordExpired => LoginFailureKind::PasswordExpired,
            ErpError::LockedOut { .. } => LoginFailureKind::LockedOut,
            ErpError::SessionExpired => LoginFailureKind::ErpUnavailable,
            ErpError::ErpServerError(_) | ErpError::AuthenticationFailed(_) => {
                LoginFailureKind::ErpUnavailable
            }
            ErpError::UnrecognisedLayout { .. } | ErpError::ReconPending(_) => {
                LoginFailureKind::LayoutChanged
            }
            ErpError::InvalidArgument(_) => LoginFailureKind::InvalidArgument,
            ErpError::ConfigurationError(_) => LoginFailureKind::Other,
        },
    }
}

fn submit_outcome(result: Result<(), ClientError>) -> LoginSubmitOutcome {
    match result {
        Ok(()) => LoginSubmitOutcome::Success,
        Err(error) => {
            let (retry_after_secs, until_unix) = match &error {
                ClientError::Erp(ErpError::LockedOut { retry_after_secs }) => {
                    (*retry_after_secs, None)
                }
                ClientError::Gate(GateRefusal::CoolingDown { until_unix }) => {
                    (None, Some(*until_unix))
                }
                ClientError::Gate(GateRefusal::LockedOut { until_unix }) => (None, *until_unix),
                _ => (None, None),
            };
            LoginSubmitOutcome::Failed {
                kind: failure_kind(&error),
                retry_after_secs,
                until_unix,
            }
        }
    }
}

/// Handle to the process-wide login thread. Obtained from
/// `Core::login_flow`; cheap to recreate, the client (and its
/// attempt gate) is shared on that thread.
#[boltffi::export]
pub struct ErpLoginFlow(std::sync::mpsc::Sender<LoginCommand>);

impl ErpLoginFlow {
    pub(crate) fn shared() -> Option<Self> {
        login_sender().map(Self)
    }

    async fn fetch(&self, refresh: bool) -> LoginFetch {
        let (reply, receiver) = futures::channel::oneshot::channel();
        let command = if refresh {
            LoginCommand::Refresh(reply)
        } else {
            LoginCommand::Fetch(reply)
        };
        if self.0.send(command).is_err() {
            return LoginFetch::Failed {
                kind: LoginFailureKind::Other,
            };
        }
        receiver.await.unwrap_or(LoginFetch::Failed {
            kind: LoginFailureKind::Other,
        })
    }
}

#[boltffi::export]
impl ErpLoginFlow {
    /// Fetch the login page + captcha image and present a fresh
    /// challenge. Not a credential attempt: no budget consumed,
    /// nothing submitted. Manual entry always (declining solver).
    pub async fn fetch_challenge(&self) -> LoginFetch {
        self.fetch(false).await
    }

    /// Re-fetch just the captcha image for the pending challenge
    /// (the student's "New image" tap). New challenge id; the old
    /// answer belongs to the old image and is discarded by the UI.
    pub async fn refresh_challenge(&self) -> LoginFetch {
        self.fetch(true).await
    }

    /// Submit the one gated login attempt. `user_initiated` must
    /// be true — the student's sign-in tap — or the attempt gate
    /// refuses and nothing is sent. Exactly one POST per permit,
    /// outcome recorded on the gate exactly once, no retry at any
    /// layer. Credentials are never stored, logged, or echoed in
    /// the outcome.
    pub async fn submit(
        &self,
        username: String,
        password: String,
        captcha_answer: String,
        remember_me: bool,
        user_initiated: bool,
    ) -> LoginSubmitOutcome {
        let (reply, receiver) = futures::channel::oneshot::channel();
        let command = LoginCommand::Submit {
            username,
            password,
            captcha_answer,
            remember_me,
            user_initiated,
            reply,
        };
        if self.0.send(command).is_err() {
            return LoginSubmitOutcome::failed(LoginFailureKind::Other);
        }
        receiver
            .await
            .unwrap_or_else(|_| LoginSubmitOutcome::failed(LoginFailureKind::Other))
    }

    /// Local reset for a genuinely new login session: jar, menu
    /// and pending challenge dropped, per-login auto state reset.
    /// The attempt gate's budget/cooldown deliberately survive —
    /// this is never a budget-reset button.
    pub async fn reset_for_new_login(&self) {
        let (reply, receiver) = futures::channel::oneshot::channel();
        if self.0.send(LoginCommand::Reset(reply)).is_ok() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "reset is best-effort; a dropped reply means the login thread is gone"
            )]
            let _ = receiver.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mmate_domain::host::HttpResponse;

    struct StubNet {
        result: Result<HttpResponse, HostTransportError>,
    }

    #[async_trait::async_trait]
    impl NetPort for StubNet {
        async fn http_send(
            &self,
            _request: HttpRequest,
        ) -> Result<HttpResponse, HostTransportError> {
            self.result.clone()
        }

        fn ws_open(&self, _id: u64, _url: String) {}

        fn ws_send(&self, _id: u64, _text: String) -> bool {
            false
        }

        fn ws_disconnect(&self, _id: u64) {}

        async fn proof_ws_open(
            &self,
            _url: String,
            _headers: Vec<Header>,
            _timeout_ms: u32,
        ) -> Result<mmate_domain::host::ProofOpened, HostTransportError> {
            Err(HostTransportError::Other {
                reason: "stub".to_string(),
            })
        }

        async fn proof_ws_send(
            &self,
            _id: u64,
            _frame: mmate_domain::host::ProofFrame,
        ) -> Result<(), HostTransportError> {
            Err(HostTransportError::Other {
                reason: "stub".to_string(),
            })
        }

        async fn proof_ws_receive(
            &self,
            _id: u64,
        ) -> Result<Option<mmate_domain::host::ProofFrame>, HostTransportError> {
            Err(HostTransportError::Other {
                reason: "stub".to_string(),
            })
        }

        fn proof_ws_shutdown(&self, _id: u64) {}
    }

    fn transport(result: Result<HttpResponse, HostTransportError>) -> NetPortTransport {
        NetPortTransport(Arc::new(StubNet { result }))
    }

    fn block_on_test<F: Future>(future: F) -> F::Output {
        // No tokio in this crate: poll with a no-op waker. The
        // stub futures complete on first poll.
        use std::task::{Context, Poll, Waker};
        let mut context = Context::from_waker(Waker::noop());
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut context) {
                Poll::Ready(output) => return output,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    #[test]
    fn transport_maps_hop_and_set_cookies() {
        let response = HttpResponse {
            status: 302,
            headers: vec![
                Header {
                    name: "Location".to_string(),
                    value: "/home".to_string(),
                },
                Header {
                    name: "Set-Cookie".to_string(),
                    value: "session=abc; Path=/".to_string(),
                },
            ],
            url: "https://mitaoe.mastersofterp.in/".to_string(),
            body: b"ok".to_vec(),
            saved_size: None,
        };
        let got = block_on_test(
            transport(Ok(response)).send(Request::get("https://mitaoe.mastersofterp.in/"), 1024),
        )
        .expect("hop");
        assert_eq!(got.status, 302);
        assert_eq!(got.set_cookies, vec!["session=abc; Path=/".to_string()]);
        assert_eq!(got.header("location"), Some("/home"));
    }

    #[test]
    fn transport_classifies_failures_for_the_gate() {
        // Connect: never sent. Timeout/other: sent-unknown (the
        // safe side — never a free credential replay). Host reason
        // text never crosses into the client error.
        let connect = block_on_test(
            transport(Err(HostTransportError::Connect {
                reason: "dns https://mitaoe.mastersofterp.in/secret".to_string(),
            }))
            .send(Request::get("https://mitaoe.mastersofterp.in/"), 1024),
        )
        .expect_err("connect fails");
        assert_eq!(connect.kind, erp_client::TransportErrorKind::NeverSent);
        assert!(!connect.message.contains("secret"), "{}", connect.message);

        let timeout = block_on_test(
            transport(Err(HostTransportError::Timeout {
                reason: "slow".to_string(),
            }))
            .send(Request::get("https://mitaoe.mastersofterp.in/"), 1024),
        )
        .expect_err("timeout fails");
        assert_eq!(timeout.kind, erp_client::TransportErrorKind::SentUnknown);
    }

    #[test]
    fn transport_enforces_body_cap() {
        let response = HttpResponse {
            status: 200,
            headers: Vec::new(),
            url: "https://mitaoe.mastersofterp.in/".to_string(),
            body: vec![b'x'; 2048],
            saved_size: None,
        };
        let error = block_on_test(
            transport(Ok(response)).send(Request::get("https://mitaoe.mastersofterp.in/"), 1024),
        )
        .expect_err("over cap");
        assert_eq!(error.kind, erp_client::TransportErrorKind::TooLarge);
    }

    #[test]
    fn failure_mapping_is_total_and_payload_free() {
        // ERP wording in payloads never reaches the UI kind.
        assert_eq!(
            failure_kind(&ClientError::Erp(ErpError::AuthenticationFailed(
                "wording".to_string()
            ))),
            LoginFailureKind::ErpUnavailable
        );
        assert_eq!(
            failure_kind(&ClientError::Erp(ErpError::CaptchaWrong)),
            LoginFailureKind::CaptchaWrong
        );
        assert_eq!(
            failure_kind(&ClientError::Gate(GateRefusal::UserActionRequired)),
            LoginFailureKind::InvalidArgument
        );
        assert_eq!(
            submit_outcome(Err(ClientError::Gate(GateRefusal::CoolingDown {
                until_unix: 1_700_000_000
            }))),
            LoginSubmitOutcome::Failed {
                kind: LoginFailureKind::CoolingDown,
                retry_after_secs: None,
                until_unix: Some(1_700_000_000),
            }
        );
        assert_eq!(
            submit_outcome(Err(ClientError::Erp(ErpError::LockedOut {
                retry_after_secs: Some(900)
            }))),
            LoginSubmitOutcome::Failed {
                kind: LoginFailureKind::LockedOut,
                retry_after_secs: Some(900),
                until_unix: None,
            }
        );
    }

    #[test]
    fn challenge_view_redacts_image_and_answer() {
        let view = challenge_view(LoginChallenge {
            id: 7,
            captcha_image: Some(vec![1, 2, 3]),
            captcha_content_type: Some("image/png".to_string()),
            outcome: ChallengeOutcome::AutoFilled {
                answer: "Ab3d".to_string(),
                confidence_milli: 990,
            },
            has_captcha: true,
            has_remember_me: false,
        });
        let shown = format!("{view:?}");
        assert!(!shown.contains("Ab3d"), "{shown}");
        assert!(shown.contains("answer_len: 4"), "{shown}");
        assert!(shown.contains("captcha_image_len: Some(3)"), "{shown}");
    }
}
