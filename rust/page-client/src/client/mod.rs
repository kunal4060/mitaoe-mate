//! The ERP client. Login lives in [`auth`], the security OTP in [`otp`],
//! CAPTCHA solving in `page_proto::captcha`; every read page runs from its
//! `page_proto::spec` through [`PageClient::fetch`], and the outing writes and
//! downloads have a module each.
//!
//! Fetchers take `&self`, so one signed-in client can serve several requests
//! at once. Login and OTP take `&mut self` because they drive a multi-step
//! flow that must not interleave with itself.

mod auth;
mod course_page;
mod email_otp;
mod hostel;
mod http;
mod otp;
mod transport;

use std::sync::{Arc, Mutex, MutexGuard};

use log::{error, info, warn};

use crate::clock::{ErpClock, SystemClock};
use crate::config::ErpConfig;
use crate::error::{ErpError, ErpResult};
use crate::inputs::{Password, RegistrationNumber, Username};
use crate::session::{
    CookieStore, ResettableJar, SessionManager, SessionState, deleted_cookie_name,
    parse_cookie_pairs,
};
use crate::types::PersistedErpSession;
use page_proto::http::{Method, Request, join_url, url_parts};
use page_proto::machine::{Machine, Signed, Step};
use page_proto::spec::{PageSpec, Query};

pub use course_page::{CourseFile, CourseFileInfo, FileLink};
#[cfg(feature = "reqwest")]
pub use email_otp::EmailOtpLogin;
pub use hostel::{
    GeneralOutingApplication, OutingKind, WeekendOutingApplication, check_general_outing,
    check_weekend_outing,
};
pub use http::VITAP_INTERMEDIATE_CA_PEM;
#[cfg(feature = "reqwest")]
pub use http::https_client;
#[cfg(feature = "reqwest")]
pub(crate) fn reqwest_transport(client: reqwest::Client) -> Arc<dyn Transport> {
    Arc::new(transport::Reqwest(client))
}
pub use transport::{Hop, HopFuture, HopResponse, Transport, TransportError};

const AUTH: &str = "rust.auth";
const NETWORK: &str = "rust.network";

/// Redirects followed per request, like a browser's limit.
const MAX_REDIRECTS: usize = 10;

/// Pause before the single retry of a failed ERP request.
const RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

/// Requests one machine run may make, and the largest page body it may read.
/// A machine/server loop or an endless body must end as an error, not as a
/// hung client holding a session.
const MAX_MACHINE_REQUESTS: usize = 64;
const MAX_PAGE_BYTES: usize = 16 * 1024 * 1024;
/// Largest download written to a file (an outing pass is a small PDF).
const MAX_DOWNLOAD_BYTES: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthStage {
    Idle,
    LoggingIn,
    AwaitingOtp { issued_at_unix_seconds: u64 },
}

#[derive(Debug, Clone)]
struct Credentials {
    username: Username,
    password: Password,
}

/// Mutable session data. Held behind a mutex that is never kept across an
/// `.await`, so fetchers can share one client.
#[derive(Debug)]
struct ClientState {
    session: SessionManager,
    auth_stage: AuthStage,
    /// Unix seconds of the last real password (+ OTP) login. Restoring or
    /// validating a session does not change it.
    logged_in_at: Option<u64>,
}

/// The CSRF token and registration number every authenticated POST needs.
struct AuthorizedRequest {
    csrf: String,
    registration_number: RegistrationNumber,
}

enum Jar {
    Default(Arc<ResettableJar>),
    Custom(Arc<dyn CookieStore>),
}

impl Jar {
    fn as_store(&self) -> &dyn CookieStore {
        match self {
            Self::Default(jar) => jar.as_ref(),
            Self::Custom(store) => store.as_ref(),
        }
    }
}

pub struct PageClient {
    transport: Arc<dyn Transport>,
    config: Arc<ErpConfig>,
    jar: Jar,
    clock: Arc<dyn ErpClock>,
    credentials: Option<Credentials>,
    state: Mutex<ClientState>,
    /// Serialises session validation so concurrent fetches on a restored
    /// session hit `/erp/content` once, not once each.
    validation: crate::sync::RwLock<()>,
    auth_flow_id: u64,
}

impl std::fmt::Debug for PageClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PageClient")
            .field("base_url", &self.config.base_url)
            .field("authenticated", &self.is_authenticated())
            .finish_non_exhaustive()
    }
}

/// Builds a [`PageClient`] for credentials, a saved session, or both.
#[derive(Default)]
pub struct PageClientBuilder {
    config: ErpConfig,
    transport: Option<Arc<dyn Transport>>,
    cookies: Option<Arc<dyn CookieStore>>,
    clock: Option<Arc<dyn ErpClock>>,
}

impl std::fmt::Debug for PageClientBuilder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PageClientBuilder")
            .field("config", &self.config)
            // Presence only: a transport's or cookie store's own `Debug`
            // may print the live session cookies it holds.
            .field("transport", &self.transport.is_some())
            .field("cookies", &self.cookies.is_some())
            .field("custom_clock", &self.clock.is_some())
            .finish()
    }
}

impl PageClientBuilder {
    pub fn config(mut self, config: ErpConfig) -> Self {
        self.config = config;
        self
    }

    /// Sends every hop through `transport` instead of the default one.
    pub fn transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = Some(transport);
        self
    }

    /// Keeps the session's cookies in `store` instead of a jar of its own.
    pub fn cookie_store(mut self, store: Arc<dyn CookieStore>) -> Self {
        self.cookies = Some(store);
        self
    }

    /// Uses `clock` for timestamps, cookie expiry and retry pauses instead of [`SystemClock`].
    pub fn clock(mut self, clock: Arc<dyn ErpClock>) -> Self {
        self.clock = Some(clock);
        self
    }

    fn build(self, credentials: Option<Credentials>) -> ErpResult<PageClient> {
        let config = self
            .config
            .validated()
            .map_err(ErpError::ConfigurationError)?;
        let clock: Arc<dyn ErpClock> = self.clock.unwrap_or_else(|| Arc::new(SystemClock));
        let jar = match self.cookies {
            Some(store) => Jar::Custom(store),
            None => Jar::Default(Arc::new(ResettableJar::with_clock(clock.clone()))),
        };
        let transport = match self.transport {
            Some(transport) => transport,
            None => default_transport(&config)?,
        };
        Ok(PageClient {
            transport,
            config: Arc::new(config),
            jar,
            clock,
            credentials,
            state: Mutex::new(ClientState {
                session: SessionManager::new(),
                auth_stage: AuthStage::Idle,
                logged_in_at: None,
            }),
            validation: crate::sync::RwLock::default(),
            auth_flow_id: 0,
        })
    }

    /// A client that can log in. The username is upper-cased, as ERP expects.
    pub fn with_credentials(self, username: Username, password: Password) -> ErpResult<PageClient> {
        self.build(Some(Credentials {
            username: username.to_uppercase(),
            password,
        }))
    }

    /// A client that resumes `state` and cannot log in by itself.
    ///
    /// A state carrying a CSRF token and registration number is trusted as
    /// signed in; if ERP disagrees, the first fetch fails with
    /// [`ErpError::SessionExpired`]. A bare cookie is checked against ERP
    /// on first use.
    pub fn with_session(self, state: &SessionState) -> ErpResult<PageClient> {
        let client = self.build(None)?;
        client.resume_session(state)?;
        Ok(client)
    }
}

impl PageClient {
    pub fn builder() -> PageClientBuilder {
        PageClientBuilder::default()
    }

    /// Replaces this client's clock (and its default cookie jar's clock, when
    /// no custom [`CookieStore`] was supplied).
    pub fn with_clock(mut self, clock: Arc<dyn ErpClock>) -> Self {
        if let Jar::Default(ref jar) = self.jar {
            jar.set_clock(clock.clone());
        }
        self.clock = clock;
        self
    }

    /// The clock this client uses for timestamps, cookie expiry and sleeps.
    pub fn clock(&self) -> &Arc<dyn ErpClock> {
        &self.clock
    }

    fn state(&self) -> MutexGuard<'_, ClientState> {
        // A panic while holding this lock cannot leave the plain data inside
        // half-updated in a way that matters, so recover instead of failing.
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn erp_url(&self) -> ErpResult<String> {
        let url = self.config.url("/erp");
        url_parts(&url)
            .map(|_| url.clone())
            .ok_or_else(|| ErpError::ConfigurationError(format!("invalid base URL: {url}")))
    }

    fn auth_log(&self, level: log::Level, stage: &str, message: impl AsRef<str>) {
        // Messages can carry a server-supplied error text: a control
        // character in it must not forge a log line.
        log::log!(
            target: AUTH,
            level,
            "auth.flow#{} {} {}",
            self.auth_flow_id,
            stage,
            log_safe(message.as_ref())
        );
    }

    /// Logs a request's method and URL without its query: download URLs
    /// carry the CSRF token there.
    fn log_request(context: &str, method: &str, url: &str) {
        let url = strip_query(url);
        info!(target: NETWORK, "request {context} {method} {url}");
    }

    /// Logs which cookies are present, never their values.
    fn log_cookie_names(&self, context: &str) {
        let names = self.cookie_header().map_or_default(|header| {
            parse_cookie_pairs(&header)
                .into_iter()
                // A custom store's header is not token-checked here: a
                // control character in a name must not forge a log line.
                .map(|(name, _)| log_safe(&name))
                .collect::<Vec<_>>()
                .join(",")
        });
        let external = self.state().session.external_cookie_header().is_some();
        info!(
            target: AUTH,
            "auth.flow#{} {context}: cookies=[{names}] external_header={external}",
            self.auth_flow_id
        );
    }

    fn reset_session_state(&self) {
        self.reset_auth_state();
        self.jar.as_store().clear();
    }

    /// [`Self::reset_session_state`] without touching the cookies.
    fn reset_auth_state(&self) {
        let mut state = self.state();
        state.session.clear();
        state.auth_stage = AuthStage::Idle;
        state.logged_in_at = None;
    }

    fn mark_session_expired(&self, context: &str, reason: &str) {
        self.reset_session_state();
        self.auth_log(
            log::Level::Warn,
            context,
            format!("session marked expired because {reason}"),
        );
    }

    /// Makes sure the session is signed in and returns what an
    /// authenticated form post needs.
    async fn authorize(&self, context: &str) -> ErpResult<AuthorizedRequest> {
        self.ensure_authenticated_session()
            .await?
            .ok_or(ErpError::SessionExpired)?;
        let state = self.state();
        let csrf = state
            .session
            .csrf_token()
            .ok_or_else(|| missing_csrf_error(context))?;
        let registration_number = state
            .session
            .registration_number()
            .cloned()
            .ok_or(ErpError::RegistrationParsingError)?;
        Ok(AuthorizedRequest {
            csrf,
            registration_number,
        })
    }

    /// Sends `request` and returns the response as it came, retrying once
    /// after a short pause when the connection fails or ERP answers with a
    /// 5xx. A timeout, or a 504 from the proxy giving up on ERP, is not
    /// retried: ERP is slow, and a second request only adds to its load.
    async fn send_retrying(&self, context: &str, request: &Request) -> ErpResult<HopResponse> {
        let retry = || async {
            self.clock.sleep(RETRY_DELAY).await;
            self.send_request(request.clone())
                .await
                .map_err(|error| send_error(&format!("{context}.retry"), error))
        };
        match self.send_request(request.clone()).await {
            Ok(response) if response.status < 500 || response.status == 504 => Ok(response),
            Ok(response) => {
                warn!(
                    target: NETWORK,
                    "{context}: ERP returned HTTP {}, retrying once", response.status
                );
                retry().await
            }
            Err(error) if error.is_timeout() => {
                warn!(target: NETWORK, "{context}: {error}");
                Err(slow_erp_error(context))
            }
            Err(error) if error.is_connect() => {
                warn!(target: NETWORK, "{context}: {error}, retrying once");
                retry().await
            }
            Err(error) => Err(send_error(&format!("{context}.send"), error)),
        }
    }

    /// What a signed-in request needs, validating a restored session
    /// first when it has not been checked yet. This never runs a
    /// password login; that is [`PageClient::login`]'s job.
    async fn signed(&self, context: &str) -> ErpResult<Signed> {
        let auth = self.authorize(context).await?;
        Ok(Signed {
            base_url: self.config.base_url.trim_end_matches('/').to_string(),
            csrf: auth.csrf,
            registration_number: auth.registration_number.to_string(),
        })
    }

    /// Read page `spec` for `query`: the arguments checked, then signed in if
    /// needed and fetched and parsed.
    pub async fn fetch<T>(&self, spec: &PageSpec<T>, query: &Query<'_>) -> ErpResult<T> {
        const LARGE_EMPTY_PAGE_BYTES: usize = 12 * 1024;
        let start = (spec.build)(query)?;
        let signed = self.signed(spec.name).await?;
        let (output, max_body_bytes) = self
            .run_measured(spec.name, start(signed, self.clock.now_unix()))
            .await?;
        if max_body_bytes >= LARGE_EMPTY_PAGE_BYTES && (spec.is_empty)(&output) {
            warn!(
                target: NETWORK,
                "{}: large ERP page ({max_body_bytes}B) parsed empty (possible ERP layout change)",
                spec.name
            );
        }
        Ok(output)
    }

    /// Incremental academic calendar fetch: reuses `cached_entries` for past months strictly
    /// before `current_ym` (`(year, month)` 1-12) and only asks ERP for current/future months
    /// (plus any past month absent from `cached_entries`).
    pub async fn fetch_academic_calendar_incremental(
        &self,
        semester: &str,
        cached_entries: Vec<page_proto::types::CalendarEntry>,
        current_ym: (u32, u32),
    ) -> ErpResult<page_proto::types::AcademicCalendarData> {
        let semester = page_proto::inputs::SemesterId::parse(semester)?;
        if !(1..=12).contains(&current_ym.1) {
            return Err(ErpError::ConfigurationError(format!(
                "current month must be 1-12, got {}",
                current_ym.1
            )));
        }
        let signed = self
            .signed(page_proto::spec::ACADEMIC_CALENDAR.name)
            .await?;
        let machine = page_proto::pages::AcademicCalendar::incremental(
            signed,
            semester,
            self.clock.now_unix(),
            cached_entries,
            current_ym,
        );
        self.run(page_proto::spec::ACADEMIC_CALENDAR.name, machine)
            .await
    }

    /// Runs a `page-proto` machine over the transport. Each request goes through
    /// [`Self::send_retrying`] (redirects followed, cookies kept), or once
    /// when the request says so; a dead session resets the session.
    async fn run<M: Machine>(&self, context: &str, machine: M) -> ErpResult<M::Output> {
        let (output, _) = self.run_measured(context, machine).await?;
        Ok(output)
    }

    async fn run_measured<M: Machine>(
        &self,
        context: &str,
        mut machine: M,
    ) -> ErpResult<(M::Output, usize)> {
        let mut step = machine.start();
        // The last answer's status: a ERP error after a 5xx resets the
        // session, as it always has; one the machine found in a page does
        // not.
        let mut last_status = 0;
        let mut max_body_bytes = 0usize;
        let mut requests = 0usize;
        loop {
            let request = match step {
                Step::Send(request) => request,
                Step::Done(Ok(output)) => return Ok((output, max_body_bytes)),
                Step::Done(Err(error)) => {
                    let expired = matches!(error, ErpError::SessionExpired)
                        || (matches!(error, ErpError::ErpServerError(_)) && last_status >= 500);
                    if expired {
                        self.mark_session_expired(context, &format!("ERP answered: {error}"));
                    } else {
                        warn!(target: NETWORK, "{context}: {error}");
                    }
                    return Err(error);
                }
            };
            requests += 1;
            if requests > MAX_MACHINE_REQUESTS {
                return Err(unavailable(context, "ERP request loop"));
            }
            let method = match request.method {
                Method::Get => "GET",
                Method::Post => "POST",
                Method::Head => "HEAD",
            };
            Self::log_request(&format!("{context}.send"), method, &request.url);
            let response = if request.retry {
                self.send_retrying(context, &request).await?
            } else {
                self.send_request(request)
                    .await
                    .map_err(|error| send_error(&format!("{context}.send"), error))?
            };
            last_status = response.status;
            let response = response
                .read_limited(MAX_PAGE_BYTES)
                .await
                .map_err(|error| send_error(&format!("{context}.body"), error))?;
            if response.status == 200 {
                max_body_bytes = max_body_bytes.max(response.body.len());
            }
            step = machine.feed(response);
        }
    }

    /// Sends a request with this session's cookies and follows redirects,
    /// storing every `Set-Cookie` along the way. Each hop goes through the
    /// [`Transport`] (shared between sessions, one warm connection pool), so
    /// cookies and the default headers are added here. An explicit `Cookie`
    /// header on the request wins over the jar for the first hop. Logs the
    /// answer: host, path, status, size when known and time, redirects
    /// included; or the failure.
    pub(super) async fn send_request(
        &self,
        request: Request,
    ) -> Result<HopResponse, TransportError> {
        self.send_to(request, None).await
    }

    /// Sends a single HTTP hop with this session's cookies without following redirects
    /// or mutating the cookie jar from `Set-Cookie` headers.
    pub(super) async fn send_single_hop(
        &self,
        request: Request,
    ) -> Result<HopResponse, TransportError> {
        let started = std::time::Instant::now();
        let place = log_place;
        let method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Head => "HEAD",
        };
        let (url, mut headers, body) = (request.url, request.headers, request.body);
        if !same_origin(&self.config.base_url, &url) {
            return Err(TransportError::Other(
                "refusing cross-origin ERP request".to_string(),
            ));
        }
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            && let Some(cookies) = self.jar.as_store().header_for(&url)
        {
            headers.push(("cookie".to_string(), cookies));
        }
        let hop = self.hop(method, url.clone(), headers, body)?;
        let response = match self.transport.send(hop).await {
            Ok(response) => response,
            Err(error) => {
                warn!(
                    target: NETWORK,
                    "failed {} {}ms: {error}",
                    place(&url),
                    started.elapsed().as_millis()
                );
                return Err(error);
            }
        };
        // A transport that followed a redirect itself (the app's) must not
        // hand back another origin's page as ERP's answer.
        if !same_origin(&self.config.base_url, &response.url) {
            return Err(TransportError::Other(
                "refusing cross-origin ERP response".to_string(),
            ));
        }
        let size = response
            .content_length()
            .map_or(String::new(), |bytes| format!(" {bytes}B"));
        info!(
            target: NETWORK,
            "response {} {}{size} {}ms",
            place(&response.url),
            response.status,
            started.elapsed().as_millis()
        );
        Ok(response)
    }

    /// [`Self::send_request`], each hop's body going to the file
    /// `download_to` when the transport can write it there.
    async fn send_to(
        &self,
        request: Request,
        download_to: Option<&std::path::Path>,
    ) -> Result<HopResponse, TransportError> {
        let started = std::time::Instant::now();
        let place = log_place;
        let mut method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Head => "HEAD",
        };
        let (mut url, mut headers, mut body) = (request.url, request.headers, request.body);
        // An explicit Cookie header (a restored/external session) is kept
        // across redirects unless the jar has since learned a cookie of the
        // same name (a rotation), which then wins, or a hop deletes that
        // name, which retires the explicit copy below.
        let mut explicit_cookie = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            .map(|(_, value)| value.clone());
        let mut hops = 0;
        loop {
            if !same_origin(&self.config.base_url, &url) {
                return Err(TransportError::Other(
                    "refusing cross-origin ERP request".to_string(),
                ));
            }
            if !headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("cookie"))
            {
                let jar_cookies = self.jar.as_store().header_for(&url);
                if let Some(cookies) =
                    merge_cookie_headers(explicit_cookie.as_deref(), jar_cookies.as_deref())
                {
                    headers.push(("cookie".to_string(), cookies));
                }
            }
            let mut hop = self.hop(method, url.clone(), headers, body)?;
            hop.download_to = download_to.map(std::path::Path::to_path_buf);
            let response = match self.transport.send(hop).await {
                Ok(response) => response,
                Err(error) => {
                    warn!(
                        target: NETWORK,
                        "failed {} {}ms: {error}",
                        place(&url),
                        started.elapsed().as_millis()
                    );
                    return Err(error);
                }
            };
            // As in `send_single_hop`: a redirect-following transport's
            // cross-origin answer (and its `Set-Cookie`s) is not ERP's.
            if !same_origin(&self.config.base_url, &response.url) {
                return Err(TransportError::Other(
                    "refusing cross-origin ERP response".to_string(),
                ));
            }
            let set_cookies: Vec<&str> = response
                .headers
                .iter()
                .filter(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
                .map(|(_, value)| value.as_str())
                .collect();
            if !set_cookies.is_empty() {
                // Scoped to the URL that answered, not the one asked for:
                // a redirect-following transport may have landed on
                // another path, whose default cookie path is its own.
                self.jar.as_store().set_cookies(&response.url, &set_cookies);
                // A deletion removes the cookie from the jar, so the merge
                // above would keep the explicit copy riding on the next hop
                // — resurrecting exactly what the server just ended (a
                // logout/session-expiry redirect). Retire those names.
                explicit_cookie = explicit_after_set_cookies(
                    explicit_cookie,
                    &set_cookies,
                    self.clock.now_unix(),
                );
            }

            // 307/308 would need the original body again; ERP only uses
            // 301/302/303, which continue as a GET (a HEAD stays a HEAD).
            let next = (matches!(response.status, 301..=303) && hops < MAX_REDIRECTS)
                .then(|| response.header("location"))
                .flatten()
                .and_then(|location| join_url(&url, location))
                // A cross-origin (or downgrading) redirect is handed back
                // unfollowed: following it would send this session's
                // request to a server-chosen target.
                .filter(|next| same_origin(&self.config.base_url, next));
            let Some(next) = next else {
                let size = response
                    .content_length()
                    .map_or(String::new(), |bytes| format!(" {bytes}B"));
                info!(
                    target: NETWORK,
                    "response {} {}{size} {}ms",
                    place(&response.url),
                    response.status,
                    started.elapsed().as_millis()
                );
                return Ok(response);
            };
            hops += 1;
            let method_next = if method == "HEAD" { "HEAD" } else { "GET" };
            (method, url, headers, body) = (method_next, next, Vec::new(), Vec::new());
        }
    }

    /// One [`Hop`]: `headers` (names in lower case), then the default
    /// headers they lack.
    fn hop(
        &self,
        method: &str,
        url: String,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> Result<Hop, TransportError> {
        // First value per name wins, and framing/host headers never come
        // from a request: a stray `Host` or `Content-Length` (a machine
        // echoing a server-supplied value, say) would desync the shared
        // connection pool or send the session to a virtual host the TLS
        // certificate never vouched for. The transport frames the body.
        let mut kept: Vec<(String, String)> = Vec::new();
        for (name, value) in headers {
            let name = name.to_ascii_lowercase();
            // A name that is not a token, or a value carrying controls,
            // would inject whole new headers into a transport that
            // concatenates them (reqwest refuses; the app's may not).
            // Fail closed instead of handing it on or dropping it
            // silently (a dropped Cookie is a mystery logout).
            let name_ok = !name.is_empty()
                && name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric()
                        || matches!(
                            byte,
                            b'!' | b'#'
                                | b'$'
                                | b'%'
                                | b'&'
                                | b'\''
                                | b'*'
                                | b'+'
                                | b'-'
                                | b'.'
                                | b'^'
                                | b'_'
                                | b'`'
                                | b'|'
                                | b'~'
                        )
                });
            let value_ok = value
                .bytes()
                .all(|byte| byte == b'\t' || (byte >= b' ' && byte != 0x7f));
            if !name_ok || !value_ok {
                return Err(TransportError::Other("bad header".to_string()));
            }
            if matches!(
                name.as_str(),
                "host" | "content-length" | "transfer-encoding" | "connection"
            ) || kept.iter().any(|(present, _)| *present == name)
            {
                continue;
            }
            kept.push((name, value));
        }
        for (name, value) in http::DEFAULT_HEADERS {
            if !kept.iter().any(|(present, _)| present == name) {
                kept.push((name.to_string(), value.to_string()));
            }
        }
        Ok(Hop {
            method: method.to_string(),
            url,
            headers: kept,
            body,
            timeout: self.config.request_timeout,
            connect_timeout: self.config.connect_timeout,
            download_to: None,
        })
    }

    /// Sends `request` (redirects followed, no retry) with its body going
    /// to the file `to`: the transport writes it there when it can (the
    /// app's), else it streams here. Returns the head, the body's first
    /// bytes and its size; the caller checks them and removes `to` when the
    /// answer is not the file. Nothing stays at `to` when sending fails.
    pub(super) async fn download(
        &self,
        context: &str,
        request: Request,
        to: &std::path::Path,
    ) -> ErpResult<(page_proto::http::Response, u64)> {
        let method = match request.method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Head => "HEAD",
        };
        Self::log_request(context, method, &request.url);
        // Never write through a symlink: the download would land wherever
        // it points, outside the path the caller chose.
        if std::fs::symlink_metadata(to).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(unavailable(context, "download path is a symlink"));
        }
        let result = async {
            let mut response = self
                .send_to(request, Some(to))
                .await
                .map_err(|error| send_error(&format!("{context}.send"), error))?;
            let mut head = response.head();
            let size = match response.saved_size() {
                Some(size) => {
                    // The transport's word is checked against the file: a
                    // short/missing/oversized file is not the download.
                    // Nor is a symlink swapped in after the check above:
                    // its target is not the path the caller chose, and
                    // `metadata`/`first_bytes` would follow it.
                    if std::fs::symlink_metadata(to).is_ok_and(|meta| meta.file_type().is_symlink())
                    {
                        Err::<(), _>(unavailable(context, "downloaded file is a symlink"))?;
                    }
                    let actual = std::fs::metadata(to)
                        .ok()
                        .filter(|meta| meta.is_file())
                        .map(|meta| meta.len());
                    if size > MAX_DOWNLOAD_BYTES || actual != Some(size) {
                        Err::<(), _>(unavailable(
                            context,
                            "downloaded file does not match its reported size",
                        ))?;
                    }
                    size
                }
                None => {
                    use std::io::Write;
                    let io =
                        |error: std::io::Error| network_error(&format!("{context}.file"), error);
                    let mut file = std::fs::File::create(to).map_err(io)?;
                    let mut size = 0u64;
                    while let Some(chunk) = response
                        .chunk()
                        .await
                        .map_err(|error| send_error(&format!("{context}.chunk"), error))?
                    {
                        size = size.saturating_add(chunk.len() as u64);
                        if size > MAX_DOWNLOAD_BYTES {
                            Err::<(), _>(unavailable(context, "download too large"))?;
                        }
                        file.write_all(&chunk).map_err(io)?;
                    }
                    file.sync_all().map_err(io)?;
                    size
                }
            };
            head.body = first_bytes(to, 8);
            Ok((head, size))
        }
        .await;
        if result.is_err()
            && let Err(error) = std::fs::remove_file(to)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            // The doc above promises nothing stays at `to`; if the
            // removal itself fails, say so instead of leaving a partial
            // download behind silently.
            warn!(target: NETWORK, "{context}: could not remove failed download: {error}");
        }
        result
    }

    // ---- session import / export ----------------------------------------

    /// Adds cookies from outside the client (saved session, WebView bridge,
    /// server request) and marks the session as needing validation. An
    /// empty header adds nothing and leaves the session as it is.
    pub fn import_cookie_header(&self, cookie: &str) -> ErpResult<()> {
        if cookie.trim().is_empty() {
            return Ok(());
        }
        let url = self.erp_url()?;
        let lines = cookie_lines(cookie)?;
        self.jar
            .as_store()
            .set_cookies(&url, &lines.iter().map(String::as_str).collect::<Vec<_>>());
        // Remember the normalised pairs, not the raw header: duplicates
        // and stray spacing in the raw text must not ride along when this
        // header is sent explicitly. (`Set-Cookie` attributes never get
        // this far — `cookie_lines` refuses them.)
        self.state()
            .session
            .set_external_cookie_header(lines.join("; "));
        Ok(())
    }

    /// The `Cookie` header this client would send to ERP.
    pub fn cookie_header(&self) -> Option<String> {
        self.erp_url()
            .ok()
            .and_then(|url| self.jar.as_store().header_for(&url))
    }

    /// Restores a session saved by [`Self::export_persisted_session`].
    ///
    /// When the snapshot carries the CSRF token and registration number the
    /// session is trusted as signed in straight away (no `/erp/content`
    /// round trip); if ERP has dropped it, the first fetch fails with
    /// [`ErpError::SessionExpired`]. Older snapshots with only cookies are
    /// validated on first use. A snapshot without cookies keeps the ones in
    /// the cookie store (one that outlives the client, as the app's).
    pub fn restore_persisted_session(&self, session: &PersistedErpSession) -> ErpResult<()> {
        // A saved session for another username must not be relabelled as
        // this client's on the next export. An empty username is a legacy
        // snapshot with no identity to check.
        if let Some(credentials) = &self.credentials
            && !session.username.trim().is_empty()
            && !session
                .username
                .trim()
                .eq_ignore_ascii_case(credentials.username.as_str())
        {
            self.auth_log(
                log::Level::Warn,
                "session.restore",
                "saved session belongs to a different username",
            );
            return Err(ErpError::ConfigurationError(
                "saved session belongs to a different username".into(),
            ));
        }
        self.auth_log(
            log::Level::Info,
            "session.restore",
            "restoring persisted session",
        );
        let snapshot = SessionState {
            cookies: session.cookies.clone().unwrap_or_default(),
            csrf_token: session.csrf_token.clone(),
            registration_number: session.registration_number.clone(),
            otp_issued_at: None,
            logged_in_at: session.logged_in_at,
        };
        self.resume(&snapshot, session.cookies.is_none())?;
        self.log_cookie_names("restore_session_snapshot");
        Ok(())
    }

    pub fn export_persisted_session(&self, saved_at_epoch_ms: u64) -> PersistedErpSession {
        let state = self.session_state();
        PersistedErpSession {
            username: self
                .credentials
                .as_ref()
                .map_or_default(|credentials| credentials.username.as_str().to_string()),
            saved_at_epoch_ms,
            cookies: (!state.cookies.is_empty()).then_some(state.cookies),
            csrf_token: state.csrf_token,
            registration_number: state.registration_number,
            logged_in_at: state.logged_in_at,
        }
    }

    /// A portable snapshot of this session for a stateless caller to keep.
    pub fn session_state(&self) -> SessionState {
        let cookies = self.cookie_header().unwrap_or_default();
        let state = self.state();
        SessionState {
            cookies,
            csrf_token: state.session.csrf_token(),
            registration_number: state
                .session
                .registration_number()
                .map(|number| number.as_str().to_string()),
            otp_issued_at: match state.auth_stage {
                AuthStage::AwaitingOtp {
                    issued_at_unix_seconds,
                } => Some(issued_at_unix_seconds),
                _ => None,
            },
            logged_in_at: state.logged_in_at,
        }
    }

    /// Replaces this client's session with `snapshot` (for example one the
    /// engine logged in for). With a CSRF token and registration number
    /// the session is trusted as signed in; with a pending OTP it waits for
    /// [`Self::submit_security_otp`]; with only cookies it is validated on
    /// first use.
    pub fn resume_session(&self, snapshot: &SessionState) -> ErpResult<()> {
        self.resume(snapshot, false)
    }

    /// [`Self::resume_session`]; with `keep_cookies`, the store's cookies
    /// stay and `snapshot.cookies` is not read.
    fn resume(&self, snapshot: &SessionState, keep_cookies: bool) -> ErpResult<()> {
        let registration_number = snapshot
            .registration_number
            .as_deref()
            .map(RegistrationNumber::parse)
            .transpose()?;
        if keep_cookies {
            self.reset_auth_state();
        } else {
            // Validate before resetting: a malformed snapshot must not
            // destroy the session this client already holds.
            if !snapshot.cookies.trim().is_empty() {
                cookie_lines(&snapshot.cookies)?;
            }
            self.reset_session_state();
            self.import_cookie_header(&snapshot.cookies)?;
        }
        // Read before the state lock: whether any cookie would actually
        // be sent to ERP for this snapshot.
        let has_cookies = self.cookie_header().is_some();
        let mut state = self.state();
        state.logged_in_at = snapshot.logged_in_at;
        let csrf = snapshot
            .csrf_token
            .clone()
            .filter(|token| !token.trim().is_empty());
        if let Some(csrf) = csrf {
            state.session.set_csrf_token(csrf);
        }
        if let Some(registration_number) = registration_number {
            state.session.set_registration_number(registration_number);
        }
        if let Some(issued_at_unix_seconds) = snapshot.otp_issued_at {
            state.session.set_cookie_external(false);
            state.auth_stage = AuthStage::AwaitingOtp {
                issued_at_unix_seconds,
            };
        } else if has_cookies
            && state.session.csrf_token().is_some()
            && state.session.registration_number().is_some()
        {
            // The snapshot's token as stored, not as written: a token the
            // session manager refused (whitespace/controls inside it)
            // proves nothing, and neither does a token with no cookie to
            // send it with — claiming signed-in then would only fail (and
            // wipe the session) on the first fetch.
            state.session.set_authenticated(true);
        } else if has_cookies {
            // Cookies nothing has proved yet (a bare cookie, a refused
            // token, or the store's own under `keep_cookies`): mark them
            // restored so the first use validates them with ERP instead
            // of reporting the session expired without ever asking. The
            // regno stays known either way.
            state.session.set_cookie_external(true);
        }
        Ok(())
    }

    /// Unix seconds of the last real login on this session, if known.
    pub fn logged_in_at(&self) -> Option<u64> {
        self.state().logged_in_at
    }

    /// Unix seconds at which the pending security OTP was issued, when a login waits for one.
    /// Unlike [`Self::session_state`] it reads no cookies.
    pub fn otp_issued_at(&self) -> Option<u64> {
        let stage = self.state().auth_stage;
        match stage {
            AuthStage::AwaitingOtp {
                issued_at_unix_seconds,
            } => Some(issued_at_unix_seconds),
            _ => None,
        }
    }

    // ---- simple accessors ------------------------------------------------

    pub fn is_authenticated(&self) -> bool {
        self.state().session.is_authenticated()
    }

    pub fn registration_number(&self) -> ErpResult<String> {
        self.state()
            .session
            .registration_number()
            .map(|number| number.as_str().to_string())
            .ok_or(ErpError::RegistrationParsingError)
    }

    /// The raw `Cookie` header bytes. With `check`, fails unless signed in.
    pub fn cookie_bytes(&self, check: bool) -> ErpResult<Vec<u8>> {
        if check && !self.is_authenticated() {
            return Err(ErpError::SessionExpired);
        }
        let header = self.cookie_header().unwrap_or_default();
        if check && header.is_empty() {
            // Signed in on paper but with no cookie to send is not a
            // usable session; an empty header must not pass the check.
            return Err(ErpError::SessionExpired);
        }
        Ok(header.into_bytes())
    }

    #[cfg(all(test, feature = "reqwest"))]
    fn set_registration_number_for_test(&self, value: &str) {
        if let Ok(number) = RegistrationNumber::parse(value) {
            self.state().session.set_registration_number(number);
        }
    }
}

/// An imported `Cookie` header as normalised `name=value` lines: the same
/// token rule and caps the jar applies to `Set-Cookie` (128 cookies,
/// 4096 name+value bytes), because the external header is sent explicitly
/// and would otherwise bypass both. A repeated name keeps its last value,
/// as the jar's replacement does; keeping both would let the server read
/// the stale first one while the jar holds the fresh last one.
fn cookie_lines(cookie: &str) -> ErpResult<Vec<String>> {
    let invalid = || ErpError::ConfigurationError("invalid cookie header".to_string());
    if cookie.len() > 512 * 1024 {
        return Err(invalid());
    }
    // A `Set-Cookie` string is not a `Cookie` header. `parse_cookie_pairs`
    // drops its attributes, which would silently reinterpret e.g.
    // `JSESSIONID=; Domain=evil.example; Path=/` as an empty JSESSIONID —
    // clearing the very session being resumed — instead of refusing it.
    // The names are the ones `page_proto::http::cookie_pairs` drops as
    // attributes; a cookie under one of them could never survive that
    // parse anyway, so refusing it here loses nothing real.
    let has_attribute = cookie.split(';').any(|part| {
        let name = part.trim().split('=').next().unwrap_or("").trim();
        matches!(
            name.to_ascii_lowercase().as_str(),
            "path"
                | "domain"
                | "expires"
                | "max-age"
                | "secure"
                | "httponly"
                | "samesite"
                | "priority"
                | "partitioned"
        )
    });
    if has_attribute {
        return Err(invalid());
    }
    let pairs = parse_cookie_pairs(cookie);
    if pairs.is_empty()
        || pairs.iter().any(|(name, value)| {
            name.len() + value.len() > 4096
                || !name.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric()
                        || matches!(
                            byte,
                            b'!' | b'#'
                                | b'$'
                                | b'%'
                                | b'&'
                                | b'\''
                                | b'*'
                                | b'+'
                                | b'-'
                                | b'.'
                                | b'^'
                                | b'_'
                                | b'`'
                                | b'|'
                                | b'~'
                        )
                })
                || value.bytes().any(|byte| byte < 0x20 || byte == 0x7f)
        })
    {
        return Err(invalid());
    }
    let mut seen = std::collections::HashSet::new();
    let mut lines: Vec<String> = pairs
        .into_iter()
        .rev()
        .filter(|(name, _)| seen.insert(name.clone()))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if lines.len() > 128 {
        return Err(invalid());
    }
    lines.reverse();
    Ok(lines)
}

/// The `Cookie` header for one hop: the request's explicit cookies, minus
/// any the jar has since learned under the same name (a rotation wins, for
/// every cookie in the header, not just the first), then the jar's.
fn merge_cookie_headers(explicit: Option<&str>, jar: Option<&str>) -> Option<String> {
    let Some(explicit) = explicit else {
        return jar.map(str::to_string);
    };
    // A repeated explicit name keeps its last value, as `cookie_lines`
    // does: sending both would let the server read the stale first one.
    let mut seen = std::collections::HashSet::new();
    let mut pairs: Vec<(String, String)> = parse_cookie_pairs(explicit)
        .into_iter()
        .rev()
        .filter(|(name, _)| seen.insert(name.clone()))
        .collect();
    pairs.reverse();
    let Some(jar) = jar else {
        return (!pairs.is_empty()).then(|| {
            pairs
                .into_iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; ")
        });
    };
    let jar_names: Vec<String> = parse_cookie_pairs(jar)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let kept: Vec<String> = pairs
        .into_iter()
        .filter(|(name, _)| !jar_names.contains(name))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    if kept.is_empty() {
        Some(jar.to_string())
    } else {
        Some(format!("{}; {jar}", kept.join("; ")))
    }
}

/// The explicit header after a hop's `Set-Cookie`s: names the hop deleted
/// are retired from it, so the next hop's merge cannot resurrect them from
/// the explicit copy now that the jar no longer holds them. A live re-set
/// of the same name in the same hop is the jar's to supply, as a rotation.
fn explicit_after_set_cookies(
    explicit: Option<String>,
    set_cookies: &[&str],
    now: u64,
) -> Option<String> {
    let explicit = explicit?;
    let deleted: Vec<&str> = set_cookies
        .iter()
        .filter_map(|line| deleted_cookie_name(line, now))
        .collect();
    if deleted.is_empty() {
        return Some(explicit);
    }
    let kept: Vec<String> = parse_cookie_pairs(&explicit)
        .into_iter()
        .filter(|(name, _)| !deleted.contains(&name.as_str()))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

/// `text` with control characters replaced, for logs: server- or
/// transport-supplied text must not forge a log line.
fn log_safe(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

/// `url` without its userinfo, query or fragment (download URLs carry the
/// CSRF token in the query; a redirect target could carry one in the
/// fragment, or a password in the userinfo), for logs and `Debug`.
pub(super) fn strip_query(url: &str) -> String {
    let bare = url.split(['?', '#']).next().unwrap_or(url);
    let stripped = match bare.split_once("://") {
        Some((scheme, rest)) => match rest.split_once('/') {
            Some((authority, path)) => {
                let host = authority
                    .rsplit_once('@')
                    .map_or(authority, |(_, host)| host);
                format!("{scheme}://{host}/{path}")
            }
            None => {
                let host = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
                format!("{scheme}://{host}")
            }
        },
        // A scheme-relative URL still carries userinfo in its authority.
        None => match bare.strip_prefix("//") {
            Some(rest) => match rest.split_once('/') {
                Some((authority, path)) => {
                    let host = authority
                        .rsplit_once('@')
                        .map_or(authority, |(_, host)| host);
                    format!("//{host}/{path}")
                }
                None => {
                    let host = rest.rsplit_once('@').map_or(rest, |(_, host)| host);
                    format!("//{host}")
                }
            },
            None => bare.to_string(),
        },
    };
    // This lands in logs and `Debug`: a control character in a
    // transport-supplied URL must not forge a log line.
    log_safe(&stripped)
}

/// `host` + path of `url` for logs: no query, fragment or userinfo, and
/// no control characters a transport-supplied URL could forge a log line
/// with.
fn log_place(url: &str) -> String {
    log_safe(&url_parts(url).map_or_else(String::new, |(_, host, path)| format!("{host}{path}")))
}

/// The origin of `url` as `(scheme, authority)`, default ports removed.
/// Strict on purpose: a WHATWG transport reads `\` as a path separator and
/// strips tabs/newlines, so `https://evil.example\@portal.example/` dials
/// `evil.example` while a lenient split sees `portal.example` as the host
/// after the `@`. Userinfo, backslashes, whitespace/controls and a
/// non-numeric or out-of-range port are refused outright, so the authority
/// compared here is the one the transport will dial.
fn origin(url: &str) -> Option<(String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if !matches!(scheme.as_str(), "http" | "https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty()
        || authority.contains('@')
        || authority
            .bytes()
            .any(|byte| byte <= b' ' || byte == 0x7f || byte == b'\\')
    {
        return None;
    }
    let (host, port) = match authority.strip_prefix('[') {
        Some(v6) => {
            let (host, after) = v6.split_once(']')?;
            if host.is_empty()
                || !host
                    .bytes()
                    .all(|byte| byte.is_ascii_hexdigit() || matches!(byte, b':' | b'.'))
            {
                return None;
            }
            let port = match after {
                "" => None,
                _ => Some(after.strip_prefix(':')?),
            };
            (format!("[{}]", host.to_ascii_lowercase()), port)
        }
        None => {
            if !authority.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b':')
            }) {
                return None;
            }
            match authority.rsplit_once(':') {
                Some((host, port)) => {
                    if host.contains(':') {
                        return None;
                    }
                    (host.to_ascii_lowercase(), Some(port))
                }
                None => (authority.to_ascii_lowercase(), None),
            }
        }
    };
    if host.is_empty() || host.starts_with(['.', '-']) || host.ends_with(['.', '-']) {
        return None;
    }
    let port = match port {
        None => None,
        Some(port) => {
            if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
                return None;
            }
            let port: u32 = port.parse().ok()?;
            if !(1..=65_535).contains(&port) {
                return None;
            }
            // A default port (however zero-padded) is no port.
            let default = if scheme == "https" { 443 } else { 80 };
            (port != default).then_some(port)
        }
    };
    let authority = match port {
        Some(port) => format!("{host}:{port}"),
        None => host,
    };
    Some((scheme, authority))
}

/// Whether `url` may be requested with this session: the configured origin,
/// or its HTTPS upgrade. Anything else is a server-chosen redirect target
/// (SSRF / cookie leak) and is never followed.
fn same_origin(base: &str, url: &str) -> bool {
    match (origin(base), origin(url)) {
        (Some((base_scheme, base_authority)), Some((scheme, authority))) => {
            authority == base_authority
                && (scheme == base_scheme || (base_scheme == "http" && scheme == "https"))
        }
        _ => false,
    }
}

fn network_error(context: &str, error: impl std::fmt::Display) -> ErpError {
    // These errors carry the URL but never headers or bodies.
    error!(target: NETWORK, "{context}: {error}");
    ErpError::NetworkError
}

fn slow_erp_error(context: &str) -> ErpError {
    unavailable(context, "ERP took too long to answer")
}

fn unavailable(context: &str, reason: &str) -> ErpError {
    error!(target: NETWORK, "{context}: {reason}");
    ErpError::ErpUnavailable(reason.to_string())
}

/// A request that got no answer. A timeout is ERP being slow; anything
/// else may be the phone's own connection.
fn send_error(context: &str, error: TransportError) -> ErpError {
    // The error never carries the URL (its query can hold the CSRF token);
    // the context says which request it was.
    if error.is_timeout() {
        warn!(target: NETWORK, "{context}: {error}");
        return slow_erp_error(context);
    }
    network_error(context, error)
}

/// Up to `count` bytes from the start of the file at `path`.
fn first_bytes(path: &std::path::Path, count: u64) -> Vec<u8> {
    use std::io::Read;
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a short or failed read leaves the bytes read so far, which is all this needs"
        )]
        let _ = file.take(count).read_to_end(&mut bytes);
    }
    bytes
}

fn missing_csrf_error(context: &str) -> ErpError {
    warn!(target: AUTH, "{context}: CSRF token is missing, session needs validation");
    ErpError::SessionExpired
}

/// The transport a client gets when none is given: reqwest on a shared
/// pool, with the `reqwest` feature.
pub fn default_transport(config: &ErpConfig) -> ErpResult<Arc<dyn Transport>> {
    #[cfg(feature = "reqwest")]
    return Ok(Arc::new(transport::Reqwest(http::shared_client(config)?)));
    #[cfg(not(feature = "reqwest"))]
    {
        let _ = config;
        Err(ErpError::ConfigurationError(
            "no HTTP transport: set one, or build page-client with `reqwest`".into(),
        ))
    }
}

/// Against a mock ERP over reqwest, so with the `reqwest` feature (on in
/// `cargo test --workspace`).
#[cfg(all(test, feature = "reqwest"))]
mod tests;

#[cfg(test)]
mod clock_tests {
    use std::collections::VecDeque;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use super::*;
    use crate::clock::ErpClock;
    use crate::spec::{ATTENDANCE, Query};

    struct FakeClock {
        now: AtomicU64,
        sleeps: Mutex<Vec<Duration>>,
    }

    impl FakeClock {
        fn new(now: u64) -> Arc<Self> {
            Arc::new(Self {
                now: AtomicU64::new(now),
                sleeps: Mutex::new(Vec::new()),
            })
        }

        fn advance_secs(&self, secs: u64) {
            self.now.fetch_add(secs, Ordering::SeqCst);
        }

        fn sleeps(&self) -> Vec<Duration> {
            self.sleeps.lock().unwrap().clone()
        }
    }

    impl ErpClock for FakeClock {
        fn now_unix(&self) -> u64 {
            self.now.load(Ordering::SeqCst)
        }

        fn sleep(&self, dur: Duration) -> Pin<Box<dyn Future<Output = ()> + Send>> {
            self.sleeps.lock().unwrap().push(dur);
            self.now.fetch_add(dur.as_secs(), Ordering::SeqCst);
            Box::pin(async {})
        }
    }

    #[derive(Debug)]
    struct QueueTransport {
        responses: Mutex<VecDeque<HopResponse>>,
    }

    impl QueueTransport {
        fn new(responses: Vec<HopResponse>) -> Arc<Self> {
            Arc::new(Self {
                responses: Mutex::new(responses.into()),
            })
        }
    }

    impl Transport for QueueTransport {
        fn send(&self, _hop: Hop) -> HopFuture<'_> {
            let resp = self
                .responses
                .lock()
                .unwrap()
                .pop_front()
                .expect("queued response");
            Box::pin(async move { Ok(resp) })
        }
    }

    #[tokio::test]
    async fn fake_clock_drives_page_update_time_cookie_expiry_and_retry_sleep() {
        let clock = FakeClock::new(1_800_000_000);
        let attendance_html = r#"<table><tr><th>h</th></tr>
<tr><td>1</td><td>PC</td><td>Maths</td><td>MAT1001</td><td>Dr X</td><td>10</td><td>12</td><td>83%</td><td>0</td><td>-</td>
<td><a onclick="javascript:processViewAttendanceDetail('AP2026','22BCE0001','AP2026001','ETH');">view</a></td></tr></table>"#;
        let transport = QueueTransport::new(vec![
            HopResponse::whole(
                503,
                Vec::new(),
                "https://portal.example/erp/processViewStudentAttendance".into(),
                Vec::new(),
            ),
            HopResponse::whole(
                200,
                vec![(
                    "Set-Cookie".into(),
                    "SHORT=v1; Path=/erp; Max-Age=60".into(),
                )],
                "https://portal.example/erp/processViewStudentAttendance".into(),
                attendance_html.as_bytes().to_vec(),
            ),
        ]);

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
            .unwrap()
            .with_clock(clock.clone());

        assert_eq!(client.clock().now_unix(), 1_800_000_000);

        let data = client
            .fetch(&ATTENDANCE, &Query::for_semester("AP2026"))
            .await
            .unwrap();
        assert_eq!(data.update_time, 1_800_000_000);
        assert_eq!(data.records.len(), 1);
        assert_eq!(clock.sleeps(), vec![RETRY_DELAY]);
        assert!(client.cookie_header().unwrap().contains("SHORT=v1"));

        // Advancing the fake clock expires the cookie without real waiting.
        clock.advance_secs(60);
        assert!(!client.cookie_header().unwrap().contains("SHORT=v1"));
    }

    #[test]
    fn imported_cookie_header_dedupes_and_is_capped() {
        assert_eq!(
            cookie_lines("JSESSIONID=stale; A=1; JSESSIONID=fresh").unwrap(),
            vec!["A=1".to_string(), "JSESSIONID=fresh".to_string()]
        );
        let many = (0..129)
            .map(|n| format!("C{n}=v"))
            .collect::<Vec<_>>()
            .join("; ");
        assert!(cookie_lines(&many).is_err());
        assert!(cookie_lines(&format!("A={}", "x".repeat(4096))).is_err());
        // A `Set-Cookie` string, attributes and all, is refused rather
        // than reinterpreted as the cookies it names.
        for set_cookie in [
            "JSESSIONID=; Domain=evil.example; Path=/",
            "JSESSIONID=abc; Path=/erp",
            "JSESSIONID=abc; Secure; HttpOnly",
            "JSESSIONID=abc; max-age=0",
        ] {
            assert!(cookie_lines(set_cookie).is_err(), "{set_cookie}");
        }
    }

    #[test]
    fn a_rotated_cookie_wins_wherever_it_sits_in_the_explicit_header() {
        // The rotated name is second in the explicit header: the stale
        // copy must not be sent alongside the jar's fresh one.
        assert_eq!(
            merge_cookie_headers(
                Some("SERVERID=s1; JSESSIONID=stale"),
                Some("JSESSIONID=fresh"),
            )
            .as_deref(),
            Some("SERVERID=s1; JSESSIONID=fresh")
        );
        assert_eq!(
            merge_cookie_headers(Some("JSESSIONID=stale"), Some("JSESSIONID=fresh")).as_deref(),
            Some("JSESSIONID=fresh")
        );
        assert_eq!(
            merge_cookie_headers(Some("A=1"), None).as_deref(),
            Some("A=1")
        );
        // A repeated explicit name keeps only its last value.
        assert_eq!(
            merge_cookie_headers(Some("JSESSIONID=stale; JSESSIONID=fresh"), None).as_deref(),
            Some("JSESSIONID=fresh")
        );
        assert_eq!(
            merge_cookie_headers(None, Some("A=1")).as_deref(),
            Some("A=1")
        );
        assert_eq!(
            strip_query("https://portal.example/erp/x?a=1#tok"),
            "https://portal.example/erp/x"
        );
        assert_eq!(
            strip_query("https://portal.example/erp/x#tok"),
            "https://portal.example/erp/x"
        );
        // Userinfo (a password) never reaches a log or `Debug` either.
        assert_eq!(
            strip_query("https://user:pw@portal.example/erp/x?a=1"),
            "https://portal.example/erp/x"
        );
        assert!(!strip_query("https://portal.example/erp/x\nforged").contains('\n'));
    }

    #[test]
    fn a_deleted_cookie_is_retired_from_the_explicit_header() {
        let now = 1_800_000_000;
        // Max-Age=0 and a past Expires both retire the explicit copy, so
        // the redirect hop after a logout/session-expiry deletion cannot
        // resurrect it now that the jar no longer holds the name.
        assert_eq!(
            explicit_after_set_cookies(
                Some("SERVERID=s1; JSESSIONID=stale".into()),
                &["JSESSIONID=; Path=/erp; Max-Age=0"],
                now,
            )
            .as_deref(),
            Some("SERVERID=s1")
        );
        assert_eq!(
            explicit_after_set_cookies(
                Some("JSESSIONID=stale".into()),
                &["JSESSIONID=; Path=/erp; Expires=Thu, 01 Jan 1970 00:00:00 GMT"],
                now,
            ),
            None
        );
        // A live re-set (Max-Age wins over a past Expires) retires nothing:
        // the jar's fresh value wins the merge by name as before.
        assert_eq!(
            explicit_after_set_cookies(
                Some("JSESSIONID=stale".into()),
                &["JSESSIONID=fresh; Path=/erp; Max-Age=60; Expires=Thu, 01 Jan 1970 00:00:00 GMT"],
                now,
            )
            .as_deref(),
            Some("JSESSIONID=stale")
        );
        assert_eq!(
            merge_cookie_headers(
                explicit_after_set_cookies(
                    Some("JSESSIONID=stale".into()),
                    &["JSESSIONID=; Path=/erp; Max-Age=0"],
                    now,
                )
                .as_deref(),
                None,
            ),
            None
        );
    }

    #[test]
    fn origin_refuses_what_a_whatwg_transport_would_read_differently() {
        let base = "https://portal.example";
        assert!(same_origin(base, "https://portal.example/erp/content"));
        assert!(same_origin(base, "https://portal.example:0443/erp"));
        // Backslash is a path separator to the transport: this dials
        // evil.example, whatever the `@` suggests.
        assert!(!same_origin(
            base,
            "https://evil.example\\@portal.example/erp"
        ));
        assert!(!same_origin(base, "https://user@portal.example/erp"));
        assert!(!same_origin(base, "https://portal.example:99999/erp"));
        assert!(!same_origin(base, "https://portal.example:abc/erp"));
        assert!(!same_origin(base, "https://portal.example\t/erp"));
        assert!(!same_origin(base, "http://portal.example/erp"));
        assert!(same_origin(
            "http://portal.example",
            "https://portal.example/erp"
        ));
    }

    #[tokio::test]
    async fn cross_origin_redirect_is_returned_unfollowed() {
        let transport = QueueTransport::new(vec![HopResponse::whole(
            302,
            vec![("Location".into(), "https://evil.example/erp/content".into())],
            "https://portal.example/erp/content".into(),
            Vec::new(),
        )]);
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example/".into(),
                ..ErpConfig::default()
            })
            .transport(transport)
            .with_session(&SessionState {
                cookies: "JSESSIONID=abc".into(),
                csrf_token: Some("csrf".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        let response = client
            .send_request(Request::get("https://portal.example/erp/content"))
            .await
            .unwrap();
        assert_eq!(response.status, 302);
        // A direct cross-origin request is refused outright.
        assert!(
            client
                .send_request(Request::get("http://127.0.0.1/admin"))
                .await
                .is_err()
        );
    }

    #[test]
    fn resume_keeps_regno_while_otp_pending_and_ignores_empty_csrf() {
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(QueueTransport::new(Vec::new()))
            .with_session(&SessionState {
                cookies: "JSESSIONID=abc".into(),
                csrf_token: Some(String::new()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: Some(42),
                logged_in_at: None,
            })
            .unwrap();
        assert_eq!(client.registration_number().unwrap(), "22BCE0001");
        assert_eq!(client.otp_issued_at(), Some(42));
        assert!(!client.is_authenticated());
        // An imported header may not plant cookies via Set-Cookie attributes.
        assert!(
            client
                .import_cookie_header("JSESSIONID=; Domain=evil.example; Path=/")
                .is_err()
        );
    }

    #[test]
    fn resume_never_claims_signed_in_without_a_usable_token_and_cookie() {
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(QueueTransport::new(Vec::new()))
            .with_session(&SessionState {
                cookies: String::new(),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        // A token and regno with no cookie to send them with is not a
        // signed-in session, and there is nothing to validate either.
        assert!(!client.is_authenticated());
        assert!(!client.state().session.is_cookie_external());

        // A token the session manager refuses leaves the cookies to be
        // validated on first use, not a dead session.
        client
            .resume_session(&SessionState {
                cookies: "JSESSIONID=abc".into(),
                csrf_token: Some("not a token".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        assert!(!client.is_authenticated());
        assert!(client.state().session.is_cookie_external());
        assert_eq!(client.cookie_header().as_deref(), Some("JSESSIONID=abc"));
    }

    #[tokio::test]
    async fn fake_clock_drives_logged_in_at_and_otp_resend_fallback() {
        let clock = FakeClock::new(1_850_000_000);
        let content_html = r#"<html><input name="_csrf" value="csrf-2">
<input type="hidden" name="authorizedIDX" value="22BCE0001"></html>"#;
        let transport = QueueTransport::new(vec![
            // resend_security_otp response with no Date header -> falls back to fake clock
            HopResponse::whole(
                200,
                Vec::new(),
                "https://portal.example/erp/resendSecurityOtp".into(),
                br#"{"status":"SENT"}"#.to_vec(),
            ),
            // submit_security_otp landing directly on /erp/content
            HopResponse::whole(
                200,
                Vec::new(),
                "https://portal.example/erp/content".into(),
                content_html.as_bytes().to_vec(),
            ),
        ]);

        let mut client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(transport)
            .clock(clock.clone())
            .with_session(&SessionState {
                cookies: "JSESSIONID=otp".into(),
                csrf_token: Some("csrf-otp".into()),
                registration_number: None,
                otp_issued_at: Some(1_849_999_900),
                logged_in_at: None,
            })
            .unwrap();

        let resent_at = client.resend_security_otp().await.unwrap();
        assert_eq!(resent_at, 1_850_000_000);

        clock.advance_secs(15);
        client.submit_security_otp("123456").await.unwrap();
        assert_eq!(client.logged_in_at(), Some(1_850_000_015));
    }

    #[test]
    fn restore_without_cookies_or_csrf_validates_the_store_on_first_use() {
        // A snapshot with no cookies of its own and no CSRF/regno trio:
        // the store's cookies are the session, so they must be marked
        // restored (validated on first use), not reported expired unseen.
        let store = Arc::new(ResettableJar::default());
        store.add_cookie_str("JSESSIONID=live; Path=/erp", "https://portal.example/erp");
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(QueueTransport::new(Vec::new()))
            .cookie_store(store)
            .with_credentials(
                Username::parse("22bce0001").unwrap(),
                Password::parse("secret").unwrap(),
            )
            .unwrap();
        client
            .restore_persisted_session(&PersistedErpSession {
                username: "22BCE0001".into(),
                saved_at_epoch_ms: 0,
                cookies: None,
                csrf_token: None,
                registration_number: None,
                logged_in_at: None,
            })
            .unwrap();
        assert!(!client.is_authenticated());
        assert!(client.state().session.is_cookie_external());
        assert_eq!(client.cookie_header().as_deref(), Some("JSESSIONID=live"));
    }

    #[test]
    fn restore_rejects_another_usernames_saved_session() {
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(QueueTransport::new(Vec::new()))
            .with_credentials(
                Username::parse("22bce0001").unwrap(),
                Password::parse("secret").unwrap(),
            )
            .unwrap();
        let result = client.restore_persisted_session(&PersistedErpSession {
            username: "21BCE9999".into(),
            saved_at_epoch_ms: 0,
            cookies: Some("JSESSIONID=other".into()),
            csrf_token: Some("csrf-1".into()),
            registration_number: Some("21BCE9999".into()),
            logged_in_at: None,
        });
        assert!(matches!(result, Err(ErpError::ConfigurationError(_))));
        // Nothing was imported or relabelled.
        assert_eq!(client.cookie_header(), None);
        assert!(!client.is_authenticated());
    }

    #[tokio::test]
    async fn incremental_calendar_rejects_a_month_outside_1_to_12() {
        let client = PageClient::builder()
            .config(ErpConfig {
                base_url: "https://portal.example".into(),
                ..ErpConfig::default()
            })
            .transport(QueueTransport::new(Vec::new()))
            .with_session(&SessionState {
                cookies: "JSESSIONID=abc".into(),
                csrf_token: Some("csrf-1".into()),
                registration_number: Some("22BCE0001".into()),
                otp_issued_at: None,
                logged_in_at: None,
            })
            .unwrap();
        let result = client
            .fetch_academic_calendar_incremental("AP2026", Vec::new(), (2026, 13))
            .await;
        assert!(matches!(result, Err(ErpError::ConfigurationError(_))));
    }
}
