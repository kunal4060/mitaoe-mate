//! The ERP session client: login dance, menu navigation, page
//! fetch, expiry detection — over a [`Transport`] seam.
//!
//! State machine (transport level; the full session machine is the
//! clean core's, PHASE-F §3): `SignedOut` → (challenge fetched) →
//! one gated POST → `Active` with an in-memory [`MenuMap`], or a
//! typed rejection recorded on the gate. A restored jar starts
//! `Unknown`: the first fetch resolves it to `Active` or
//! `Expired`. Expiry (login-form bounce, 401/403) discards the
//! menu map, keeps the jar (Remember-Me may revive it — F-D4
//! interim) and surfaces `SessionExpired`; nothing re-logins
//! automatically, ever (`AUTOMATIC_CREDENTIAL_REPLAY = false`).
//!
//! Hard rules enforced here, not by convention:
//! - Every request URL is resolved against the origin pin before
//!   sending; off-pin redirect hops are refused, never followed.
//! - A login POST needs the one [`AttemptPermit`] from
//!   [`LoginFlow::submit`] (user-initiated, cooldown/lockout
//!   aware) and is sent exactly once; the outcome is recorded by
//!   value exactly once, including the never-sent vs
//!   sent-outcome-unknown distinction.
//! - Payment menu labels never resolve (see [`crate::menu`]); a
//!   disabled `PageSpec` (hostel fees) refuses before any request.
//! - Discovered hrefs, form actions, hidden tokens, captcha
//!   answers and passwords never appear in `Debug` or errors.

use std::fmt;
use std::time::Duration;

use erp_proto::auth::{AttemptPermit, FailureKind, GateRefusal, normalise_identifier};
use erp_proto::captcha_solver::{CaptchaImage, CaptchaSolver, TemplateCaptchaSolver};
use erp_proto::error::ErpError;
use erp_proto::http::{
    MAX_CAPTCHA_IMAGE_BYTES, MAX_DOWNLOAD_BODY_BYTES, MAX_RESPONSE_BODY_BYTES, Method, Request,
    Response,
};
use erp_proto::login_flow::{ChallengeOutcome, LoginFlow};
use erp_proto::pagespec::{PageSpec, Query};
use erp_proto::parsers::profile::photo_src_live;

use crate::cookies::CookieJar;
use crate::improvement_exam::{
    Discovered, IMPROVEMENT_MENU_PATH, ImprovementConfirmation, ImprovementExamFetch,
    ImprovementSelection, ImprovementSubmitOutcome, InternalForm, PaymentFlag, PaymentSignal,
    PreparedImprovementExam, ResponseClass, classify_response, discover, payment_signal,
    validate_and_build,
};
use crate::login::{
    CaptchaImageSource, LoginForm, LoginOutcome, LoginRejectionDiagnostic, classify_login_response,
    discover_login_form, page_has_login_form, parse_captcha_refresh_response,
};
use crate::menu::{MenuMap, TabNavigation, discover_row_href, discover_tab_navigation};
use crate::od_apply::{
    OdApplyError, OdApplyForm, OdApplyOutcome, OdFormSchema, OdGateOutcome, OdGateRefusal,
    OdSubmission, OdSubmitGate, OdUnknownReason, classify_od_apply_response,
    discover_od_apply_form,
};
use crate::transport::{HopTimeouts, Transport, TransportErrorKind};
use crate::url::Origin;

/// Most redirect hops followed manually (same-host GET hops only).
const MAX_REDIRECT_HOPS: usize = 5;

/// Whole-hop budget for the login POST and each post-login
/// redirect GET. The dashboard answer is large and slow (observed
/// ~28 s before the old 4 MiB cap discarded it); the ordinary
/// 30 s page-fetch budget leaves no headroom for it. Only the
/// login path gets this — page fetches keep the transport
/// default.
const LOGIN_HOP_TIMEOUT: Duration = Duration::from_secs(90);
/// Connect bound inside the login budget: a connection that
/// cannot be established in this long is dead, however long the
/// answer itself may take.
const LOGIN_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

const LOGIN_TIMEOUTS: HopTimeouts = HopTimeouts {
    connect: LOGIN_CONNECT_TIMEOUT,
    whole: LOGIN_HOP_TIMEOUT,
};

/// How long a fetched login challenge stays submittable. The
/// captcha (and the form's session-scoped hidden fields) are
/// issued for one sitting; a student who fetches the challenge
/// and submits minutes later — app backgrounded, captcha read
/// slowly — would otherwise burn a gated credential attempt on
/// a challenge the ERP may already have rotated or dropped.
/// Past this age [`ErpClient::submit_login`] refuses before the
/// gate, sends nothing, and tells the student to fetch a fresh
/// challenge; it never silently re-fetches and resubmits the
/// typed answer against a captcha they never saw. A successful
/// captcha refresh re-stamps the challenge (the ERP just issued
/// that captcha); a refresh that provably never sent keeps the
/// original stamp, so the age keeps running.
pub const LOGIN_CHALLENGE_TTL_SECS: u64 = 5 * 60;

/// Wall-clock completion time of an attempt that started at
/// `start_unix`, read from the caller's `clock` (this crate is
/// clock-free: time is passed in). The abandon cooldown anchors
/// here, not at attempt start: with a 90 s login budget a slow
/// unknown-outcome attempt would otherwise burn most of its
/// cooldown while still in flight and could be retried almost
/// immediately after failing. Never before the start, whatever
/// the clock does.
fn completion_unix(start_unix: u64, clock: &(dyn Fn() -> u64 + Sync)) -> u64 {
    clock().max(start_unix)
}

/// Why a client operation failed. `Erp` carries the shared
/// taxonomy (`erp_proto::auth::classify`); `Gate` means nothing
/// was sent; `OutcomeUnknown` means a login POST was sent but its
/// result could not be confirmed — the gate already applied the
/// abandon cooldown, and the student should check the ERP rather
/// than retry blindly.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Erp(#[from] ErpError),
    #[error("login attempt refused: {}", gate_refusal_text(.0))]
    Gate(GateRefusal),
    #[error(
        "the login attempt was sent but its outcome is unknown; \
         check the ERP before trying again"
    )]
    OutcomeUnknown,
}

fn gate_refusal_text(refusal: &GateRefusal) -> String {
    match refusal {
        GateRefusal::AttemptInFlight => "an attempt is already in flight".to_string(),
        GateRefusal::UserActionRequired => "login attempts are always user-initiated".to_string(),
        GateRefusal::CoolingDown { until_unix } => format!("cooling down until {until_unix}"),
        GateRefusal::LockedOut { until_unix } => match until_unix {
            Some(until) => format!("account locked until {until}"),
            None => "account locked for an unknown duration".to_string(),
        },
    }
}

/// Transport-level session state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionState {
    /// No identity, no usable jar.
    SignedOut,
    /// Restored jar, validity unknown until the first fetch.
    Unknown,
    /// Authenticated this process; menu map live.
    Active,
    /// Session known dead; caches render stale, nudge to sign in.
    Expired,
}

/// Client configuration. The origin pin is the safety property:
/// only the ERP origin or a loopback mock origin can exist (see
/// [`Origin::parse`]).
#[derive(Debug, Clone)]
pub struct ErpClientConfig {
    pub origin: Origin,
    /// Path the login dance starts from. The root is the interim
    /// default: it serves or redirects to the login page [O —
    /// confirm at capture]; redirects are followed same-host.
    pub login_path: String,
}

impl Default for ErpClientConfig {
    fn default() -> Self {
        Self {
            origin: Origin::erp(),
            login_path: "/".to_string(),
        }
    }
}

impl ErpClientConfig {
    /// Loopback mock configuration for tests.
    pub fn loopback(origin: Origin) -> Self {
        Self {
            origin,
            login_path: "/".to_string(),
        }
    }
}

/// The student's own profile-photo bytes, fetched live through the
/// origin-pinned session (see [`ErpClient::fetch_profile_photo`]).
/// Bytes only — the src they came from is never carried, cached or
/// logged. `Debug` shows the byte count, never the bytes.
pub struct ProfilePhoto {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
}

impl fmt::Debug for ProfilePhoto {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfilePhoto")
            .field("bytes", &self.bytes.len())
            .field("content_type", &self.content_type)
            .finish()
    }
}

/// Magic-byte sniff for the raster formats an ID photo can be. The
/// decoder downstream is the real validator (with its dimension
/// cap); this only keeps an HTML error page or script-bearing SVG
/// from ever reaching avatar storage.
/// The raster format the magic bytes actually are. The returned
/// photo carries this, never the server's claimed type: a JPEG
/// served as `image/png` (or octet-stream) must not be stored
/// under the wrong type.
fn raster_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else {
        None
    }
}

/// A fetched captcha challenge awaiting the student. The image is
/// shown (and, when calibrated, pre-filled via `outcome`); the
/// answer comes back through [`ErpClient::submit_login`]. Image
/// bytes and form internals are redacted from `Debug`.
pub struct LoginChallenge {
    pub id: u64,
    pub captcha_image: Option<Vec<u8>>,
    pub captcha_content_type: Option<String>,
    /// Auto pre-fill decision from `erp_proto::login_flow`:
    /// manual today (solver uncalibrated), pre-fill only when
    /// measured accuracy meets the enable bar. Either way the
    /// student reviews and taps sign-in themselves.
    pub outcome: ChallengeOutcome,
    pub has_captcha: bool,
    pub has_remember_me: bool,
}

impl fmt::Debug for LoginChallenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginChallenge")
            .field("id", &self.id)
            .field(
                "captcha_image_len",
                &self.captcha_image.as_ref().map(Vec::len),
            )
            .field("outcome", &self.outcome)
            .field("has_captcha", &self.has_captcha)
            .field("has_remember_me", &self.has_remember_me)
            .finish()
    }
}

/// What fetching the login page found.
pub enum ChallengeFetch {
    /// A challenge to show the student.
    Challenge(LoginChallenge),
    /// The jar already authenticates (e.g. Remember-Me survived):
    /// menu discovered, state `Active`, no captcha needed.
    AlreadySignedIn,
}

impl fmt::Debug for ChallengeFetch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChallengeFetch::Challenge(challenge) => {
                f.debug_tuple("Challenge").field(challenge).finish()
            }
            ChallengeFetch::AlreadySignedIn => write!(f, "AlreadySignedIn"),
        }
    }
}

/// Credentials for one user-initiated attempt. Borrowed so the
/// password's lifetime stays the caller's; the client copies it
/// only into the POST body buffer, which it zeroes after sending.
/// `Debug` shows lengths only.
pub struct LoginCredentials<'a> {
    pub identifier: &'a str,
    pub password: &'a str,
    /// The student's captcha answer (typed, or the reviewed
    /// auto-fill). Empty when the form presented no captcha.
    pub captcha_answer: &'a str,
    /// Check Remember-Me. Only honoured when the form offers it;
    /// never set silently by the client.
    pub remember_me: bool,
}

impl fmt::Debug for LoginCredentials<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoginCredentials")
            .field("identifier_len", &self.identifier.chars().count())
            .field("password_len", &self.password.chars().count())
            .field("captcha_answer_len", &self.captcha_answer.chars().count())
            .field("remember_me", &self.remember_me)
            .finish()
    }
}

struct PendingChallenge {
    form: LoginForm,
    page_url: String,
    /// Caller's `now_unix` when this challenge was fetched (or
    /// its captcha last successfully refreshed). The crate is
    /// clock-free, so the stamp is the fetch call's reading —
    /// conservative by however long the fetch itself took.
    /// Compared against the submit call's `now_unix` for the
    /// [`LOGIN_CHALLENGE_TTL_SECS`] stale check.
    fetched_at_unix: u64,
}

impl PendingChallenge {
    /// True when the challenge is older than the TTL at
    /// `now_unix`. Exactly TTL old is still submittable ("older
    /// than 5 minutes" refuses); a clock that moved backwards
    /// (`now_unix` before the stamp) reads as age zero, never
    /// as a stale challenge.
    fn is_stale(&self, now_unix: u64) -> bool {
        now_unix.saturating_sub(self.fetched_at_unix) > LOGIN_CHALLENGE_TTL_SECS
    }
}

/// How a captcha-refresh failure relates to the wire. A refresh
/// rotates the server-side captcha, so the previous challenge is
/// only still answerable when the refresh provably never left
/// the device; once it was (or may have been) sent, the old
/// image may no longer match the ERP's captcha and answering it
/// would burn a credential attempt on a stale challenge.
enum CaptchaRefreshFailure {
    /// Provably never sent: the previous challenge stays valid
    /// and is restored as pending.
    NeverSent(ClientError),
    /// Sent, or possibly sent: the previous challenge must be
    /// cleared and the student sent to a fresh fetch. The raw
    /// error is carried un-collapsed — in particular
    /// [`ClientError::OutcomeUnknown`] (hop's sent-unknown /
    /// too-large signal) stays distinct until the restore
    /// decision is made, and only then is mapped to the public
    /// fresh-fetch error (never the login POST's
    /// outcome-unknown, which would imply a credential attempt
    /// may have been counted).
    Sent(ClientError),
}

impl CaptchaRefreshFailure {
    /// Classify a failed [`ErpClient::hop`]. `hop` maps the
    /// transport's never-sent / invalid-request kinds to
    /// `NetworkError` and refuses off-pin URLs with
    /// `ConfigurationError` before sending, so those two are
    /// provably never sent; everything else — above all
    /// `OutcomeUnknown` — is treated as sent.
    fn from_hop_error(error: ClientError) -> Self {
        match error {
            ClientError::Erp(ErpError::NetworkError | ErpError::ConfigurationError(_)) => {
                Self::NeverSent(error)
            }
            other => Self::Sent(other),
        }
    }

    /// A failure after the ERP answered (non-200, non-JSON,
    /// unparseable body): the refresh was sent and may have
    /// rotated the captcha, so the error must force a fresh
    /// fetch rather than an answer to the old image.
    fn sent(detail: String) -> Self {
        Self::Sent(ClientError::Erp(ErpError::ErpServerError(format!(
            "{detail}; fetch a fresh login challenge"
        ))))
    }

    /// The public error for a refresh failure, once the
    /// restore/clear decision has been made from the variant.
    fn into_refresh_error(self) -> ClientError {
        match self {
            Self::NeverSent(error) => error,
            Self::Sent(ClientError::OutcomeUnknown) => ClientError::Erp(ErpError::ErpServerError(
                "captcha refresh outcome is unknown and the previous \
                     captcha may no longer be valid; fetch a fresh login challenge"
                    .to_string(),
            )),
            Self::Sent(error) => error,
        }
    }
}

/// Base64 RSA ciphertexts for one login attempt, ready to
/// substitute into the form's carrier hidden fields. Never
/// logged (`Debug` shows lengths only).
struct EncryptedCredentials {
    username: String,
    password: String,
}

impl fmt::Debug for EncryptedCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EncryptedCredentials")
            .field("username_len", &self.username.len())
            .field("password_len", &self.password.len())
            .finish()
    }
}

/// Encrypt the credentials for a page carrying `window.RSA_*`
/// globals: RSA PKCS#1 v1.5 over `nonce|username` and
/// `nonce|password` (raw values, captured 23 Dec 2026),
/// ciphertext base64-encoded into the carrier hidden fields
/// (see [`crate::login_crypto`]). `Ok(None)` on a page with
/// no RSA globals (plain form POST). Any encryption failure
/// is an error here — pre-permit, nothing sent, no budget
/// consumed — never a plaintext fallback.
fn encrypt_login_credentials(
    form: &LoginForm,
    identifier: &str,
    password: &str,
) -> Result<Option<EncryptedCredentials>, ClientError> {
    match &form.rsa {
        None => Ok(None),
        Some(rsa) => Ok(Some(EncryptedCredentials {
            username: crate::login_crypto::encrypt_login_value(
                &rsa.modulus_b64,
                &rsa.exponent_b64,
                &rsa.nonce,
                identifier,
            )?,
            password: crate::login_crypto::encrypt_login_value(
                &rsa.modulus_b64,
                &rsa.exponent_b64,
                &rsa.nonce,
                password,
            )?,
        })),
    }
}

struct PendingOdForm {
    form_id: u64,
    form: OdApplyForm,
}

/// The ERP client over one transport. Not `Clone`: a cloned
/// client would share the attempt gate's identity and could fan
/// one user action into parallel credential submissions (the same
/// reason `AttemptGate` is not `Clone`).
pub struct ErpClient<T: Transport> {
    transport: T,
    config: ErpClientConfig,
    jar: CookieJar,
    login_flow: LoginFlow,
    state: SessionState,
    menu: MenuMap,
    /// Landing/dashboard URL for this session (in-memory only).
    landing_url: Option<String>,
    pending: Option<PendingChallenge>,
    next_challenge_id: u64,
    /// Sanitised diagnostic of the last rejected/drift login
    /// outcome, for the host to log (`diagnostic.slug()`).
    /// Category + marker/menu counts only; cleared on success
    /// and local sign-out.
    last_login_rejection: Option<LoginRejectionDiagnostic>,
    /// The one Improvement Exam Registration form this session
    /// fetched, plus its prepared confirmation when present.
    /// Re-fetching replaces it and invalidates any token;
    /// submitting consumes it before the POST is sent.
    pending_improvement: Option<PendingImprovement>,
    next_improvement_id: u64,
    /// One-confirmation-one-POST gate for OD Apply. Survives
    /// sign-out like the login gate: an unknown OD outcome must
    /// not become submittable again by signing out and back in.
    od_gate: OdSubmitGate,
    pending_od: Option<PendingOdForm>,
    next_od_form_id: u64,
}

/// A fetched improvement form awaiting prepare/submit. The
/// prepared POST pairs are built at prepare time (validated
/// against the served options) so submit sends exactly what the
/// summary showed.
struct PendingImprovement {
    form: InternalForm,
    prepared: Option<PreparedPairs>,
}

struct PreparedPairs {
    id: u64,
    digest: u64,
    pairs: Vec<(String, String)>,
}

impl<T: Transport> fmt::Debug for ErpClient<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErpClient")
            .field("origin", &self.config.origin.base())
            .field("state", &self.state)
            .field("jar", &self.jar)
            .field("menu_labels", &self.menu.len())
            .field("challenge_pending", &self.pending.is_some())
            .field(
                "last_login_rejection",
                &self.last_login_rejection.map(|d| d.slug()),
            )
            .finish_non_exhaustive()
    }
}

impl<T: Transport> ErpClient<T> {
    /// Fresh client, signed out, fresh gate.
    pub fn new(transport: T, config: ErpClientConfig) -> Self {
        let jar = CookieJar::new(config.origin.host());
        Self {
            transport,
            config,
            jar,
            login_flow: LoginFlow::new(),
            state: SessionState::SignedOut,
            menu: MenuMap::default(),
            landing_url: None,
            pending: None,
            next_challenge_id: 1,
            last_login_rejection: None,
            pending_improvement: None,
            next_improvement_id: 1,
            od_gate: OdSubmitGate::new(),
            pending_od: None,
            next_od_form_id: 1,
        }
    }

    /// Restore around a persisted gate + unsealed jar (host owns
    /// sealing). State starts `Unknown` when the jar is non-empty:
    /// the first fetch decides Active vs Expired; boot sends
    /// nothing.
    pub fn restore(
        transport: T,
        config: ErpClientConfig,
        login_flow: LoginFlow,
        jar: CookieJar,
    ) -> Self {
        // A jar pinned to another host can never serve or store a
        // cookie for this origin; starting `Unknown` on it would
        // claim a restorable session that cannot exist. Drop it
        // for an empty jar on the pin (as `CookieJar::import`
        // refuses a host mismatch whole).
        let jar = if jar.host().eq_ignore_ascii_case(config.origin.host()) {
            jar
        } else {
            CookieJar::new(config.origin.host())
        };
        let state = if jar.is_empty() {
            SessionState::SignedOut
        } else {
            SessionState::Unknown
        };
        Self {
            transport,
            config,
            jar,
            login_flow,
            state,
            menu: MenuMap::default(),
            landing_url: None,
            pending: None,
            next_challenge_id: 1,
            last_login_rejection: None,
            pending_improvement: None,
            next_improvement_id: 1,
            od_gate: OdSubmitGate::new(),
            pending_od: None,
            next_od_form_id: 1,
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn menu(&self) -> &MenuMap {
        &self.menu
    }

    /// The session's landing/dashboard URL, once a signed-in page
    /// has been adopted (login, menu refresh). In-memory only: the
    /// path is session-encrypted, so it is never persisted or
    /// logged. The in-app WebView starts here; `None` until ERP
    /// has confirmed the session this process.
    pub fn landing_url(&self) -> Option<&str> {
        self.landing_url.as_deref()
    }

    /// Adopt session cookies the host store holds for this origin
    /// (restored after a restart, or rotated inside the in-app
    /// WebView, whose jar the host owns) as `Set-Cookie` lines.
    /// The jar re-validates every line against the host pin, so a
    /// foreign-domain cookie can never enter through here. This
    /// claims nothing about validity: a signed-out client with
    /// adopted cookies is only `Unknown` until a fetch
    /// ([`Self::refresh_menu`]) proves ERP still accepts them.
    pub fn adopt_host_cookies(&mut self, set_cookies: &[String], now_unix: u64) {
        if set_cookies.is_empty() {
            return;
        }
        self.jar
            .store_from_response(self.config.origin.host(), "/", set_cookies, now_unix);
        if self.state == SessionState::SignedOut && !self.jar.is_empty() {
            self.state = SessionState::Unknown;
        }
    }

    pub fn jar(&self) -> &CookieJar {
        &self.jar
    }

    pub fn jar_mut(&mut self) -> &mut CookieJar {
        &mut self.jar
    }

    /// The login flow (gate) for the host to persist. Persisting
    /// the gate is what stops process death resetting the
    /// credential budget/cooldown.
    pub fn login_flow(&self) -> &LoginFlow {
        &self.login_flow
    }

    pub fn login_flow_mut(&mut self) -> &mut LoginFlow {
        &mut self.login_flow
    }

    /// Sanitised diagnostic of the last rejected/drift login
    /// attempt, for the host to log: `diagnostic.slug()` is
    /// `login_reject=<category> markers=<n> menu=<n>` and
    /// carries no ERP text, URL or credential material. This
    /// crate has no log sink of its own (no `tracing`/`log`
    /// dependency, printing is denied), so the slug is kept
    /// here for the host's logger instead of being dropped.
    /// `None` before any rejection, and cleared on a
    /// successful sign-in and on local sign-out.
    pub fn last_login_rejection_diagnostic(&self) -> Option<LoginRejectionDiagnostic> {
        self.last_login_rejection
    }

    /// Local sign-out: jar, menu, landing and pending challenge
    /// dropped. The attempt gate deliberately survives — sign-out
    /// must not become a budget-reset button (PHASE-F §3.2.6).
    /// No ERP logout request is guessed; if capture verifies a
    /// logout endpoint it becomes a best-effort step before this.
    pub fn sign_out_local(&mut self) {
        self.jar.clear();
        self.menu = MenuMap::default();
        self.landing_url = None;
        self.pending = None;
        self.pending_improvement = None;
        // The fetched OD form dies with the session (its hidden
        // tokens are session-scoped); the OD gate deliberately
        // survives, like the login gate's budget.
        self.pending_od = None;
        self.last_login_rejection = None;
        self.state = SessionState::SignedOut;
        self.login_flow.reset_for_new_login();
    }

    // ---- transport plumbing -------------------------------------

    /// One hop: pin check, cookie header in, `Set-Cookie` into the
    /// jar, caps verified. Redirects are NOT followed here.
    async fn hop(
        &mut self,
        request: Request,
        body_limit: usize,
        now_unix: u64,
    ) -> Result<Response, ClientError> {
        self.hop_with_timeouts(request, body_limit, now_unix, None)
            .await
    }

    /// [`Self::hop`] under an explicit per-hop time budget
    /// (`None` = the transport's default). The login POST and its
    /// redirect GETs pass [`LOGIN_TIMEOUTS`]; nothing else does.
    async fn hop_with_timeouts(
        &mut self,
        mut request: Request,
        body_limit: usize,
        now_unix: u64,
        timeouts: Option<HopTimeouts>,
    ) -> Result<Response, ClientError> {
        let origin = &self.config.origin;
        // The URL must already be absolute and on-pin; resolve()
        // against the origin root proves both.
        let pinned = origin
            .resolve(&origin.url_for_path("/"), &request.url)
            .ok_or_else(|| {
                ClientError::Erp(ErpError::ConfigurationError(
                    "request URL is off the ERP origin; refused before sending".to_string(),
                ))
            })?;
        request.url = pinned;
        // A request builder must not smuggle its own Cookie (a
        // second, stale session beside the jar's), Host or
        // Content-Length past the pin: the jar's cookie is the
        // only one, and framing headers are the transport's.
        request.headers.retain(|(name, _)| {
            !matches!(
                name.to_ascii_lowercase().as_str(),
                "cookie" | "host" | "content-length" | "transfer-encoding"
            )
        });
        let path = origin.path_of(&request.url);
        if let Some(cookie) =
            self.jar
                .cookie_header(origin.scheme(), origin.host(), &path, now_unix)
        {
            request.headers.push(("Cookie".to_string(), cookie));
        }
        let sent = match timeouts {
            Some(timeouts) => {
                self.transport
                    .send_with_timeouts(request, body_limit, timeouts)
                    .await
            }
            None => self.transport.send(request, body_limit).await,
        };
        let mut response = sent.map_err(|error| match error.kind {
            TransportErrorKind::NeverSent | TransportErrorKind::InvalidRequest => {
                ClientError::Erp(ErpError::NetworkError)
            }
            TransportErrorKind::SentUnknown | TransportErrorKind::TooLarge => {
                ClientError::OutcomeUnknown
            }
        })?;
        // Header caps are non-fatal: oversized/invalid nonessential
        // headers are dropped, never allowed to turn an answered
        // hop — above all a successful login POST or its redirect
        // GET — into outcome-unknown. Essential headers survive
        // wherever they sit in the block (`Location` and
        // `Content-Type`, `Location` up to its larger bound), as do
        // valid `Set-Cookie` values up to theirs; status and body
        // are untouched, so classification proceeds on them exactly
        // as if the junk had never been sent.
        response.drop_oversized_nonessential_headers();
        // Store `Set-Cookie` BEFORE the body-cap verdict: an
        // over-cap body (the post-login dashboard past the old
        // 4 MiB cap) must not take the session cookies down with
        // it — the ERP did answer and may have counted the
        // attempt, and the jar is what lets a later fetch prove
        // the session. The jar re-validates every line (host pin,
        // name/value syntax, length), so a dropped-header response
        // cannot smuggle a cookie past it; sanitizing above has
        // already bounded the list a flooding transport can make
        // the jar scan.
        self.jar
            .store_from_response(origin.host(), &path, &response.set_cookies, now_unix);
        if response.body.len() > body_limit {
            // A transport that did not enforce the streaming body
            // cap: the answer is unusable, the attempt (if any)
            // counted. Only the body is fatal here — headers were
            // sanitized above.
            return Err(ClientError::OutcomeUnknown);
        }
        Ok(response)
    }

    /// GET with manual same-host redirect following (cookies
    /// collected per hop). Returns the final response + its URL.
    /// An off-pin `Location` is drift, never followed.
    async fn get_following(
        &mut self,
        url: &str,
        now_unix: u64,
    ) -> Result<(Response, String), ClientError> {
        self.get_following_capped(url, MAX_RESPONSE_BODY_BYTES, now_unix)
            .await
    }

    async fn get_following_capped(
        &mut self,
        url: &str,
        body_limit: usize,
        now_unix: u64,
    ) -> Result<(Response, String), ClientError> {
        let mut current = url.to_string();
        for _ in 0..=MAX_REDIRECT_HOPS {
            let response = self
                .hop(Request::get(current.clone()), body_limit, now_unix)
                .await
                .map_err(|error| match error {
                    // A GET submitted nothing: its failure is a
                    // network failure, never the login POST's
                    // outcome-unknown.
                    ClientError::OutcomeUnknown => ClientError::Erp(ErpError::NetworkError),
                    other => other,
                })?;
            // Only redirect statuses follow: a 304/300 carrying a
            // stray Location is the answer, not a hop.
            if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                return Ok((response, current));
            }
            let Some(location) = response.header("location").map(str::to_string) else {
                return Ok((response, current));
            };
            current = self
                .config
                .origin
                .resolve(&current, &location)
                .ok_or_else(|| {
                    ClientError::Erp(ErpError::layout(
                        "session",
                        "redirect leaves the ERP origin; not followed",
                    ))
                })?;
        }
        Err(ClientError::Erp(ErpError::layout(
            "session",
            "too many redirects",
        )))
    }

    fn body_text(response: &Response, page: &str) -> Result<String, ClientError> {
        response
            .body_text()
            .ok_or_else(|| ClientError::Erp(ErpError::layout(page, "response over size cap")))
    }

    /// Expiry signal on a fetched page: 401/403, or a bounce back
    /// to the login form. On expiry the menu map dies with the
    /// session; the jar is kept (F-D4 interim).
    /// Session known dead: menu and every pending write form die
    /// with it. A fetched OD/improvement form carries session-
    /// scoped hidden tokens; leaving one submittable after expiry
    /// would POST a dead session's form. The jar is kept
    /// (Remember-Me may revive it — F-D4 interim).
    fn expire_session(&mut self) {
        self.state = SessionState::Expired;
        self.menu = MenuMap::default();
        self.landing_url = None;
        self.pending_improvement = None;
        self.pending_od = None;
    }

    fn check_expiry(&mut self, status: u16, html: &str) -> Result<(), ClientError> {
        if status == 401 || status == 403 || page_has_login_form(html) {
            self.expire_session();
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        Ok(())
    }

    fn adopt_signed_in_page(&mut self, html: &str, page_url: &str) {
        let menu = MenuMap::discover(html, page_url, &self.config.origin);
        // A partial menu (one known item, tab anchors, course
        // codes) must not shrink a fuller map already held:
        // refresh answers a missing label, it does not create
        // new ones. With no map held, even a partial one is
        // adopted — it may carry the label being resolved.
        if menu.menu_item_label_count() >= 2 || (self.menu.is_empty() && !menu.is_empty()) {
            self.menu = menu;
        }
        self.landing_url = Some(page_url.to_string());
        self.state = SessionState::Active;
    }

    /// Refresh the menu map from a fetched page *only* when the
    /// page actually carries the menu (at least two known menu
    /// items). Raw anchor count is not the signal: a tab page's
    /// course-code row links would otherwise replace the real
    /// menu with course codes and kill every later label
    /// resolution in the sitting. Returns whether it refreshed.
    fn refresh_menu_if_carried(&mut self, html: &str, page_url: &str) -> bool {
        let discovered = MenuMap::discover(html, page_url, &self.config.origin);
        if discovered.menu_item_label_count() >= 2 {
            self.menu = discovered;
            true
        } else {
            false
        }
    }

    // ---- login dance --------------------------------------------

    /// Fetch the login page (+ captcha image) and present a
    /// challenge. Not a credential attempt: no budget consumed.
    /// Runs the solver first via `login_flow` (manual fallback
    /// always; uncalibrated solver declines today). When the jar
    /// already authenticates, returns `AlreadySignedIn` instead.
    pub async fn fetch_login_challenge(
        &mut self,
        solver: &dyn CaptchaSolver,
        now_unix: u64,
    ) -> Result<ChallengeFetch, ClientError> {
        // A fresh fetch kills the old challenge: if this fetch
        // fails, the stale form must not stay submittable.
        self.pending = None;
        let start = self.config.origin.url_for_path(&self.config.login_path);
        let (response, page_url) = self.get_following(&start, now_unix).await?;
        // Only a 200 HTML page is a login page (or an
        // already-signed-in dashboard). Every other answer —
        // 403/404/429, a 5xx, a redirect with nowhere to go, or a
        // 200 whose declared type is not HTML (a JSON/plain-text
        // error body) — means the ERP is unavailable, not that
        // its layout changed: parsing it would misreport an
        // outage/block as drift and could even adopt a
        // signed-in state from an error page. `ErpServerError`
        // is the existing taxonomy for this (the core maps it to
        // its unavailable error); the status rides along so the
        // student/support can tell a block from an outage. A
        // missing Content-Type proves nothing either way, so it
        // still parses — only a declared non-HTML type refuses.
        let declared_non_html = response.header("content-type").is_some_and(|value| {
            let media_type = value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            !matches!(media_type.as_str(), "text/html" | "application/xhtml+xml")
        });
        if response.status != 200 {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} for the login page",
                response.status
            ))));
        }
        if declared_non_html {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} with a non-HTML response for the login page",
                response.status
            ))));
        }
        let html = Self::body_text(&response, "login")?;
        if !page_has_login_form(&html)
            && MenuMap::page_looks_signed_in(&html, &page_url, &self.config.origin)
        {
            self.adopt_signed_in_page(&html, &page_url);
            self.pending = None;
            return Ok(ChallengeFetch::AlreadySignedIn);
        }
        let form = discover_login_form(&html, &page_url, &self.config.origin)?;
        let pending = PendingChallenge {
            form,
            page_url,
            fetched_at_unix: now_unix,
        };
        self.present_challenge(pending, solver, now_unix, false)
            .await
            .map(ChallengeFetch::Challenge)
    }

    /// Fetch with the shipped (uncalibrated, manual-fallback)
    /// solver. Convenience for hosts that do not inject one.
    pub async fn fetch_login_challenge_default_solver(
        &mut self,
        now_unix: u64,
    ) -> Result<ChallengeFetch, ClientError> {
        let solver = TemplateCaptchaSolver::uncalibrated();
        self.fetch_login_challenge(&solver, now_unix).await
    }

    /// Present `pending` as the pending challenge, fetching its
    /// URL captcha image first when it has one. `is_refresh`
    /// marks the captcha-refresh path: there, a failed image
    /// fetch restores the previous challenge only when the
    /// fetch provably never sent (see [`CaptchaRefreshFailure`]);
    /// a sent failure clears it and forces a fresh fetch. On a
    /// fresh fetch there is no previous challenge to restore.
    /// A presented challenge is stamped `now_unix` (fresh fetch
    /// and successful refresh alike — the ERP just issued that
    /// captcha); a never-sent refresh restores the challenge
    /// with its original stamp, so its TTL age keeps running.
    async fn present_challenge(
        &mut self,
        mut pending: PendingChallenge,
        solver: &dyn CaptchaSolver,
        now_unix: u64,
        is_refresh: bool,
    ) -> Result<LoginChallenge, ClientError> {
        let (captcha_image, captcha_content_type) = match &pending.form.captcha_image {
            // Inline captcha: bytes were decoded and validated
            // at discovery; presenting them fetches nothing.
            Some(CaptchaImageSource::Inline {
                bytes,
                content_type,
            }) => (Some(bytes.clone()), Some(content_type.to_string())),
            Some(CaptchaImageSource::Url(url)) => {
                let response = match self
                    .hop(Request::get(url.clone()), MAX_CAPTCHA_IMAGE_BYTES, now_unix)
                    .await
                {
                    Ok(response) => response,
                    Err(error) => {
                        return Err(match CaptchaRefreshFailure::from_hop_error(error) {
                            CaptchaRefreshFailure::NeverSent(error) => {
                                if is_refresh {
                                    // Provably never sent: the old
                                    // captcha still matches the ERP,
                                    // so the challenge the student
                                    // was answering stays pending,
                                    // original fetch stamp included.
                                    self.pending = Some(pending);
                                }
                                error
                            }
                            failure @ CaptchaRefreshFailure::Sent(_) => {
                                if is_refresh {
                                    // Sent (or possibly sent): the
                                    // image fetch may have rotated
                                    // the server-side captcha. The
                                    // old challenge is not restored
                                    // (`pending` was taken by the
                                    // caller); force a fresh fetch.
                                    self.pending = None;
                                    failure.into_refresh_error()
                                } else {
                                    // A fresh fetch submitted
                                    // nothing credential-bearing:
                                    // its failure is a network
                                    // failure, never the login
                                    // POST's outcome-unknown.
                                    match failure {
                                        CaptchaRefreshFailure::Sent(
                                            ClientError::OutcomeUnknown,
                                        ) => ClientError::Erp(ErpError::NetworkError),
                                        CaptchaRefreshFailure::Sent(error) => error,
                                        CaptchaRefreshFailure::NeverSent(error) => error,
                                    }
                                }
                            }
                        });
                    }
                };
                if response.status != 200 {
                    // The ERP answered, so the fetch was sent and
                    // may have rotated the captcha: on refresh the
                    // old challenge is cleared, not restored.
                    if is_refresh {
                        self.pending = None;
                        return Err(CaptchaRefreshFailure::sent(format!(
                            "captcha image fetch answered HTTP {}",
                            response.status
                        ))
                        .into_refresh_error());
                    }
                    return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                        "captcha image fetch answered HTTP {}",
                        response.status
                    ))));
                }
                let content_type = response.header("content-type").map(str::to_string);
                (Some(response.body), content_type)
            }
            None => (None, None),
        };
        let id = self.next_challenge_id;
        self.next_challenge_id = self.next_challenge_id.wrapping_add(1).max(1);
        let outcome = match &captcha_image {
            Some(bytes) => {
                let image = CaptchaImage {
                    encoded: bytes,
                    gray: None,
                    width: 0,
                    height: 0,
                };
                self.login_flow.on_captcha_challenge(id, solver, &image)
            }
            None => ChallengeOutcome::ManualRequired {
                reason: erp_proto::login_flow::ManualReason::Unsupported,
            },
        };
        let challenge = LoginChallenge {
            id,
            has_captcha: pending.form.captcha_field.is_some(),
            has_remember_me: pending.form.remember_field.is_some(),
            captcha_image,
            captcha_content_type,
            outcome,
        };
        pending.fetched_at_unix = now_unix;
        self.pending = Some(pending);
        Ok(challenge)
    }

    /// Refresh just the captcha image for the pending challenge
    /// (student tapped refresh). New challenge id, solver runs
    /// once on the new image. The form and its hidden fields
    /// (including `hdnSystemCaptcha`, preserved verbatim) are
    /// kept; a full [`Self::fetch_login_challenge`] is the
    /// heavier reset.
    ///
    /// A URL captcha is re-fetched. An inline captcha has no
    /// URL: refresh calls the page's `GetLoginCaptcha`
    /// PageMethod exactly as the page's own `renderCaptcha()`
    /// does (captured 23 Dec 2026) — POST
    /// `default.aspx/GetLoginCaptcha` resolved against the
    /// login page URL, `Content-Type: application/json;
    /// charset=utf-8`, empty body, session cookie from the
    /// jar — and strictly parses the JSON `.d` data URI. The
    /// login page is NOT re-GET.
    ///
    /// A refresh rotates the server-side captcha, so the
    /// previous challenge is restored only when the refresh
    /// provably never sent (never-sent transport failure, or a
    /// pre-send refusal): then the old image still matches and
    /// the student can answer it or refresh again. If the
    /// refresh was sent or may have been sent — sent-unknown
    /// transport failure, a non-200/non-JSON answer, or an
    /// unparseable body — the old challenge is cleared and the
    /// error forces a fresh [`Self::fetch_login_challenge`],
    /// rather than letting the student burn a credential
    /// attempt answering a possibly stale captcha. Either way
    /// no credential budget is spent: the gate is never touched
    /// on a refresh failure. A successful refresh re-stamps
    /// the challenge for [`LOGIN_CHALLENGE_TTL_SECS`]; a
    /// never-sent one keeps the original stamp.
    pub async fn refresh_captcha_image(
        &mut self,
        solver: &dyn CaptchaSolver,
        now_unix: u64,
    ) -> Result<LoginChallenge, ClientError> {
        let pending = self.pending.take().ok_or_else(|| {
            ClientError::Erp(ErpError::InvalidArgument(
                "no login challenge to refresh".to_string(),
            ))
        })?;
        match &pending.form.captcha_image {
            None => {
                self.pending = Some(pending);
                Err(ClientError::Erp(ErpError::InvalidArgument(
                    "this login presents no captcha image".to_string(),
                )))
            }
            Some(CaptchaImageSource::Url(_)) => {
                self.present_challenge(pending, solver, now_unix, true)
                    .await
            }
            Some(CaptchaImageSource::Inline { .. }) => {
                match self
                    .fetch_refreshed_inline_captcha(&pending, now_unix)
                    .await
                {
                    Ok(image) => {
                        let mut pending = pending;
                        pending.form.captcha_image = Some(image);
                        self.present_challenge(pending, solver, now_unix, true)
                            .await
                    }
                    Err(CaptchaRefreshFailure::NeverSent(error)) => {
                        // Provably never sent: the old image
                        // still matches the ERP's captcha, so
                        // keep the challenge answerable.
                        self.pending = Some(pending);
                        Err(error)
                    }
                    Err(failure @ CaptchaRefreshFailure::Sent(_)) => {
                        // Sent or possibly sent: the refresh may
                        // have rotated the server-side captcha,
                        // so the old challenge is cleared (not
                        // restored) and the error forces a fresh
                        // fetch. No budget was spent.
                        self.pending = None;
                        Err(failure.into_refresh_error())
                    }
                }
            }
        }
    }

    /// The `GetLoginCaptcha` PageMethod call for an inline
    /// captcha refresh. Sends no credentials and consumes no
    /// attempt budget. Failures carry the sent/never-sent
    /// distinction ([`CaptchaRefreshFailure`]) so the caller
    /// restores the old challenge only when the refresh
    /// provably never sent.
    async fn fetch_refreshed_inline_captcha(
        &mut self,
        pending: &PendingChallenge,
        now_unix: u64,
    ) -> Result<CaptchaImageSource, CaptchaRefreshFailure> {
        let url = self
            .config
            .origin
            .resolve(&pending.page_url, "default.aspx/GetLoginCaptcha")
            .ok_or_else(|| {
                // Refused before any request was built or sent.
                CaptchaRefreshFailure::NeverSent(ClientError::Erp(ErpError::layout(
                    "login",
                    "captcha refresh endpoint is off the ERP origin",
                )))
            })?;
        let request = Request {
            method: Method::Post,
            url,
            headers: vec![
                (
                    "Content-Type".to_string(),
                    "application/json; charset=utf-8".to_string(),
                ),
                ("Accept".to_string(), "application/json".to_string()),
                ("Referer".to_string(), pending.page_url.clone()),
            ],
            body: Vec::new(),
            // A refresh POST rotates the server-side captcha;
            // never let a transport replay it silently.
            retry: false,
        };
        // The JSON wrapper around a base64 image at the decoded
        // cap: 4/3 of the cap plus the `{"d":"…"}` framing.
        let body_limit = MAX_CAPTCHA_IMAGE_BYTES / 3 * 4 + 1024;
        // Keep hop's OutcomeUnknown (sent-unknown / too-large)
        // distinct from its never-sent NetworkError until the
        // caller has decided restore-vs-clear; collapsing it to
        // a network failure here would restore a possibly stale
        // challenge. Nothing credential-bearing was submitted,
        // so the public error is still never the login POST's
        // outcome-unknown (see `into_refresh_error`).
        let response = self
            .hop(request, body_limit, now_unix)
            .await
            .map_err(CaptchaRefreshFailure::from_hop_error)?;
        if response.status != 200 {
            // The ERP answered: the refresh was sent and may
            // have rotated the captcha.
            return Err(CaptchaRefreshFailure::sent(format!(
                "captcha refresh answered HTTP {}",
                response.status
            )));
        }
        if let Some(content_type) = response.header("content-type") {
            let media_type = content_type
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if media_type != "application/json" {
                return Err(CaptchaRefreshFailure::sent(format!(
                    "captcha refresh answered HTTP {} with a non-JSON response",
                    response.status
                )));
            }
        }
        // A 200 whose body does not parse was still sent and
        // may have rotated the captcha: same clear-and-refetch.
        parse_captcha_refresh_response(&response.body).map_err(|error| {
            CaptchaRefreshFailure::sent(format!(
                "captcha refresh response could not be used: {error}"
            ))
        })
    }

    /// Submit the one gated login attempt. `user_initiated` must
    /// be true (the student's tap); the gate refuses otherwise and
    /// nothing is sent. Exactly one POST per permit; the outcome
    /// is recorded on the gate exactly once. A challenge older
    /// than [`LOGIN_CHALLENGE_TTL_SECS`] at submit is refused
    /// before the gate — nothing sent, no budget spent, the
    /// stale challenge dropped — and the error tells the
    /// student to fetch a fresh challenge; the typed answer is
    /// never silently resubmitted against a new captcha.
    pub async fn submit_login(
        &mut self,
        credentials: &LoginCredentials<'_>,
        user_initiated: bool,
        now_unix: u64,
    ) -> Result<(), ClientError> {
        self.submit_login_with_clock(credentials, user_initiated, now_unix, &|| now_unix)
            .await
    }

    /// [`Self::submit_login`] with a live clock: `now_unix` is the
    /// attempt-start reading (gate decision, cookie timestamps),
    /// and `clock` is read again when the attempt completes so
    /// the abandon cooldown anchors at completion, not at start
    /// (see `completion_unix`). Production callers pass their
    /// real clock; tests pass a fixed one via [`Self::submit_login`].
    pub async fn submit_login_with_clock(
        &mut self,
        credentials: &LoginCredentials<'_>,
        user_initiated: bool,
        now_unix: u64,
        clock: &(dyn Fn() -> u64 + Sync),
    ) -> Result<(), ClientError> {
        let pending = self.pending.take().ok_or_else(|| {
            ClientError::Erp(ErpError::InvalidArgument(
                "no login challenge; fetch one before submitting".to_string(),
            ))
        })?;
        // Stale-challenge TTL, checked before credentials, RSA
        // and the gate: submitting a challenge fetched more
        // than LOGIN_CHALLENGE_TTL_SECS ago would burn a gated
        // attempt on a captcha/form the ERP may have rotated.
        // The challenge is dropped (not restored), nothing is
        // sent, no permit is consumed, and the error is the
        // honest retry path — fetch a fresh challenge and
        // answer the captcha actually shown. Never a silent
        // re-fetch-and-resubmit of the typed answer.
        if pending.is_stale(now_unix) {
            return Err(ClientError::Erp(ErpError::InvalidArgument(
                "login challenge expired; fetch a fresh login challenge before submitting"
                    .to_string(),
            )));
        }
        let identifier = normalise_identifier(credentials.identifier);
        if identifier.is_empty() || credentials.password.is_empty() {
            self.pending = Some(pending);
            return Err(ClientError::Erp(ErpError::InvalidArgument(
                "identifier and password are required".to_string(),
            )));
        }
        if pending.form.captcha_field.is_some() && credentials.captcha_answer.trim().is_empty() {
            self.pending = Some(pending);
            return Err(ClientError::Erp(ErpError::CaptchaRequired));
        }
        // RSA encryption (when the page carries `window.RSA_*`
        // globals) happens before the gate: an encryption
        // failure aborts pre-permit, sends nothing, consumes no
        // budget, and never falls back to a plaintext password.
        let encrypted =
            match encrypt_login_credentials(&pending.form, &identifier, credentials.password) {
                Ok(encrypted) => encrypted,
                Err(error) => {
                    self.pending = Some(pending);
                    return Err(error);
                }
            };
        // The gate decides before anything is sent. A refusal
        // keeps the challenge so the student can submit after the
        // cooldown (or refresh it); nothing was consumed.
        let permit =
            match self
                .login_flow
                .submit(user_initiated, now_unix, credentials.captcha_answer)
            {
                Ok(permit) => permit,
                Err(refusal) => {
                    self.pending = Some(pending);
                    return Err(ClientError::Gate(refusal));
                }
            };
        self.send_login_post(
            pending,
            &identifier,
            credentials,
            encrypted,
            permit,
            now_unix,
            clock,
        )
        .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "one permit's whole context travels together; a struct would only rename the same fields"
    )]
    async fn send_login_post(
        &mut self,
        pending: PendingChallenge,
        identifier: &str,
        credentials: &LoginCredentials<'_>,
        encrypted: Option<EncryptedCredentials>,
        permit: AttemptPermit,
        now_unix: u64,
        clock: &(dyn Fn() -> u64 + Sync),
    ) -> Result<(), ClientError> {
        let form = &pending.form;
        // No plaintext fallback, belt and braces: an RSA page
        // without ciphertexts never reaches the wire. Nothing
        // was sent, so this is a network-class failure for the
        // gate, not a consumed attempt.
        if form.rsa.is_some() && encrypted.is_none() {
            self.login_flow
                .record_failure(permit, FailureKind::Network, None, now_unix);
            return Err(ClientError::Erp(ErpError::ConfigurationError(
                "login page requires RSA-encrypted credentials; refusing to submit plaintext"
                    .to_string(),
            )));
        }
        // The captcha answer posts as the browser would leave
        // it: trimmed, and uppercased when the input carries
        // the uppercase handler (the real `txtcaptcha` does).
        let captcha_answer = if form.captcha_uppercase {
            credentials.captcha_answer.trim().to_ascii_uppercase()
        } else {
            credentials.captcha_answer.trim().to_string()
        };
        let mut pairs: Vec<(&str, &str)> = Vec::new();
        let mut event_argument_cleared = false;
        for (name, value) in &form.hidden_fields {
            // In-place substitutions, each exactly once: the
            // postback target the sign-in anchor's script
            // would set (discovery guarantees its count), the
            // `__EVENTARGUMENT` that same
            // `__doPostBack('btnLogin','')` clears — first
            // occurrence only, never invented when absent —
            // and the RSA ciphertexts in their carrier fields.
            // Every other hidden field — `hdnSystemCaptcha`
            // included — posts verbatim as served.
            let value = if name == "__EVENTTARGET" {
                form.event_target.as_deref().unwrap_or(value)
            } else if name == "__EVENTARGUMENT"
                && form.event_target.is_some()
                && !event_argument_cleared
            {
                event_argument_cleared = true;
                ""
            } else if let (Some(rsa), Some(encrypted)) = (&form.rsa, &encrypted) {
                if name == &rsa.username_ciphertext_field {
                    encrypted.username.as_str()
                } else if name == &rsa.password_ciphertext_field {
                    encrypted.password.as_str()
                } else {
                    value
                }
            } else {
                value
            };
            pairs.push((name, value));
        }
        // The identifier posts in plaintext (the browser keeps
        // `txt_username` filled); the password field posts
        // empty when RSA ciphertexts carry it, exactly as
        // `encryptData()` clears `txt_password`.
        pairs.push((&form.identifier_field, identifier));
        pairs.push((
            &form.password_field,
            if encrypted.is_some() {
                ""
            } else {
                credentials.password
            },
        ));
        if let Some(captcha_field) = &form.captcha_field {
            pairs.push((captcha_field, captcha_answer.as_str()));
        }
        // The forgot-password modal's text fields ride along
        // empty, exactly as a browser posts every successful
        // control in the form (discovery modelled them as
        // `empty_fields`: `txtName` / `txt_emailid` /
        // `txt_captcha` as captured). The modal's Reset/Cancel
        // submits are never the login action and stay out.
        for name in &form.empty_fields {
            pairs.push((name, ""));
        }
        if credentials.remember_me
            && let Some(remember_field) = &form.remember_field
        {
            pairs.push((remember_field, "on"));
        }
        if let Some((name, value)) = &form.submit_field {
            pairs.push((name, value));
        }
        let mut request =
            Request::form(form.action.clone(), &pairs).header("Referer", pending.page_url.clone());
        debug_assert_eq!(request.method, Method::Post);
        debug_assert!(!request.retry, "login POST is never retryable");

        // The one POST, under the login budget. hop() maps
        // never-sent to NetworkError and sent-unknown to
        // OutcomeUnknown; record accordingly. The abandon
        // cooldown anchors at completion via `clock` (see
        // `completion_unix`), not at attempt start.
        let post_result = self
            .hop_with_timeouts(
                request.clone(),
                MAX_RESPONSE_BODY_BYTES,
                now_unix,
                Some(LOGIN_TIMEOUTS),
            )
            .await;
        // Zero the body copy we still hold (it carries the
        // password); the transport owned its copy for the send.
        request.body.fill(0);
        let response = match post_result {
            Ok(response) => response,
            Err(ClientError::Erp(ErpError::NetworkError)) => {
                // Never sent: no budget consumed.
                self.login_flow
                    .record_failure(permit, FailureKind::Network, None, now_unix);
                return Err(ClientError::Erp(ErpError::NetworkError));
            }
            Err(ClientError::Erp(error @ ErpError::ConfigurationError(_))) => {
                // hop() refused before sending (off-pin action):
                // nothing reached the ERP, so this is a network
                // failure for the gate, not an abandoned attempt
                // burning the cooldown.
                self.login_flow
                    .record_failure(permit, FailureKind::Network, None, now_unix);
                return Err(ClientError::Erp(error));
            }
            Err(other) => {
                // Sent, outcome unknown (or unusable answer): the
                // ERP may have counted it — abandon cooldown,
                // anchored at completion.
                self.login_flow
                    .abandon(permit, completion_unix(now_unix, clock));
                return Err(other);
            }
        };

        // Follow the post-login redirect chain manually, same-host
        // GET hops, cookies per hop. A hop failure here leaves the
        // attempt's outcome unconfirmed: abandon, don't guess.
        let (final_response, final_url) = if (300..400).contains(&response.status) {
            match self
                .follow_post_redirect(response, &pending.form.action, now_unix)
                .await
            {
                Ok(pair) => pair,
                Err(error) => {
                    self.login_flow
                        .abandon(permit, completion_unix(now_unix, clock));
                    return Err(error);
                }
            }
        } else {
            // The POST answered directly: relative hrefs on it
            // resolve against the action URL, as in a browser.
            (response, pending.form.action.clone())
        };

        let html = match Self::body_text(&final_response, "login") {
            Ok(html) => html,
            Err(error) => {
                self.login_flow
                    .abandon(permit, completion_unix(now_unix, clock));
                return Err(error);
            }
        };
        match classify_login_response(
            final_response.status,
            &html,
            &final_url,
            &self.config.origin,
        ) {
            LoginOutcome::Success(menu) => {
                self.login_flow.record_success(permit);
                self.menu = menu;
                self.landing_url = Some(final_url);
                self.state = SessionState::Active;
                self.last_login_rejection = None;
                Ok(())
            }
            LoginOutcome::Rejected { error, diagnostic } => {
                // Sanitised slug for the host's log; see
                // `last_login_rejection_diagnostic`.
                self.last_login_rejection = Some(diagnostic);
                let retry_after = match &error {
                    ErpError::LockedOut { retry_after_secs } => *retry_after_secs,
                    _ => None,
                };
                self.login_flow
                    .record_failure(permit, error.failure_kind(), retry_after, now_unix);
                if matches!(error, ErpError::PasswordExpired) {
                    // A dead password must not keep a session alive.
                    self.state = SessionState::SignedOut;
                }
                Err(ClientError::Erp(error))
            }
            LoginOutcome::Drift { diagnostic } => {
                self.last_login_rejection = Some(diagnostic);
                self.login_flow
                    .record_failure(permit, FailureKind::Drift, None, now_unix);
                Err(ClientError::Erp(ErpError::layout(
                    "login",
                    "login response not recognised (ERP changed or maintenance)",
                )))
            }
        }
    }

    async fn follow_post_redirect(
        &mut self,
        first: Response,
        start_url: &str,
        now_unix: u64,
    ) -> Result<(Response, String), ClientError> {
        // The redirect target is the dashboard: same login
        // budget as the POST, not the page-fetch default.
        self.follow_post_redirect_as(first, start_url, now_unix, "login", Some(LOGIN_TIMEOUTS))
            .await
    }

    /// Follow a POST's redirect chain as same-host GET hops
    /// (301–303), cookies per hop. A 307/308 would repeat the
    /// POST and is refused, never chased; an off-pin
    /// `Location` is drift. `page` labels layout errors;
    /// `timeouts` is the per-hop budget (`None` = page-fetch
    /// default, the tab-postback read; login passes its own).
    async fn follow_post_redirect_as(
        &mut self,
        first: Response,
        start_url: &str,
        now_unix: u64,
        page: &str,
        timeouts: Option<HopTimeouts>,
    ) -> Result<(Response, String), ClientError> {
        let mut response = first;
        // `start_url` is the POST's own URL: a relative Location
        // resolves against the request URI, not the page that
        // printed the form.
        let mut current = start_url.to_string();
        for _ in 0..MAX_REDIRECT_HOPS {
            if matches!(response.status, 307 | 308) {
                // Following would either re-POST (never) or turn
                // the write into a GET the server did not ask for.
                // The outcome is unconfirmed, not a hop to chase.
                return Err(ClientError::Erp(ErpError::layout(
                    page,
                    "post-submit redirect would repeat the POST; not followed",
                )));
            }
            if !matches!(response.status, 301..=303) {
                return Ok((response, current));
            }
            let Some(location) = response.header("location").map(str::to_string) else {
                return Ok((response, current));
            };
            let next = self
                .config
                .origin
                .resolve(&current, &location)
                .ok_or_else(|| {
                    ClientError::Erp(ErpError::layout(
                        "login",
                        "post-submit redirect leaves the ERP origin; not followed",
                    ))
                })?;
            response = self
                .hop_with_timeouts(
                    Request::get(next.clone()),
                    MAX_RESPONSE_BODY_BYTES,
                    now_unix,
                    timeouts,
                )
                .await?;
            current = next;
            if !(300..400).contains(&response.status) {
                return Ok((response, current));
            }
        }
        Err(ClientError::Erp(ErpError::layout(
            page,
            "too many post-submit redirects",
        )))
    }

    // ---- page fetch ---------------------------------------------

    /// True when a menu/tab resolution failed only because the
    /// label was absent — the one failure a menu refresh can
    /// cure (stale/partial map, rotated hrefs). Payment and
    /// heading refusals are configuration errors and never
    /// retry; ambiguity is layout with a different detail.
    fn is_label_not_found(error: &ErpError) -> bool {
        matches!(
            error,
            ErpError::UnrecognisedLayout { detail, .. }
                if detail.starts_with("label not found:")
        )
    }

    /// Resolve a menu label to this session's href, refreshing
    /// the menu once and retrying when the label is absent
    /// from the current map (partial menu after login/restore,
    /// hrefs rotated mid-sitting). The refresh re-reads the
    /// landing page; its failure is the outcome, since the
    /// label cannot resolve without it. Excluded payment and
    /// heading labels refuse before any request, refresh
    /// included.
    async fn resolve_menu_href(
        &mut self,
        section: &str,
        subsection: &str,
        label: &str,
        now_unix: u64,
    ) -> Result<String, ClientError> {
        match self.menu.resolve(section, subsection, label) {
            Ok(href) => Ok(href.to_string()),
            Err(error) if Self::is_label_not_found(&error) => {
                self.refresh_menu(now_unix).await?;
                Ok(self.menu.resolve(section, subsection, label)?.to_string())
            }
            Err(error) => Err(ClientError::Erp(error)),
        }
    }

    /// Status gate for a fetched navigation page: expiry
    /// first (401/403/login bounce), then anything but 200 is
    /// the ERP answering with an error page — never a parent
    /// or tab body to discover labels in, which would report
    /// an outage/block as layout drift.
    fn check_fetched_page(
        &mut self,
        response: &Response,
        html: &str,
        page: &str,
    ) -> Result<(), ClientError> {
        self.check_expiry(response.status, html)?;
        if response.status != 200 {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} for page {page}",
                response.status
            ))));
        }
        Ok(())
    }

    /// Fetch a Student Complete Detail tab page itself: menu →
    /// Student Complete Detail parent → tab anchor on it, by
    /// whichever route the parent serves — a plain href GET,
    /// the WebForms postback POST a `__doPostBack` tab click
    /// sends, or the parent body itself when the tabs are
    /// all-panes toggles ([`discover_tab_navigation`]). Popup
    /// row discovery reads the returned parent table; tab
    /// `PageSpec`s parse the returned body. Hrefs and form
    /// fields are session-scoped: in-memory only, never
    /// logged, never in an error.
    ///
    /// A tab label absent from the parent gets one menu
    /// refresh + parent refetch + retry: the parent href may
    /// be stale/partial-menu-shaped (a search/default page
    /// without the tab strip) while the refreshed menu points
    /// at the real parent. A second absence is drift. The
    /// parent response status is checked before discovery —
    /// a non-200 parent is a server error, not a missing tab.
    async fn fetch_tab_page(
        &mut self,
        page: &str,
        tab_label: &str,
        now_unix: u64,
    ) -> Result<(String, String), ClientError> {
        let mut refreshed = false;
        loop {
            let parent_href = self
                .resolve_menu_href(
                    "Academic",
                    "Student Related",
                    "Student Complete Detail",
                    now_unix,
                )
                .await?;
            let (parent_response, parent_url) = self.get_following(&parent_href, now_unix).await?;
            let parent_html = Self::body_text(&parent_response, page)?;
            self.check_fetched_page(
                &parent_response,
                &parent_html,
                &format!("{page} (Student Complete Detail parent)"),
            )?;
            // A 200 parent proves the jar: a restored session
            // is active from here, whatever the tab route.
            if matches!(self.state, SessionState::Unknown | SessionState::Expired) {
                self.state = SessionState::Active;
            }
            self.refresh_menu_if_carried(&parent_html, &parent_url);
            let navigation = match discover_tab_navigation(
                &parent_html,
                &parent_url,
                &self.config.origin,
                "Academic",
                tab_label,
            ) {
                Ok(navigation) => navigation,
                Err(error) if !refreshed && Self::is_label_not_found(&error) => {
                    refreshed = true;
                    match self.refresh_menu(now_unix).await {
                        Ok(()) => continue,
                        // The parent was reached, so a failed
                        // speculative refresh does not replace
                        // the drift verdict — except expiry,
                        // which is the truth about the session.
                        Err(ClientError::Erp(ErpError::SessionExpired)) => {
                            return Err(ClientError::Erp(ErpError::SessionExpired));
                        }
                        Err(_) => return Err(ClientError::Erp(error)),
                    }
                }
                Err(error) => return Err(ClientError::Erp(error)),
            };
            let (response, page_url) = match navigation {
                TabNavigation::ParentBody => return Ok((parent_html, parent_url)),
                TabNavigation::Href(tab_href) => self.get_following(&tab_href, now_unix).await?,
                TabNavigation::Postback(form) => {
                    // The read navigation the tab click itself
                    // performs: one POST of the served form,
                    // never retried, redirects followed as GET
                    // hops on-pin (a 307/308 would re-POST and
                    // is refused by the follower).
                    let pairs: Vec<(&str, &str)> = form
                        .fields
                        .iter()
                        .map(|(name, value)| (name.as_str(), value.as_str()))
                        .collect();
                    let action = form.action.clone();
                    let response = self
                        .hop(
                            Request::form(action.clone(), &pairs),
                            MAX_RESPONSE_BODY_BYTES,
                            now_unix,
                        )
                        .await
                        .map_err(|error| match error {
                            // A read whose outcome is unknown is
                            // a network failure to the caller,
                            // not a login outcome.
                            ClientError::OutcomeUnknown => ClientError::Erp(ErpError::NetworkError),
                            other => other,
                        })?;
                    self.follow_post_redirect_as(response, &action, now_unix, page, None)
                        .await?
                }
            };
            let html = Self::body_text(&response, page)?;
            self.check_fetched_page(&response, &html, page)?;
            self.refresh_menu_if_carried(&html, &page_url);
            return Ok((html, page_url));
        }
    }

    /// Fetch and parse one `PageSpec` page through the session.
    ///
    /// Navigation by label: menu pages resolve through the
    /// session menu map (one refresh + retry when the label is
    /// absent from a partial/stale map); tab pages fetch the
    /// Student Complete Detail parent and follow the tab route
    /// it serves — href GET, WebForms postback POST, or the
    /// all-panes parent body; dashboard pages read the
    /// landing page; popup pages discover the course-code row
    /// link on the parent tab page (Attendance Details /
    /// Internal Marks — the verified link cells), unless the
    /// caller already discovered it into
    /// `query.discovered_href`. A disabled spec (hostel fees,
    /// payment-routed) refuses before any request.
    ///
    /// Request building: tab pages navigate directly (their
    /// builders are `ReconPending` stubs or a discovered-href
    /// GET, both superseded by the served tab route). For menu
    /// and dashboard pages the spec's builder runs first; while
    /// it is `ReconPending` those pages fall back to a plain GET
    /// of the discovered href — the same read navigation the
    /// portal menu itself performs. Popup
    /// pages never fall back blindly: their builder GETs only a
    /// discovered *navigable* row href, and a
    /// `javascript:__doPostBack` / `#` row link refuses as
    /// `ReconPending` (postback mechanics uncaptured) before the
    /// popup request is sent. Discovered hrefs stay in memory:
    /// never persisted, never logged, never in an error.
    pub async fn fetch_page<P>(
        &mut self,
        spec: &'static PageSpec<P>,
        query: &Query<'_>,
        now_unix: u64,
    ) -> Result<P, ClientError> {
        let nav = &spec.nav;
        if nav.menu_label.is_none()
            && nav.tab_label.is_none()
            && nav.dashboard_widget.is_none()
            && nav.popup_of.is_none()
        {
            return Err(ClientError::Erp(ErpError::ConfigurationError(format!(
                "page {} is disabled and never fetched",
                spec.name
            ))));
        }
        if self.state == SessionState::SignedOut {
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }

        // Tab pages: the served tab route is the fetch (href,
        // postback or all-panes parent body); there is no
        // href for a builder to GET when the tab is a postback.
        if nav.popup_of.is_none()
            && let Some(tab_label) = nav.tab_label
        {
            let (html, page_url) = self.fetch_tab_page(spec.name, tab_label, now_unix).await?;
            if matches!(self.state, SessionState::Unknown | SessionState::Expired) {
                self.state = SessionState::Active;
                if self.landing_url.is_none() {
                    self.landing_url = Some(page_url);
                }
            }
            let data = (spec.parse)(&html, now_unix)?;
            return Ok(data);
        }

        // Resolve this session's href for the page.
        let href: String = if let Some(parent) = nav.popup_of {
            // Argument first: a malformed popup query must not
            // spend parent-page requests.
            let course_code = query.require_arg("course_code")?;
            match query.discovered_href {
                Some(href) => href.to_string(),
                None => {
                    // Verified parent tabs only (22 Dec 2026 real
                    // check). An unknown popup parent is honest
                    // ReconPending, never a guessed route.
                    let tab_label = match parent {
                        "attendance" => "Attendance Details",
                        "internal_marks" => "Internal Marks",
                        _ => {
                            return Err(ClientError::Erp(ErpError::ReconPending(
                                spec.name.to_string(),
                            )));
                        }
                    };
                    let (tab_html, tab_url) =
                        self.fetch_tab_page(spec.name, tab_label, now_unix).await?;
                    discover_row_href(
                        spec.name,
                        &tab_html,
                        &tab_url,
                        &self.config.origin,
                        course_code,
                    )?
                }
            }
        } else if let Some(menu_label) = nav.menu_label {
            self.resolve_menu_href(
                nav.menu_section.unwrap_or_default(),
                nav.menu_subsection.unwrap_or_default(),
                menu_label,
                now_unix,
            )
            .await?
        } else {
            // Dashboard widget: the landing page itself.
            self.landing_url
                .clone()
                .unwrap_or_else(|| self.config.origin.url_for_path("/"))
        };

        // Builder first; GET-of-discovered-href fallback only for
        // menu/dashboard navigation (see method docs).
        let resolved_query = Query {
            term: query.term,
            args: query.args,
            discovered_href: Some(&href),
        };
        let request = match (spec.build_request)(&resolved_query) {
            Ok(request) => request,
            Err(ErpError::ReconPending(_)) if nav.popup_of.is_none() => Request::get(href.clone()),
            Err(error) => return Err(ClientError::Erp(error)),
        };

        let (response, page_url) = if request.method == Method::Get {
            self.get_following(&request.url, now_unix).await?
        } else {
            let url = request.url.clone();
            let response = self
                .hop(request, MAX_RESPONSE_BODY_BYTES, now_unix)
                .await
                .map_err(|error| match error {
                    // A read whose outcome is unknown is a network
                    // failure to the caller, not a login outcome.
                    ClientError::OutcomeUnknown => ClientError::Erp(ErpError::NetworkError),
                    other => other,
                })?;
            (response, url)
        };
        if (500..600).contains(&response.status) {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} for page {}",
                response.status, spec.name
            ))));
        }
        let html = Self::body_text(&response, spec.name)?;
        self.check_expiry(response.status, &html)?;
        if matches!(self.state, SessionState::Unknown | SessionState::Expired) {
            self.state = SessionState::Active;
            if self.landing_url.is_none() {
                self.landing_url = Some(page_url.clone());
            }
        }
        // A fetched page carrying the menu refreshes the map
        // (hrefs rotate per session; labels are the stable key).
        self.refresh_menu_if_carried(&html, &page_url);
        let data = (spec.parse)(&html, now_unix)?;
        Ok(data)
    }

    /// Fetch the signed-in student's own profile-photo bytes from the
    /// profile page this session just fetched (Kunal's order, 22 Dec
    /// 2026: the app shows the student's ERP photo after login).
    ///
    /// The photo element is UNVERIFIED (no capture yet — see
    /// `erp_proto::types::PhotoPattern`), so this is deliberately
    /// fail-soft decoration, never a sync failure: no candidate, an
    /// ambiguous candidate, an off-origin src, a non-200, a non-image
    /// content type or non-image bytes all return `Ok(None)` and the
    /// app keeps its initials placeholder. The src is re-discovered
    /// from `profile_html` and used for this one fetch only — never
    /// cached, logged or persisted (it may be session-shaped, the
    /// notice-attachment rule). Resolution and every redirect hop go
    /// through the origin pin; the encoded body is capped at
    /// [`MAX_DOWNLOAD_BODY_BYTES`] while streaming, and the app-side
    /// decoder caps decoded dimensions (decompression-bomb guard in
    /// `AvatarPhoto.MAX_DECODE_SIDE`). Only the returned bytes may be
    /// cached, app-private, as the avatar file — sign-out teardown
    /// deletes that file with the rest of the account.
    pub async fn fetch_profile_photo(
        &mut self,
        profile_html: &str,
        page_url: &str,
        now_unix: u64,
    ) -> Result<Option<ProfilePhoto>, ClientError> {
        if self.state == SessionState::SignedOut {
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        // Fail-soft decoration: an unreadable/ambiguous photo
        // element is the placeholder, never a sync failure.
        let Ok(Some(src)) = photo_src_live(profile_html) else {
            return Ok(None);
        };
        // Off-pin src (absolute URL to another host): refused before
        // any request, placeholder instead — never fetched to check.
        let Some(url) = self.config.origin.resolve(page_url, &src) else {
            return Ok(None);
        };
        let Ok((response, _)) = self
            .get_following_capped(&url, MAX_DOWNLOAD_BODY_BYTES, now_unix)
            .await
        else {
            return Ok(None);
        };
        if response.status == 401 || response.status == 403 {
            self.expire_session();
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        if response.status != 200 || response.body.is_empty() {
            return Ok(None);
        }
        let content_type = response.header("content-type").map(|value| {
            value
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
        });
        // Raster ID-photo types only: SVG is script-bearing and never
        // an avatar. A missing/generic type still has to pass the
        // magic-byte sniff below.
        if let Some(kind) = &content_type
            && !matches!(
                kind.as_str(),
                "image/jpeg"
                    | "image/png"
                    | "image/webp"
                    | "image/gif"
                    | "application/octet-stream"
            )
        {
            return Ok(None);
        }
        let Some(sniffed) = raster_content_type(&response.body) else {
            return Ok(None);
        };
        let _ = content_type;
        Ok(Some(ProfilePhoto {
            bytes: response.body,
            content_type: Some(sniffed.to_string()),
        }))
    }

    // ---- Improvement Exam Registration (write action) ----------
    //
    // Kunal's order, 22 Dec 2026: the submit happens in the app,
    // payment never does. Form discovery is verbatim (the form
    // was not captured — see `crate::improvement_exam`), a
    // payment-shaped form/response/redirect refuses and flags
    // with ERP guidance, the confirmation summary is mandatory,
    // one confirmation is exactly one POST, and an unknown
    // outcome is terminal — never retried.

    /// Fetch the Improvement Exam Registration page by its real
    /// menu path and discover the served form. Redirects are
    /// followed as GET only after a payment-shape check on each
    /// `Location`: a hop toward a fee/payment page is refused
    /// and flagged, never opened. A payment-shaped form likewise
    /// returns the flag and stores nothing submittable.
    pub async fn fetch_improvement_exam(
        &mut self,
        now_unix: u64,
    ) -> Result<ImprovementExamFetch, ClientError> {
        if self.state == SessionState::SignedOut {
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        // Any earlier form/token dies with a fresh fetch.
        self.pending_improvement = None;
        let (section, subsection, label) = IMPROVEMENT_MENU_PATH;
        let href = self.menu.resolve(section, subsection, label)?.to_string();
        self.fetch_improvement_exam_hops(href, now_unix, 0).await
    }

    async fn fetch_improvement_exam_hops(
        &mut self,
        mut current: String,
        now_unix: u64,
        mut hops: usize,
    ) -> Result<ImprovementExamFetch, ClientError> {
        loop {
            if hops > MAX_REDIRECT_HOPS {
                return Err(ClientError::Erp(ErpError::layout(
                    "improvement_exam_registration",
                    "too many redirects",
                )));
            }
            let response = self
                .hop(
                    Request::get(current.clone()),
                    MAX_RESPONSE_BODY_BYTES,
                    now_unix,
                )
                .await
                .map_err(|error| match error {
                    ClientError::OutcomeUnknown => ClientError::Erp(ErpError::NetworkError),
                    other => other,
                })?;
            if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                return self.finish_improvement_fetch(response, current);
            }
            let Some(location) = response.header("location").map(str::to_string) else {
                return self.finish_improvement_fetch(response, current);
            };
            if let Some(matched) = payment_signal(&location) {
                return Ok(ImprovementExamFetch::PaymentRequired(PaymentFlag {
                    signal: PaymentSignal::Redirect,
                    matched,
                    label: None,
                    guidance: crate::improvement_exam::PAYMENT_GUIDANCE,
                }));
            }
            current = self
                .config
                .origin
                .resolve(&current, &location)
                .ok_or_else(|| {
                    ClientError::Erp(ErpError::layout(
                        "improvement_exam_registration",
                        "redirect leaves the ERP origin; not followed",
                    ))
                })?;
            hops += 1;
        }
    }

    fn finish_improvement_fetch(
        &mut self,
        response: Response,
        page_url: String,
    ) -> Result<ImprovementExamFetch, ClientError> {
        if (500..600).contains(&response.status) {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} for Improvement Exam Registration",
                response.status
            ))));
        }
        // Landed on a payment-shaped URL (the menu href itself is
        // trusted by label; a landed page is not): flag, store
        // nothing, submit nothing.
        if let Some(matched) = payment_signal(self.config.origin.path_of(&page_url).as_str()) {
            return Ok(ImprovementExamFetch::PaymentRequired(PaymentFlag {
                signal: PaymentSignal::LandedPage,
                matched,
                label: None,
                guidance: crate::improvement_exam::PAYMENT_GUIDANCE,
            }));
        }
        let html = Self::body_text(&response, "improvement_exam_registration")?;
        self.check_expiry(response.status, &html)?;
        if matches!(self.state, SessionState::Unknown | SessionState::Expired) {
            self.state = SessionState::Active;
        }
        let discovered_menu = MenuMap::discover(&html, &page_url, &self.config.origin);
        if discovered_menu.len() >= 2 {
            self.menu = discovered_menu;
        }
        match discover(&html, &page_url, &self.config.origin)? {
            Discovered::Ready(form) => {
                let view = form.view();
                self.pending_improvement = Some(PendingImprovement {
                    form: *form,
                    prepared: None,
                });
                Ok(ImprovementExamFetch::Ready(view))
            }
            Discovered::PaymentRequired(flag) => {
                self.pending_improvement = None;
                Ok(ImprovementExamFetch::PaymentRequired(flag))
            }
            Discovered::AlreadyRegistered => {
                self.pending_improvement = None;
                Ok(ImprovementExamFetch::AlreadyRegistered)
            }
        }
    }

    /// Validate the student's selections against the fetched
    /// form and prepare the mandatory confirmation summary.
    /// Preparing again invalidates the previous token. Nothing
    /// is sent here.
    pub fn prepare_improvement_exam(
        &mut self,
        selections: &[ImprovementSelection],
    ) -> Result<PreparedImprovementExam, ClientError> {
        if matches!(self.state, SessionState::SignedOut | SessionState::Expired) {
            self.pending_improvement = None;
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        let pending = self.pending_improvement.as_mut().ok_or_else(|| {
            ClientError::Erp(ErpError::InvalidArgument(
                "no Improvement Exam Registration form fetched; fetch before preparing".to_string(),
            ))
        })?;
        // A failed re-prepare must not leave the previous token
        // live beside a summary the student no longer sees.
        pending.prepared = None;
        let (summary, pairs, digest) = validate_and_build(&pending.form, selections)?;
        let id = self.next_improvement_id;
        self.next_improvement_id = self.next_improvement_id.wrapping_add(1).max(1);
        pending.prepared = Some(PreparedPairs { id, digest, pairs });
        Ok(PreparedImprovementExam {
            summary,
            confirmation: ImprovementConfirmation { id, digest },
        })
    }

    /// Submit the one prepared registration. The confirmation is
    /// consumed **before** anything is sent: whatever happens
    /// next — success, rejection, payment flag, network failure,
    /// unknown outcome — this confirmation can never send again,
    /// and no outcome is ever retried automatically. A stale,
    /// mismatched or already-consumed confirmation refuses with
    /// zero requests sent.
    pub async fn submit_improvement_exam(
        &mut self,
        confirmation: ImprovementConfirmation,
        now_unix: u64,
    ) -> Result<ImprovementSubmitOutcome, ClientError> {
        // The central switch first: while submit is disabled this
        // refuses before the prepared form is consumed or sent.
        if !crate::write_submit_allowed() {
            return Err(ClientError::Erp(ErpError::InvalidArgument(
                "submitting is turned off in MITAOE Mate for now; nothing was submitted"
                    .to_string(),
            )));
        }
        if matches!(self.state, SessionState::SignedOut | SessionState::Expired) {
            // A dead session's form is never POSTed, confirmation
            // or not; it dies here instead of on the wire.
            self.pending_improvement = None;
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        let pending = self.pending_improvement.take().ok_or_else(|| {
            ClientError::Erp(ErpError::InvalidArgument(
                "no prepared Improvement Exam Registration; fetch and confirm first".to_string(),
            ))
        })?;
        let prepared = match pending.prepared {
            Some(prepared)
                if prepared.id == confirmation.id && prepared.digest == confirmation.digest =>
            {
                prepared
            }
            _ => {
                // Stale/mismatched token: refuse, send nothing,
                // and drop the form too — the student re-fetches
                // and re-confirms from a fresh page.
                return Err(ClientError::Erp(ErpError::InvalidArgument(
                    "confirmation does not match the prepared registration; \
                     fetch and confirm again"
                        .to_string(),
                )));
            }
        };
        // Consumed: pending_improvement is already taken, so a
        // second submit (double-tap, retry) finds nothing.
        let form = pending.form;
        // Last payment gate on the exact action about to be
        // POSTed (discovery already scanned it; belt and braces
        // so no future refactor can route around the refusal).
        if let Some(matched) = payment_signal(&form.action) {
            return Ok(ImprovementSubmitOutcome::PaymentRequired {
                flag: PaymentFlag {
                    signal: PaymentSignal::FormAction,
                    matched,
                    label: None,
                    guidance: crate::improvement_exam::PAYMENT_GUIDANCE,
                },
                post_sent: false,
            });
        }
        let pairs: Vec<(&str, &str)> = prepared
            .pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let request =
            Request::form(form.action.clone(), &pairs).header("Referer", form.page_url.clone());
        debug_assert_eq!(request.method, Method::Post);
        debug_assert!(!request.retry, "registration POST is never retryable");

        // The one POST.
        let response = match self.hop(request, MAX_RESPONSE_BODY_BYTES, now_unix).await {
            Ok(response) => response,
            Err(ClientError::Erp(ErpError::NetworkError)) => {
                // Never sent. Still consumed: re-fetch, re-confirm.
                return Ok(ImprovementSubmitOutcome::NotSent);
            }
            Err(ClientError::OutcomeUnknown) => {
                return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
            }
            Err(other) => return Err(other),
        };
        self.classify_improvement_response(response, &form.action, now_unix)
            .await
    }

    /// Classify the POST's answer, following same-origin GET
    /// redirects only. A payment-shaped or off-origin redirect,
    /// a 307/308 (which would re-POST), a 5xx, a session bounce
    /// or unrecognised wording is `OutcomeUnknown` (or the
    /// payment flag) — never a resend.
    async fn classify_improvement_response(
        &mut self,
        mut response: Response,
        page_url: &str,
        now_unix: u64,
    ) -> Result<ImprovementSubmitOutcome, ClientError> {
        let mut current = page_url.to_string();
        for _ in 0..=MAX_REDIRECT_HOPS {
            if (300..400).contains(&response.status) {
                if !matches!(response.status, 301 | 302 | 303 | 307 | 308) {
                    return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
                }
                if matches!(response.status, 307 | 308) {
                    // Following would re-POST the registration.
                    return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
                }
                let Some(location) = response.header("location").map(str::to_string) else {
                    return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
                };
                if let Some(matched) = payment_signal(&location) {
                    return Ok(ImprovementSubmitOutcome::PaymentRequired {
                        flag: PaymentFlag {
                            signal: PaymentSignal::Redirect,
                            matched,
                            label: None,
                            guidance: crate::improvement_exam::PAYMENT_GUIDANCE,
                        },
                        post_sent: true,
                    });
                }
                let Some(next) = self.config.origin.resolve(&current, &location) else {
                    return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
                };
                current = next;
                response = match self
                    .hop(
                        Request::get(current.clone()),
                        MAX_RESPONSE_BODY_BYTES,
                        now_unix,
                    )
                    .await
                {
                    Ok(response) => response,
                    // The POST already went out; a failed
                    // confirmation read leaves the outcome
                    // unknown, never a reason to resend.
                    Err(_) => return Ok(ImprovementSubmitOutcome::OutcomeUnknown),
                };
                continue;
            }
            if (500..600).contains(&response.status) {
                return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
            }
            if response.status == 401 || response.status == 403 {
                self.expire_session();
                return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
            }
            if (400..500).contains(&response.status) {
                return Ok(ImprovementSubmitOutcome::Rejected);
            }
            let html = match Self::body_text(&response, "improvement_exam_registration") {
                Ok(html) => html,
                Err(_) => return Ok(ImprovementSubmitOutcome::OutcomeUnknown),
            };
            if page_has_login_form(&html) {
                self.expire_session();
                return Ok(ImprovementSubmitOutcome::OutcomeUnknown);
            }
            return Ok(match classify_response(&html) {
                ResponseClass::Registered => ImprovementSubmitOutcome::Registered,
                ResponseClass::AlreadyRegistered => ImprovementSubmitOutcome::AlreadyRegistered,
                ResponseClass::PaymentRequired(flag) => ImprovementSubmitOutcome::PaymentRequired {
                    flag,
                    post_sent: true,
                },
                ResponseClass::Rejected => ImprovementSubmitOutcome::Rejected,
                ResponseClass::Unknown => ImprovementSubmitOutcome::OutcomeUnknown,
            });
        }
        Ok(ImprovementSubmitOutcome::OutcomeUnknown)
    }

    /// Re-read the landing/dashboard page and rebuild the menu map
    /// (session restore, href rotation). Expiry surfaces as
    /// `SessionExpired` and clears the map.
    pub async fn refresh_menu(&mut self, now_unix: u64) -> Result<(), ClientError> {
        if self.state == SessionState::SignedOut {
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        let url = self
            .landing_url
            .clone()
            .unwrap_or_else(|| self.config.origin.url_for_path("/"));
        let (response, page_url) = self.get_following(&url, now_unix).await?;
        let html = Self::body_text(&response, "dashboard")?;
        self.check_fetched_page(&response, &html, "dashboard")?;
        if !MenuMap::page_looks_signed_in(&html, &page_url, &self.config.origin) {
            return Err(ClientError::Erp(ErpError::layout(
                "dashboard",
                "signed-in menu not found on the landing page",
            )));
        }
        self.adopt_signed_in_page(&html, &page_url);
        Ok(())
    }
    // ---- OD Apply write path -------------------------------------
    //
    // The one user-confirmed write (see crate::od_apply). Fetching
    // the form is a read; submitting needs the student's explicit
    // confirmation bound to the fetched form instance, sends
    // exactly one POST, and never auto-retries. Payment is not
    // involved anywhere in this path.

    /// True while a previous OD submit's outcome is unconfirmed:
    /// further submits refuse until the student checks the ERP
    /// and acknowledges via
    /// [`Self::acknowledge_od_unknown_outcome_checked`].
    pub fn od_unknown_outcome_pending(&self) -> bool {
        self.od_gate.unknown_outcome_pending()
    }

    /// The student checked the ERP and knows whether the previous
    /// OD application landed. Sends nothing; the next submit
    /// still needs a fresh form and its own confirmation.
    pub fn acknowledge_od_unknown_outcome_checked(&mut self) {
        self.od_gate.acknowledge_unknown_outcome_checked();
    }

    /// Fetch the OD Apply form (`Academic > Attendance
    /// Management > OD Apply by Student`, resolved by menu label)
    /// and discover it as served. Returns the render schema; the
    /// action and hidden tokens stay in the client, bound to
    /// `schema.form_id`. An unreadable form is drift — the app
    /// shows that, never a guessed form. Fetching sends no
    /// application.
    pub async fn fetch_od_apply_form(
        &mut self,
        now_unix: u64,
    ) -> Result<OdFormSchema, ClientError> {
        if self.state == SessionState::SignedOut {
            return Err(ClientError::Erp(ErpError::SessionExpired));
        }
        // Any earlier form dies with a fresh fetch: a failed
        // re-fetch must not leave the stale form submittable.
        self.pending_od = None;
        let href = self
            .menu
            .resolve("Academic", "Attendance Management", "OD Apply by Student")?
            .to_string();
        let (response, page_url) = self.get_following(&href, now_unix).await?;
        if (500..600).contains(&response.status) {
            return Err(ClientError::Erp(ErpError::ErpServerError(format!(
                "ERP answered HTTP {} for the OD Apply page",
                response.status
            ))));
        }
        let html = Self::body_text(&response, "od_apply")?;
        self.check_expiry(response.status, &html)?;
        if matches!(self.state, SessionState::Unknown | SessionState::Expired) {
            self.state = SessionState::Active;
            if self.landing_url.is_none() {
                self.landing_url = Some(page_url.clone());
            }
        }
        self.refresh_menu_if_carried(&html, &page_url);
        let form = discover_od_apply_form(&html, &page_url, &self.config.origin)?;
        let form_id = self.next_od_form_id;
        self.next_od_form_id = self.next_od_form_id.wrapping_add(1).max(1);
        let schema = form.schema(form_id);
        self.pending_od = Some(PendingOdForm { form_id, form });
        Ok(schema)
    }

    /// Submit the fetched OD form exactly once, on the student's
    /// explicit confirmation of the review step.
    ///
    /// Order of refusals, all before any byte is sent: no fetched
    /// form, a stale `form_id` (the form was refetched since the
    /// student reviewed it), validation (unknown/missing/invalid
    /// values, unknown required fields, attachment caps), then
    /// the gate (no confirmation, a submit already in flight, a
    /// previous unknown outcome still unchecked).
    ///
    /// Once the POST is attempted the fetched form is consumed —
    /// a second call cannot resend it — except when nothing left
    /// the device ([`OdApplyError::NeverSent`]), where the form
    /// is kept and a fresh confirmation may try again. A sent
    /// submit whose outcome cannot be confirmed returns
    /// `Ok(OdApplyOutcome::Unknown)` and blocks further submits
    /// until the student checks the ERP. There is no auto-retry.
    pub async fn submit_od_apply(
        &mut self,
        form_id: u64,
        submission: &OdSubmission,
        user_confirmed: bool,
        now_unix: u64,
    ) -> Result<OdApplyOutcome, OdApplyError> {
        if matches!(self.state, SessionState::SignedOut | SessionState::Expired) {
            self.pending_od = None;
            return Err(OdApplyError::Erp(ErpError::SessionExpired));
        }
        let Some(pending) = self.pending_od.as_ref() else {
            return Err(OdApplyError::NoFormFetched);
        };
        if pending.form_id != form_id {
            return Err(OdApplyError::Refused(OdGateRefusal::StaleForm));
        }
        // Validate before the gate: a fixable value error must not
        // consume the student's confirmation.
        let request = pending.form.build_request(submission)?;
        let permit = self.od_gate.confirm(form_id, user_confirmed)?;
        let pending = self.pending_od.take().ok_or(OdApplyError::NoFormFetched)?;
        // Relative redirect Locations resolve against the POST's
        // own URL, not the Referer page that printed the form.
        let page_url = request.url.clone();
        debug_assert_eq!(request.method, Method::Post);
        debug_assert!(!request.retry, "OD submit POST is never retryable");

        // The one POST.
        let response = match self.hop(request, MAX_RESPONSE_BODY_BYTES, now_unix).await {
            Ok(response) => response,
            Err(ClientError::Erp(ErpError::NetworkError)) => {
                // Never sent: keep the form, clear the gate. A
                // fresh confirmation may submit again.
                self.od_gate.record(permit, OdGateOutcome::NeverSent);
                self.pending_od = Some(pending);
                return Err(OdApplyError::NeverSent);
            }
            Err(ClientError::Erp(error)) => {
                // Refused before sending (off-pin guard): nothing
                // was submitted.
                self.od_gate.record(permit, OdGateOutcome::NeverSent);
                self.pending_od = Some(pending);
                return Err(OdApplyError::Erp(error));
            }
            Err(_) => {
                // Sent, outcome unknown (timeout / dropped /
                // unusable answer). Never auto-retry.
                self.od_gate.record(permit, OdGateOutcome::Unknown);
                return Ok(OdApplyOutcome::Unknown(OdUnknownReason::Transport));
            }
        };

        // Follow the post-submit redirect chain manually,
        // same-host GET hops. Any failure here leaves the sent
        // application's outcome unconfirmed: unknown, not retry.
        let (final_response, _final_url) = if (300..400).contains(&response.status) {
            match self
                .follow_post_redirect(response, &page_url, now_unix)
                .await
            {
                Ok(pair) => pair,
                Err(_) => {
                    self.od_gate.record(permit, OdGateOutcome::Unknown);
                    return Ok(OdApplyOutcome::Unknown(
                        OdUnknownReason::RedirectNotFollowed,
                    ));
                }
            }
        } else {
            (response, page_url)
        };

        let html = match Self::body_text(&final_response, "od_apply") {
            Ok(html) => html,
            Err(_) => {
                self.od_gate.record(permit, OdGateOutcome::Unknown);
                return Ok(OdApplyOutcome::Unknown(OdUnknownReason::UnreadableResponse));
            }
        };
        let outcome = classify_od_apply_response(final_response.status, &html);
        match outcome {
            OdApplyOutcome::Submitted => {
                self.od_gate.record(permit, OdGateOutcome::Submitted);
            }
            OdApplyOutcome::Rejected(_) => {
                self.od_gate.record(permit, OdGateOutcome::Rejected);
            }
            OdApplyOutcome::Unknown(reason) => {
                self.od_gate.record(permit, OdGateOutcome::Unknown);
                if reason == OdUnknownReason::SessionExpired {
                    self.expire_session();
                }
            }
        }
        // A final page carrying the menu refreshes the map, as on
        // read fetches (hrefs rotate per session).
        if self.state != SessionState::Expired && self.refresh_menu_if_carried(&html, &_final_url) {
            self.state = SessionState::Active;
        }
        Ok(outcome)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::login::LoginRejectionCategory;

    const NOW: u64 = 1_800_000_000;

    #[test]
    fn pending_challenge_stale_boundary() {
        let form = discover_login_form(
            r#"<form action="/login" method="post">
                 <input name="u"><input type="password" name="p">
               </form>"#,
            "https://mitaoe.mastersofterp.in/login",
            &Origin::erp(),
        )
        .expect("form");
        let pending = PendingChallenge {
            form,
            page_url: "https://mitaoe.mastersofterp.in/login".to_string(),
            fetched_at_unix: NOW,
        };
        assert!(!pending.is_stale(NOW));
        // Exactly TTL old is still submittable; older refuses.
        assert!(!pending.is_stale(NOW + LOGIN_CHALLENGE_TTL_SECS));
        assert!(pending.is_stale(NOW + LOGIN_CHALLENGE_TTL_SECS + 1));
        // A clock that moved backwards is age zero, not stale.
        assert!(!pending.is_stale(NOW - 1));
    }

    #[cfg(feature = "test-util")]
    mod challenge_ttl {
        use std::sync::Arc;

        use erp_proto::http::Method;

        use super::*;
        use crate::mock::ScriptedTransport;
        use crate::transport::TransportError;

        const LOGIN_PAGE: &str = r#"<!DOCTYPE html><html><body>
        <form action="/authenticate" method="post">
          <input type="hidden" name="_token" value="mock-token">
          <input type="text" name="txtUserId">
          <input type="password" name="txtPassword">
          <img src="/captcha.png" alt="Captcha">
          <input type="text" name="txtCaptcha">
          <input type="submit" name="btnLogin" value="Login">
        </form>
        </body></html>"#;

        /// Bounce-back rejection page: the three captured login
        /// markers, no menu labels.
        const REJECTED_PAGE: &str = r#"<!DOCTYPE html><html><body>
        <p>Invalid username or password</p>
        <form action="/authenticate" method="post">
          <input type="text" name="txt_username">
          <input type="password" name="txt_password">
          <input type="text" name="txtcaptcha">
          <a href="javascript:__doPostBack('btnLogin','')">Sign In</a>
        </form>
        </body></html>"#;

        type Client = ErpClient<Arc<ScriptedTransport>>;

        fn setup() -> (Arc<ScriptedTransport>, Client) {
            let transport = Arc::new(ScriptedTransport::new());
            let client = ErpClient::new(Arc::clone(&transport), ErpClientConfig::default());
            (transport, client)
        }

        fn script_challenge(transport: &ScriptedTransport) {
            transport.push_html(LOGIN_PAGE);
            transport.push_response(
                200,
                vec![("Content-Type".to_string(), "image/png".to_string())],
                Vec::new(),
                b"\x89PNG-mock-captcha".to_vec(),
            );
        }

        fn credentials() -> LoginCredentials<'static> {
            LoginCredentials {
                identifier: "MOCK0000001",
                password: "mock-password",
                captcha_answer: "Ab3dE",
                remember_me: false,
            }
        }

        async fn fetch(client: &mut Client, now_unix: u64) {
            let fetch = client
                .fetch_login_challenge_default_solver(now_unix)
                .await
                .expect("challenge fetch");
            assert!(matches!(fetch, ChallengeFetch::Challenge(_)));
        }

        #[tokio::test]
        async fn stale_challenge_submit_refuses_before_gate_and_sends_nothing() {
            let (transport, mut client) = setup();
            script_challenge(&transport);
            fetch(&mut client, NOW).await;

            let error = client
                .submit_login(&credentials(), true, NOW + LOGIN_CHALLENGE_TTL_SECS + 1)
                .await
                .expect_err("stale challenge must refuse");
            assert!(
                matches!(
                    &error,
                    ClientError::Erp(ErpError::InvalidArgument(message))
                        if message.contains("fetch a fresh login challenge")
                ),
                "{error:?}"
            );
            // Nothing was sent and no credential budget spent:
            // the refusal is pre-gate, not a counted attempt.
            assert_eq!(transport.count_method(Method::Post), 0);
            assert_eq!(
                client.login_flow().gate().consecutive_credential_failures(),
                0
            );
            assert_eq!(client.last_login_rejection_diagnostic(), None);
            // The stale challenge is dropped, not restored: a
            // second submit cannot resurrect it, it must fetch.
            let error = client
                .submit_login(&credentials(), true, NOW + LOGIN_CHALLENGE_TTL_SECS + 2)
                .await
                .expect_err("stale challenge stays dropped");
            assert!(
                matches!(
                    &error,
                    ClientError::Erp(ErpError::InvalidArgument(message))
                        if message.contains("no login challenge")
                ),
                "{error:?}"
            );
            assert_eq!(transport.count_method(Method::Post), 0);
            assert_eq!(transport.remaining(), 0);
        }

        #[tokio::test]
        async fn challenge_at_exactly_ttl_submits_and_diagnostic_is_kept() {
            let (transport, mut client) = setup();
            script_challenge(&transport);
            transport.push_html(REJECTED_PAGE);
            fetch(&mut client, NOW).await;

            let error = client
                .submit_login(&credentials(), true, NOW + LOGIN_CHALLENGE_TTL_SECS)
                .await
                .expect_err("ERP rejects the credentials");
            assert!(matches!(
                error,
                ClientError::Erp(ErpError::InvalidCredentials)
            ));
            assert_eq!(transport.count_method(Method::Post), 1);
            // The sanitised diagnostic slug is kept for the
            // host to log: category + marker/menu counts, no
            // ERP text or credentials.
            let diagnostic = client
                .last_login_rejection_diagnostic()
                .expect("diagnostic kept");
            assert_eq!(diagnostic.category, LoginRejectionCategory::Invalid);
            assert_eq!(diagnostic.slug(), "login_reject=invalid markers=3 menu=0");
            assert_eq!(transport.remaining(), 0);
        }

        #[tokio::test]
        async fn successful_captcha_refresh_restamps_challenge() {
            let (transport, mut client) = setup();
            script_challenge(&transport);
            fetch(&mut client, NOW).await;
            // Refresh near the TTL edge: the ERP issues a new
            // captcha, so the challenge age restarts there.
            transport.push_response(
                200,
                vec![("Content-Type".to_string(), "image/png".to_string())],
                Vec::new(),
                b"\x89PNG-mock-captcha-2".to_vec(),
            );
            let solver = TemplateCaptchaSolver::uncalibrated();
            client
                .refresh_captcha_image(&solver, NOW + LOGIN_CHALLENGE_TTL_SECS - 10)
                .await
                .expect("refresh");
            // TTL after the refresh (well past TTL after the
            // original fetch): still submittable, one POST.
            transport.push_html(REJECTED_PAGE);
            let error = client
                .submit_login(
                    &credentials(),
                    true,
                    NOW + 2 * LOGIN_CHALLENGE_TTL_SECS - 10,
                )
                .await
                .expect_err("ERP rejects the credentials");
            assert!(matches!(
                error,
                ClientError::Erp(ErpError::InvalidCredentials)
            ));
            assert_eq!(transport.count_method(Method::Post), 1);
            assert_eq!(transport.remaining(), 0);
        }

        #[tokio::test]
        async fn never_sent_refresh_keeps_original_stamp() {
            let (transport, mut client) = setup();
            script_challenge(&transport);
            fetch(&mut client, NOW).await;
            // Refresh provably never sent: the old challenge is
            // restored with its original fetch stamp, so the
            // TTL age keeps running from the fetch.
            transport.push_error(TransportError::never_sent("mock connect failure"));
            let solver = TemplateCaptchaSolver::uncalibrated();
            client
                .refresh_captcha_image(&solver, NOW + LOGIN_CHALLENGE_TTL_SECS - 10)
                .await
                .expect_err("refresh never sent");
            let error = client
                .submit_login(&credentials(), true, NOW + LOGIN_CHALLENGE_TTL_SECS + 1)
                .await
                .expect_err("original stamp makes it stale");
            assert!(
                matches!(
                    &error,
                    ClientError::Erp(ErpError::InvalidArgument(message))
                        if message.contains("fetch a fresh login challenge")
                ),
                "{error:?}"
            );
            assert_eq!(transport.count_method(Method::Post), 0);
            assert_eq!(transport.remaining(), 0);
        }
    }
}
