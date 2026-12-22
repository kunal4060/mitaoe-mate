//! Convex RPC dispatch (`public`, `signed`, `jwt`, `account`, `device`), timeouts,
//! client initialization and error mapping.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::FutureExt;
use futures::future::{Either, select};
use mmate_shared::device_sig;
use serde_json::{Value, json};
use tracing::{info, warn};

use super::{Backend, Kind};
use crate::Core;
use crate::device::EdgeError;
use convex_client::{CallError, ConvexClient, Served};
use mmate_domain::policy::problem::CoreError;
use mmate_domain::policy::server_code::ServerCode;

/// How long a call may take; engine-backed calls ([`is_engine_path`]) get [`ENGINE_TIMEOUT`].
const TIMEOUT: Duration = Duration::from_secs(15);
/// The engine talks to ERP behind these Convex actions (Convex gives up at 32 s).
const ENGINE_TIMEOUT: Duration = Duration::from_secs(35);

fn is_engine_path(path: &str) -> bool {
    matches!(
        path,
        "sessions:answer" | "account:saveCredentials" | "app:login"
    )
}

/// `{ code, error }` from what a function threw, in the edge's words.
pub(super) fn edge_error(path: &str, error: CallError) -> EdgeError {
    match error {
        CallError::Closed => EdgeError::Offline,
        CallError::Message(message) => {
            let missing = message.contains("Could not find public function");
            // Never log the message text, not even its first line: a
            // validator or function error can quote the arguments on that
            // same line, and they may hold credentials.
            warn!(path, missing, "server failed");
            EdgeError::Status {
                code: if missing {
                    ServerCode::NotFound
                } else {
                    ServerCode::ServerError
                },
                message: "Something went wrong talking to MITAOE Mate. Try again in a moment."
                    .into(),
            }
        }
        CallError::Convex { message: _, data } => {
            let text = |key| data.get(key).and_then(Value::as_str).map(str::to_string);
            let code =
                text("code").map_or(ServerCode::ServerError, |code| ServerCode::parse(&code));
            // Only the contract's `error` text is shown to the student,
            // bounded like the proof refusal. The raw Convex message is
            // never the fallback: like the `Message` branch above, it can
            // quote the arguments (a saved password, say) back onto the
            // screen, and an empty `error` must not blank the error out.
            let message: String = text("error")
                .filter(|error| !error.trim().is_empty())
                .unwrap_or_default()
                .trim()
                .chars()
                .take(500)
                .collect();
            let message = if message.is_empty() {
                "Something went wrong talking to MITAOE Mate. Try again in a moment.".into()
            } else {
                message
            };
            // These answer the phone's own state (an expired JWT, a removed phone, the demo):
            // the caller handles them. Any other code is worth a look. The
            // server's message text is never logged: it can quote arguments.
            if matches!(
                code,
                ServerCode::Unauthenticated
                    | ServerCode::DeviceRemoved
                    | ServerCode::DemoUnavailable
            ) {
                info!(path, code = code.as_str(), "server refused");
            } else {
                warn!(path, code = code.as_str(), "server refused");
            }
            EdgeError::Status { code, message }
        }
    }
}

/// `work`, or `CallError::Closed` once `timeout` passed on `clock`.
async fn within<T>(
    clock: &dyn crate::runtime::Clock,
    timeout: Duration,
    work: impl Future<Output = Result<T, CallError>>,
) -> Result<T, CallError> {
    let work = std::pin::pin!(work);
    let ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
    let late = std::pin::pin!(clock.sleep(ms));
    match select(work, late).await {
        Either::Left((done, _)) => done,
        Either::Right(_) => Err(CallError::Closed),
    }
}

/// `args` (an object) with the flow added.
fn with_flow(flow: &str, mut args: Value) -> Value {
    crate::json_set(&mut args, "flow", json!(flow));
    args
}

impl Core {
    /// The client, made on first use for the server; None before Kotlin set a network or when no
    /// server URL is configured.
    pub(crate) fn backend(&self) -> Result<Arc<dyn Backend>, EdgeError> {
        self.backend_for_server(None)
    }

    /// [`Self::backend`], refusing when the configured server no longer
    /// names `expected`: the check and capturing (or creating) the client
    /// happen under the one state lock a server switch also takes to drop
    /// the old client, so a switch either landed first (refused here) or
    /// lands after (and closes the captured old client) — the call never
    /// goes to a client created for the new server.
    fn backend_for_server(&self, expected: Option<&str>) -> Result<Arc<dyn Backend>, EdgeError> {
        let mut state = self.shared.backend_state();
        if let Some(backend) = &state.backend {
            // A client created for another server (a switch wrote the new
            // server but has not dropped this client yet, or the caller
            // read the new server first) is not the expected server's
            // client. A test double names no server and serves any.
            if let Some(expected) = expected
                && state
                    .backend_server
                    .as_deref()
                    .is_some_and(|server| !super::auth::same_server(server, expected))
            {
                return Err(EdgeError::Offline);
            }
            return Ok(backend.clone());
        }
        let Some(server) = self.configured_server() else {
            return Err(EdgeError::Offline);
        };
        // Creating the client is the dangerous step: after a switch it
        // would be the new server's client, so only create it for the
        // server the call is bound to.
        if let Some(expected) = expected
            && !super::auth::same_server(&server, expected)
        {
            return Err(EdgeError::Offline);
        }
        #[cfg(test)]
        if let Some(fake) = crate::test_edge::backend_for(&server) {
            state.backend = Some(fake.clone());
            state.backend_server = Some(server);
            return Ok(fake);
        }
        let network = self.shared.convex.clone().ok_or_else(|| {
            warn!("no convex network set");
            EdgeError::Offline
        })?;
        let shared = Arc::downgrade(&self.shared);
        let client = ConvexClient::new(&server, network, move || {
            if let Some(shared) = shared.upgrade() {
                shared.on_socket_auth_error();
            }
        });
        state.backend = Some(client.clone());
        state.backend_server = Some(server);
        Ok(client)
    }

    /// Runs `path` with `args` (an object) and the flow; no auth beyond what the client holds.
    pub(super) async fn run(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        // Queries go without it: identical reads then share the client's subscription (a
        // watched query is answered locally) and the server's cache. The flow is still logged.
        let args = if kind == Kind::Query {
            args
        } else {
            with_flow(flow, args)
        };
        self.send(flow, kind, path, args).await
    }

    /// [`Self::run`] on a backend the caller already holds (and set auth on):
    /// a server switch between setting that auth and dispatch must not send
    /// the call on the new server's socket under whatever identity it holds.
    pub(super) async fn run_on(
        &self,
        backend: &Arc<dyn Backend>,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        let args = if kind == Kind::Query {
            args
        } else {
            with_flow(flow, args)
        };
        self.send_on(backend.clone(), flow, kind, path, args).await
    }

    /// Runs `path` with `args` as they are, logged in `flow`.
    async fn send(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        let backend = self.backend().map_err(|_| CallError::Closed)?;
        self.send_on(backend, flow, kind, path, args).await
    }

    async fn send_on(
        &self,
        backend: Arc<dyn Backend>,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, CallError> {
        let timeout = if is_engine_path(path) {
            ENGINE_TIMEOUT
        } else {
            TIMEOUT
        };
        let started = Instant::now();
        let (answer, served) = within(
            self.shared.runtime.clock().as_ref(),
            timeout,
            backend.run(kind, path, args).map(Ok),
        )
        .await
        .unwrap_or_else(|late| (Err(late), Served::Server));
        // Parsed, never the raw server string: an unknown code is logged, so
        // it must collapse to the token-shaped form `ServerCode` keeps.
        let outcome = match &answer {
            Ok(_) => "ok".to_string(),
            Err(CallError::Closed) => "offline".to_string(),
            Err(CallError::Message(_)) => "failed".to_string(),
            Err(CallError::Convex { data, .. }) => {
                data.get("code").and_then(Value::as_str).map_or_else(
                    || "refused".to_string(),
                    |code| ServerCode::parse(code).as_str().to_string(),
                )
            }
        };
        let ms = started.elapsed().as_millis() as u64;
        // `served = Local`: a live watch held the answer (Convex never saw this read), so a
        // query's flow is traced here, never in its arguments, which would split the cache.
        info!(
            flow,
            path,
            ?kind,
            ?served,
            ms,
            outcome = outcome.as_str(),
            "server call"
        );
        answer
    }

    /// A `public` function. These take no `flow` (their arguments are `{}`), so it is only
    /// logged.
    pub(crate) async fn public_call(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, EdgeError> {
        self.send(flow, kind, path, args)
            .await
            .map_err(|error| edge_error(path, error))
    }

    /// A `jwt` function with the JWT already set (or none), never getting one: for calls
    /// [`Core::identity`] makes itself.
    pub(crate) async fn jwt_call(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, EdgeError> {
        self.run(flow, kind, path, args)
            .await
            .map_err(|error| edge_error(path, error))
    }

    /// A `signed` function: `payload` as JSON text, signed with this install's key over
    /// `CALL /<path>`. A `stale_time` answer sets the clock offset from its `serverTime` and
    /// retries once. Test-only: production callers must name the server they mean
    /// ([`Self::signed_call_on_server`]), so this unbound form does not ship.
    #[cfg(test)]
    pub(crate) async fn signed_call(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        payload: &Value,
    ) -> Result<Value, EdgeError> {
        self.signed_call_expected(flow, kind, path, payload, None)
            .await
    }

    /// A `signed` call bound to `server`: the signature does not name
    /// a host, so the signed envelope must only ever reach the server it
    /// was meant for — sent to another, it could be replayed to this one
    /// inside its time window. A switch landing before the backend is
    /// captured refuses the call instead of creating the new server's
    /// client for it.
    pub(crate) async fn signed_call_on_server(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        payload: &Value,
        server: &str,
    ) -> Result<Value, EdgeError> {
        self.signed_call_expected(flow, kind, path, payload, Some(server))
            .await
    }

    async fn signed_call_expected(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        payload: &Value,
        expected: Option<&str>,
    ) -> Result<Value, EdgeError> {
        let text = payload.to_string();
        // One backend for both attempts: a server switch during the
        // `stale_time` retry must not re-send this signed payload (a proved
        // ticket, say) to the new server.
        let backend = self.backend_for_server(expected)?;
        let mut retried = false;
        loop {
            let device = self.device();
            let time = self.shared.unix_now().saturating_add(device.clock_offset);
            let (Some(key), Some(sig)) = (
                device_sig::public_key(device.seed.expose()),
                device_sig::sign(
                    device.seed.expose(),
                    "CALL",
                    &format!("/{path}"),
                    time,
                    text.as_bytes(),
                ),
            ) else {
                // Never send an unsigned/empty-key call and let the server's
                // refusal masquerade as a server verdict on this install.
                warn!(path, "device key unusable: signed call not sent");
                return Err(EdgeError::Status {
                    code: ServerCode::IdentityFailed,
                    message: "This phone's server identity is damaged. Sign in again.".into(),
                });
            };
            let signed = json!({
                "key": key,
                "time": time,
                "sig": sig,
            });
            let args = json!({ "signed": signed, "payload": text });
            match self.run_on(&backend, flow, kind, path, args).await {
                Err(CallError::Convex { data, .. })
                    if !retried
                        && data
                            .get("code")
                            .and_then(Value::as_str)
                            .map(ServerCode::parse)
                            == Some(ServerCode::StaleTime) =>
                {
                    let server_time = data.get("serverTime").and_then(Value::as_i64);
                    // The edge answered seconds; a Convex function may answer ms.
                    let server_time =
                        server_time.map(|t| if t > 10_000_000_000 { t / 1000 } else { t });
                    let now = self.shared.unix_now();
                    // No (or an absurd) `serverTime`: keep the offset we
                    // have rather than resetting a good one to zero, or
                    // persisting a poisoned one every later signed call and
                    // JWT expiry check would trust, on a malformed refusal.
                    // 2020..2100 still fixes a phone clock set years off.
                    if let Some(server_time) =
                        server_time.filter(|t| (1_577_836_800..4_102_444_800).contains(t))
                    {
                        let offset = server_time.saturating_sub(now);
                        info!(offset, "clock offset from the server");
                        self.set_clock_offset(offset);
                    }
                    retried = true;
                }
                answer => return answer.map_err(|error| edge_error(path, error)),
            }
        }
    }

    /// A `jwt` function as the signed-in student (or, signed out, as this install's last one).
    /// Without a JWT it gets one ([`Self::identity`]), proving who the student is only when
    /// `ask` (a call nobody started never proves, and is `ConsentDenied`, which callers take as
    /// "not now"); `action` names it in the logs. Until the student shares their registration
    /// number it is `RegnoNotShared` (with `ask`, they are asked first). A JWT the server turns down is renewed once.
    /// The outer error is the phone's (not signed in, the proof), the inner one the server's.
    pub(crate) async fn account_call(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        action: &str,
        ask: bool,
        args: Value,
    ) -> Result<Result<Value, EdgeError>, CoreError> {
        let start_gen = self.shared.backend_state().auth.stamp().generation;
        for attempt in 0..2 {
            // The server these arguments are meant for, read before the
            // identity is taken: a switch writes the new server before its
            // handler bumps the generation, so the generation check below
            // alone cannot tell a client created for the new server from
            // the one the identity was taken on.
            let server = self.forwarding_server();
            let stamp = match self.ensure_identity(flow, action, ask).await {
                Ok(stamp) => stamp,
                Err(CoreError::ConsentDenied) => {
                    let removed = self.shared.backend_state().auth.removed_since(start_gen);
                    if let Some(message) = removed {
                        return Ok(Err(EdgeError::Status {
                            code: ServerCode::DeviceRemoved,
                            message,
                        }));
                    }
                    return Err(CoreError::ConsentDenied);
                }
                Err(error) => return Err(error),
            };
            // The identity changed while it was being taken (student or
            // server switch, sign-out, removal): these arguments were meant
            // for the earlier identity, so never dispatch them under the new
            // one. The caller retries as whoever is signed in now. The
            // backend is captured before the check and dispatched on
            // directly: a server switch after the check closes that client
            // instead of the call landing on the new server's socket (with
            // whatever it carries, e.g. a saved password) under no identity
            // or the new one.
            let backend = self
                .backend_for_server(Some(&server))
                .map_err(|_| CoreError::Offline)?;
            if self.shared.backend_state().auth.stamp().generation != stamp.generation
                || !super::auth::same_server(&self.forwarding_server(), &server)
            {
                info!(path, gen = stamp.generation, "identity changed: call not sent");
                return Err(CoreError::Offline);
            }
            let answer = self.run_on(&backend, flow, kind, path, args.clone()).await;
            let code = match &answer {
                Err(CallError::Convex { data, .. }) => data
                    .get("code")
                    .and_then(Value::as_str)
                    .map(ServerCode::parse),
                _ => None,
            };
            match code {
                Some(ServerCode::Unauthenticated) if attempt == 0 => {
                    info!(path, jwt_epoch = stamp.jwt_epoch, "jwt refused: renewing");
                    self.on_jwt_rejected(Some(stamp.jwt_epoch));
                }
                Some(ServerCode::Unauthenticated) => {
                    // Renewed once and still refused: drop that JWT too, so
                    // the next call does not start from a known-rejected one.
                    info!(
                        path,
                        jwt_epoch = stamp.jwt_epoch,
                        "jwt refused again: dropping"
                    );
                    self.on_jwt_rejected(Some(stamp.jwt_epoch));
                    return Ok(answer.map_err(|error| edge_error(path, error)));
                }
                Some(ServerCode::DeviceRemoved) => {
                    warn!(path, gen = stamp.generation, "this install was removed on the server");
                    self.on_device_removed(stamp.generation);
                    return Ok(answer.map_err(|error| edge_error(path, error)));
                }
                _ => return Ok(answer.map_err(|error| edge_error(path, error))),
            }
        }
        Err(CoreError::Offline)
    }

    /// [`Self::account_call`] that never proves: with no identity yet it is the server's
    /// `unauthenticated`.
    pub(crate) async fn device_call(
        &self,
        flow: &str,
        kind: Kind,
        path: &str,
        args: Value,
    ) -> Result<Value, EdgeError> {
        match self.account_call(flow, kind, path, path, false, args).await {
            Ok(answer) => answer,
            Err(CoreError::ConsentDenied | CoreError::NotSignedIn | CoreError::RegnoNotShared) => {
                Err(EdgeError::Status {
                    code: ServerCode::Unauthenticated,
                    message:
                        "Your account hasn't been verified on this phone yet. Open the app and try again."
                            .into(),
                })
            }
            Err(CoreError::Offline) => Err(EdgeError::Offline),
            Err(error) => Err(EdgeError::Status {
                code: ServerCode::IdentityFailed,
                message: error.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
