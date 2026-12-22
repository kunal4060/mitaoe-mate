//! Server identity driver: JWT and refresh lifecycle over [`super::auth::AuthMachine`],
//! kept sign-outs (`server_last_student.json`) and background proofs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, warn};

use super::auth::{self, Blocked, Effect, Grant, Stamp, Step, StepInput};
use super::rpc::edge_error;
use super::{Backend, Kind};
use crate::Core;
use crate::device::EdgeError;
use vmate_domain::foundations::secret::SecretString;
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::server_code::ServerCode;

/// A JWT this close to its end is renewed first.
pub(super) const RENEW_AHEAD_MS: i64 = 60_000;
/// How long a proof someone started may take, the ticket to the verdict: the verifier may queue
/// it for a minute before it starts (keeping the socket alive, sending nothing).
pub(crate) const PROOF_BUDGET: Duration = Duration::from_secs(150);

/// A refresh token set aside to sign out with ([`KeptSignOut`]). The name is from when only a
/// switch to another student kept one.
pub(crate) const KEPT_SIGN_OUT: &str = "server_last_student.json";

/// The student this install holds a server identity for, and the refresh token `auth:token`
/// handed it (empty since `renew`, which needs none).
// shortcut: `token` is kept only so files from older apps still parse; drop it with the server's
// refresh tokens, 30 days after the release that renews with the signature.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Refresh {
    pub(crate) server: String,
    pub(crate) token: SecretString,
    pub(crate) regno: String,
}

/// On-disk JSON shape of [`Refresh`] inside `device.json` and `server_last_student.json`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredRefresh {
    pub(crate) server: String,
    pub(crate) token: String,
    pub(crate) regno: String,
}

impl From<StoredRefresh> for Refresh {
    fn from(stored: StoredRefresh) -> Self {
        Self {
            server: stored.server,
            token: SecretString::from(stored.token),
            regno: stored.regno,
        }
    }
}

impl From<&Refresh> for StoredRefresh {
    fn from(refresh: &Refresh) -> Self {
        Self {
            server: refresh.server.clone(),
            token: refresh.token.expose().to_owned(),
            regno: refresh.regno.clone(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Issued {
    jwt: String,
    jwt_expires_at: i64,
    #[serde(default)]
    refresh_token: Option<String>,
    regno: String,
}

/// [`KEPT_SIGN_OUT`] in memory: a refresh token set aside at a switch to another student, a server
/// sign-out sent offline or the registration number no longer shared, kept until the server
/// signed this install out with it ([`Core::send_kept_sign_out`]).
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct KeptSignOut {
    pub(crate) refresh: Refresh,
    /// The other phones on the account come off it too (Server's "Sign out everywhere").
    pub(crate) everywhere: bool,
}

/// On-disk JSON shape of [`KEPT_SIGN_OUT`]. Older versions wrote the [`StoredRefresh`] alone,
/// which reads as `everywhere: false`; `kept_sign_out_format_roundtrips` pins it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StoredKeptSignOut {
    #[serde(flatten)]
    pub(crate) refresh: StoredRefresh,
    #[serde(default)]
    pub(crate) everywhere: bool,
}

impl From<StoredKeptSignOut> for KeptSignOut {
    fn from(stored: StoredKeptSignOut) -> Self {
        Self {
            refresh: Refresh::from(stored.refresh),
            everywhere: stored.everywhere,
        }
    }
}

impl From<&KeptSignOut> for StoredKeptSignOut {
    fn from(kept: &KeptSignOut) -> Self {
        Self {
            refresh: StoredRefresh::from(&kept.refresh),
            everywhere: kept.everywhere,
        }
    }
}

/// What [`Core::send_kept_sign_out`] left behind.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum KeptAfter {
    /// Nothing kept: sent, or refused as signed out already.
    Nothing,
    /// Still kept for the next call, for `regno`; `offline` when the sign-out
    /// could not be completed (server unreached, or its answer unusable), so
    /// a new identity for the same student must wait for it.
    Kept { regno: String, offline: bool },
}

/// Restores the socket's auth to the identity now held when dropped, so a
/// kept sign-out cancelled (or panicking) mid-call never leaves the socket
/// authenticated as the student being signed out. The next identity check
/// would otherwise see a ready JWT and never re-set the socket auth.
struct RestoreSocketAuth<'a> {
    core: &'a Core,
    backend: Arc<dyn Backend>,
}

impl Drop for RestoreSocketAuth<'_> {
    fn drop(&mut self) {
        // Only on the backend still current: a server switch during the
        // sign-out replaced (and closed) this one, and the identity now
        // held belongs to the new server — its JWT must never be set on
        // the old server's socket.
        let restore = {
            let state = self.core.shared.backend_state();
            state
                .backend
                .as_ref()
                .is_some_and(|held| Arc::ptr_eq(held, &self.backend))
                .then(|| {
                    state
                        .auth
                        .socket_jwt()
                        .map(|t| t.expose().to_owned())
                })
        };
        if let Some(restore) = restore {
            self.backend.set_auth(restore);
        }
    }
}

/// Whether a sign-out failed because there is nothing left to sign out of.
pub(crate) fn signed_out_already(error: &EdgeError) -> bool {
    matches!(error, EdgeError::Status { code, .. } if code.is_signed_out_already())
}

/// Whether a kept sign-out failed transiently (server unreached or faulting),
/// so a new identity for the same student must wait: sent later, the kept
/// sign-out would sign the whole install out from under that identity.
fn kept_sign_out_transient(error: &EdgeError) -> bool {
    matches!(
        error,
        EdgeError::Offline
            | EdgeError::Status {
                code: ServerCode::ServerError | ServerCode::Unknown(_),
                ..
            }
    )
}

impl Core {
    /// The signed-in student's registration number, upper case; None signed out.
    pub(crate) async fn signed_in_regno(&self) -> Option<String> {
        let slot = self.current().ok()?;
        let session = slot.read().await;
        // A restored or restarted session that hasn't loaded a page yet knows it from the saved
        // account (in memory or on disk).
        let regno = session.client.registration_number().ok();
        regno
            .or_else(|| session.account.registration_number.clone())
            .or_else(|| {
                self.read_account()
                    .filter(|saved| {
                        // An empty username on both sides is no match at all:
                        // it would lend a saved regno to whoever this is.
                        !saved.username.trim().is_empty()
                            && saved
                                .username
                                .eq_ignore_ascii_case(&session.account.username)
                    })
                    .and_then(|saved| saved.registration_number)
            })
            .or_else(|| crate::demo::is(&session.account).then(|| session.account.username.clone()))
            .map(|regno| regno.trim().to_ascii_uppercase())
            .filter(|regno| !regno.is_empty())
    }

    /// Runs the side effects emitted by [`auth::AuthMachine`] outside the state lock, coalescing
    /// consecutive `SaveRefresh` + `SaveJwt` effects into a single atomic write of `device.json`.
    pub(super) fn run_effects(&self, effects: Vec<Effect>) {
        // Effects run outside the state lock, so a sign-out, student switch
        // or server change on another thread can land between a transition
        // and its effects. Every effect is therefore checked against the
        // identity now held: a save/set naming a superseded identity is
        // dropped (it must not resurrect it on disk or on the socket after
        // the sign-out cleared it), and a clear is dropped once a newer
        // identity is ready (it must not wipe that one).
        let ready = || self.shared.backend_state().auth.ready_jwt();
        let mut pending_refresh: Option<Option<Refresh>> = None;
        let mut pending_jwt: Option<Option<super::Jwt>> = None;
        let flush_device = |refresh: &mut Option<Option<Refresh>>,
                            jwt: &mut Option<Option<super::Jwt>>| {
            let (refresh, jwt) = (refresh.take(), jwt.take());
            if refresh.is_none() && jwt.is_none() {
                return;
            }
            let current = ready();
            let names_current = |server: &str, regno: &str| {
                current.as_ref().is_some_and(|held| {
                    auth::same_server(&held.server, server)
                        && held.regno.eq_ignore_ascii_case(regno)
                })
            };
            let saves_match = match (&refresh, &jwt) {
                (Some(Some(r)), _) if !names_current(&r.server, &r.regno) => false,
                (_, Some(Some(j)))
                    if !names_current(&j.server, &j.regno)
                        || current.as_ref().is_none_or(|held| held.token != j.token) =>
                {
                    false
                }
                _ => true,
            };
            let only_clears =
                matches!(refresh, Some(None) | None) && matches!(jwt, Some(None) | None);
            if !saves_match || (only_clears && current.is_some()) {
                info!("stale identity effects dropped");
                return;
            }
            match (refresh, jwt) {
                (Some(r), Some(j)) => self.keep_refresh_and_jwt(r, j),
                (Some(r), None) => self.keep_refresh(r),
                (None, Some(j)) => self.keep_jwt(j),
                (None, None) => {}
            }
        };
        for effect in effects {
            match effect {
                Effect::SaveRefresh(refresh) => {
                    pending_refresh = Some(refresh);
                }
                Effect::SaveJwt(jwt) => {
                    pending_jwt = Some(jwt);
                }
                other => {
                    flush_device(&mut pending_refresh, &mut pending_jwt);
                    match other {
                        Effect::SetSocketAuth(Some(token)) => {
                            // Captured first, then rechecked: a server switch
                            // either replaced the backend (pointer mismatch)
                            // or cleared the phase, and either way the old
                            // JWT never lands on the new server's socket.
                            if let Ok(backend) = self.backend() {
                                let still_current = {
                                    let state = self.shared.backend_state();
                                    state.auth.socket_jwt().as_ref() == Some(&token)
                                        && state.backend.as_ref().is_some_and(|held| {
                                            std::sync::Arc::ptr_eq(held, &backend)
                                        })
                                };
                                if still_current {
                                    backend.set_auth(Some(token.expose().to_owned()));
                                } else {
                                    info!("stale socket auth dropped");
                                }
                            }
                        }
                        Effect::SetSocketAuth(None) => {
                            if ready().is_none()
                                && let Some(backend) = self.shared.backend_state().backend.clone()
                            {
                                backend.set_auth(None);
                            }
                        }
                        Effect::KeepSignOut(kept, epoch) => {
                            // A delayed keep-aside must not overwrite a newer
                            // student's kept sign-out: any identity transition
                            // since the set-aside (a new identity issued, then
                            // set aside in turn, leaving none ready) bumped
                            // the epoch, and the file now holds that newer
                            // sign-out. `ready()` alone cannot tell the two
                            // apart once the newer student signed out, and the
                            // generation cannot either (a refresh keeps it).
                            if self.shared.backend_state().auth.stamp().jwt_epoch == epoch {
                                self.write(KEPT_SIGN_OUT, &StoredKeptSignOut::from(&kept));
                            } else {
                                info!("stale kept sign-out dropped");
                            }
                        }
                        Effect::ForgetForwarding(epoch) => {
                            // Same guard: a delayed removal must not delete
                            // forwarding a newer student set up after signing
                            // out again (none ready, epoch moved on).
                            let current = {
                                let state = self.shared.backend_state();
                                state.auth.ready_jwt().is_none()
                                    && state.auth.stamp().jwt_epoch == epoch
                            };
                            if current {
                                self.forget_any_forwarding();
                            }
                        }
                        Effect::ClearSocketAuth(epoch) => {
                            // Epoch-guarded like the rest: a delayed clear
                            // landing after a newer identity was issued and
                            // dropped again (none ready) must not take the
                            // socket auth a kept sign-out just set, or a
                            // newer student's, down with it.
                            let backend = {
                                let state = self.shared.backend_state();
                                (state.auth.ready_jwt().is_none()
                                    && state.auth.stamp().jwt_epoch == epoch)
                                    .then(|| state.backend.clone())
                                    .flatten()
                            };
                            if let Some(backend) = backend {
                                backend.set_auth(None);
                            }
                        }
                        Effect::ClearSavedJwt(epoch) => {
                            let current = {
                                let state = self.shared.backend_state();
                                state.auth.ready_jwt().is_none()
                                    && state.auth.stamp().jwt_epoch == epoch
                            };
                            if current {
                                self.keep_jwt(None);
                            } else {
                                info!("stale saved-jwt clear dropped");
                            }
                        }
                        Effect::ClearSavedIdentity(epoch) => {
                            // The refresh record is the one a ready-check
                            // cannot protect: a newer identity whose JWT was
                            // dropped again has none ready, and its saved
                            // refresh marker must survive this delayed clear.
                            let current = {
                                let state = self.shared.backend_state();
                                state.auth.ready_jwt().is_none()
                                    && state.auth.stamp().jwt_epoch == epoch
                            };
                            if current {
                                self.keep_refresh_and_jwt(None, None);
                            } else {
                                info!("stale identity clear dropped");
                            }
                        }
                        Effect::SaveRefresh(_) | Effect::SaveJwt(_) => {}
                    }
                }
            }
        }
        flush_device(&mut pending_refresh, &mut pending_jwt);
        self.shared.identity_may_have_changed();
    }

    /// Makes sure the client goes with a live JWT for the signed-in student, returning the
    /// [`Stamp`] it ran under so callers can ignore stale errors from an earlier identity.
    pub(super) async fn ensure_identity(
        &self,
        flow: &str,
        action: &str,
        ask: bool,
    ) -> Result<Stamp, CoreError> {
        self.identity_within(flow, action, ask.then_some(PROOF_BUDGET), false)
            .await
            .map(|(stamp, _)| stamp)
    }

    /// Makes sure the client goes with a live JWT for the signed-in student, getting one from
    /// the first source that works: the demo account, the kept refresh token, a ticket proved
    /// earlier whose answer was lost, then (only when
    /// `ask`) a proof. A proof runs only once the server turned the others down, never because
    /// it couldn't be reached. One at a time, so a refresh token
    /// is never used twice. A new one first leaves the addresses queued to be left: a leave
    /// queued by a sign-in over another student waits for this phone's next identity.
    pub(crate) async fn identity(
        &self,
        flow: &str,
        action: &str,
        ask: bool,
    ) -> Result<(), CoreError> {
        self.ensure_identity(flow, action, ask).await.map(drop)
    }

    /// [`Self::identity`], proving within `prove` when it must (None: never); returns
    /// `(stamp, got_new_jwt)`. With `background_only`, returns `Ok((stamp, false))` without
    /// network traffic whenever a usable identity or grant already exists.
    pub(crate) async fn identity_within(
        &self,
        flow: &str,
        action: &str,
        prove: Option<Duration>,
        background_only: bool,
    ) -> Result<(Stamp, bool), CoreError> {
        let (stamp, taken) = self
            .take_identity(flow, action, prove, background_only)
            .await?;
        if taken {
            self.leave_queued(flow).await;
            self.semester_to_server(flow).await;
        }
        Ok((stamp, taken))
    }

    /// Unix ms on the server's clock, as the JWT's expiry is: a phone set minutes off would
    /// otherwise renew on every call, or hold on to an expired JWT.
    pub(super) fn server_now_ms(&self) -> i64 {
        self.server_now().saturating_mul(1000)
    }

    async fn take_identity(
        &self,
        flow: &str,
        action: &str,
        prove: Option<Duration>,
        background_only: bool,
    ) -> Result<(Stamp, bool), CoreError> {
        // Before the turn: the sheet may wait on the student, and nothing names them until
        // they said Share. A background run or a call nobody started never asks.
        let may_ask = prove.is_some() && !background_only;
        let asked_for = self.signed_in_regno().await;
        self.regno_allowed(flow, asked_for.as_deref(), may_ask)
            .await?;
        let _turn = self.shared.identity_turn.lock().await;
        // Another student may have signed in while this one waited (including with an unknown
        // regno), or the same student may have stopped sharing: recheck unasked either way,
        // so a revoked Share never still proves or renews from the earlier check.
        let regno = self.signed_in_regno().await;
        self.regno_allowed(flow, regno.as_deref(), false).await?;
        let server = self.forwarding_server();
        if background_only {
            let Some(regno_str) = regno.as_deref() else {
                return Ok((self.shared.backend_state().auth.stamp(), false));
            };
            let refresh = self.device().refresh;
            let now_ms = self.server_now_ms();
            let state = self.shared.backend_state();
            if regno_str.eq_ignore_ascii_case(crate::demo::USERNAME)
                || state.auth.has_usable_identity(
                    &server,
                    Some(regno_str),
                    refresh.as_ref(),
                    now_ms,
                )
            {
                return Ok((state.auth.stamp(), false));
            }
        }
        // Refresh refused, then a proof and its ticket.
        for _ in 0..3 {
            let now_ms = self.server_now_ms();
            let device = self.device();
            let (step, effects) = {
                let mut state = self.shared.backend_state();
                state.auth.next_step(&StepInput {
                    server: &server,
                    regno: regno.as_deref(),
                    refresh: device.refresh.as_ref(),
                    saved_jwt: device.jwt.as_ref(),
                    allow_proof: prove.is_some(),
                    now_ms,
                })
            };
            self.run_effects(effects);
            let grant = match step {
                Step::Ready(stamp) => return Ok((stamp, false)),
                Step::Blocked(Blocked::NotSignedIn) => {
                    info!(action, signed_in = false, "no identity: not proving");
                    return Err(CoreError::NotSignedIn);
                }
                Step::Blocked(Blocked::ConsentDenied) => {
                    info!(
                        action,
                        signed_in = regno.is_some(),
                        "no identity: not proving"
                    );
                    return Err(CoreError::ConsentDenied);
                }
                Step::FetchToken(grant) => grant,
            };
            // The identity turn does not stop a server switch, a student
            // switch (`set_aside_identity`) or a device removal landing
            // while a proof / `auth:token` is in flight: all bump the
            // generation (a switch also changes the configured server).
            // Never send a ticket to, or adopt a JWT from, the old
            // server/student after that — the socket it would be set on
            // may already be the new server's. The baseline is taken
            // before the kept sign-out below, not after it: a switch
            // landing during that call must still read as stale.
            let generation = self.shared.backend_state().auth.stamp().generation;
            let stale = |core: &Self| {
                core.shared.backend_state().auth.stamp().generation != generation
                    || !auth::same_server(&core.forwarding_server(), &server)
            };
            if stale(self) {
                info!(action, "identity changed while taking it: not adopting");
                return Err(CoreError::Offline);
            }
            // A sign-out kept aside goes first: sent after a new identity of the same student,
            // it would take that identity's refresh tokens with it (the server signs the whole
            // install out). While the server can't be reached, no new identity either; any
            // other failure doesn't hold the student up.
            if let KeptAfter::Kept {
                regno: kept,
                offline: true,
            } = self.send_kept_sign_out_in_turn(flow).await
                && regno.as_deref() == Some(kept.as_str())
            {
                info!(action, "a kept sign-out waits for the server: not proving");
                return Err(CoreError::Offline);
            }
            if stale(self) {
                info!(action, "identity changed while taking it: not adopting");
                return Err(CoreError::Offline);
            }
            let source = grant.kind();
            // Who `auth:token` must answer for: never adopt (or save) an
            // identity issued for another student.
            let expected_regno = match &grant {
                Grant::Refresh(refresh) => refresh.regno.clone(),
                _ => regno
                    .clone()
                    .unwrap_or_else(|| crate::demo::USERNAME.into()),
            };
            let payload = match grant {
                Grant::Demo => json!({ "demo": true, "device": self.device_info() }),
                // The signature names the install; the regno makes sure it is still this student's.
                Grant::Refresh(refresh) => json!({ "renew": true, "regno": refresh.regno }),
                Grant::Proof => {
                    let (Some(budget), Some(regno)) = (prove, regno.as_deref()) else {
                        return Err(CoreError::ConsentDenied);
                    };
                    // The proof burns whoever is signed into VTOP now and
                    // the ticket is filed under `regno`: if another student
                    // signed in since the regno was read, proving would
                    // burn their session for this student's ticket.
                    if self.signed_in_regno().await.as_deref() != Some(regno) {
                        info!(action, "student changed before proving: not proving");
                        return Err(CoreError::Offline);
                    }
                    info!(action, "no identity: proving");
                    // Boxed so the TLS prover state machine does not bloat every account_call/sign_out future on the stack.
                    let ticket = Box::pin(self.prove_account(flow, budget)).await?;
                    if stale(self) {
                        info!(action, "identity changed while proving: ticket dropped");
                        return Err(CoreError::Offline);
                    }
                    let now_ms = self.server_now_ms();
                    (self.shared.backend_state().auth).on_proved(&server, regno, ticket, now_ms);
                    continue;
                }
                Grant::Ticket(ticket) => {
                    json!({ "ticket": ticket.expose(), "device": self.device_info() })
                }
            };
            if stale(self) {
                info!(action, "identity changed before auth:token: not sending");
                return Err(CoreError::Offline);
            }
            // Same check as before proving, for the grants that go straight
            // to `auth:token`: a different signed-in student than the one
            // this grant was chosen for aborts it. `None` does not: after a
            // proof the burned VTOP session no longer names the student,
            // and a real sign-out/switch already read as stale above.
            if self
                .signed_in_regno()
                .await
                .is_some_and(|current| Some(current.as_str()) != regno.as_deref())
            {
                info!(action, "student changed before auth:token: not sending");
                return Err(CoreError::Offline);
            }
            let asked = Instant::now();
            // Bound to the server this identity is for: a switch landing
            // between the stale check above and the backend being captured
            // must not send the signed payload (a proved ticket, say) to
            // the new server, where the envelope could be replayed here.
            let issued = self
                .signed_call_on_server(flow, Kind::Action, "auth:token", &payload, &server)
                .await;
            let token_ms = asked.elapsed().as_millis() as u64;
            let issued = match issued {
                Ok(issued) => issued,
                Err(error) => {
                    // A switch/removal landing during `auth:token` already
                    // replaced the identity: this refusal is for the old
                    // grant and must not clear the new student's identity.
                    if stale(self) {
                        info!(
                            action,
                            "identity changed during auth:token: refusal dropped"
                        );
                        return Err(CoreError::Offline);
                    }
                    let (retry, effects) = self
                        .shared
                        .backend_state()
                        .auth
                        .on_token_refused(source, &error);
                    // Effects run even without a retry: a ticket refused
                    // with `device_removed` clears the whole identity.
                    let removed = error.is(&ServerCode::DeviceRemoved);
                    self.run_effects(effects);
                    if removed && !retry {
                        // No re-proof follows in this call: the watches
                        // follow an identity that no longer exists.
                        self.stop_live_watches();
                    }
                    if retry {
                        warn!(
                            source = source.as_str(),
                            code = error.code(),
                            "token refused"
                        );
                        continue;
                    }
                    return Err(error.into());
                }
            };
            let issued: Issued = serde_json::from_value(issued).map_err(|error| {
                warn!(%error, "unexpected auth:token payload");
                CoreError::Other {
                    reason: "Something went wrong talking to MITAOE Mate. Try again in a moment."
                        .into(),
                }
            })?;
            // ms; seconds from a server that counts them.
            let expires_at = match issued.jwt_expires_at {
                at if at < 10_000_000_000 => at.saturating_mul(1000),
                at => at,
            };
            // (An already-expired expiry is not rejected here: it is the
            // next step's renew-ahead check that replaces it, and a clock
            // offset must not make every identity unusable.)
            if issued.jwt.trim().is_empty()
                || issued.jwt.trim() != issued.jwt
                // Internal whitespace/control is never a JWT: set as socket
                // auth it would be rejected or split a header downstream.
                || issued
                    .jwt
                    .chars()
                    .any(|c| c.is_whitespace() || c.is_control())
                || !expected_regno.eq_ignore_ascii_case(&issued.regno)
            {
                warn!(
                    source = source.as_str(),
                    "auth:token issued an unusable identity: not adopting it"
                );
                return Err(CoreError::Other {
                    reason: "Something went wrong talking to MITAOE Mate. Try again in a moment."
                        .into(),
                });
            }
            if stale(self) {
                info!(action, "identity changed during auth:token: not adopting");
                return Err(CoreError::Offline);
            }
            let (stamp, effects) = self.shared.backend_state().auth.on_issued(
                source,
                &server,
                &issued.regno,
                issued.jwt,
                expires_at,
                issued.refresh_token,
            );
            self.run_effects(effects);
            // Signed out (leaving an old address), the lines still name the student.
            if regno.is_none() {
                crate::obs::set_regno(Some(issued.regno.to_ascii_uppercase()));
            }
            info!(
                source = source.as_str(),
                token_ms,
                expires_in_s = expires_at.saturating_sub(self.server_now_ms()) / 1000,
                "server identity"
            );
            return Ok((stamp, true));
        }
        Err(CoreError::Other {
            reason: "Couldn't connect this phone to your account. Sign in again and try again."
                .into(),
        })
    }

    /// Marks the current JWT stale (if `jwt_epoch` matches) and clears socket auth.
    pub(crate) fn on_jwt_rejected(&self, jwt_epoch: Option<u64>) {
        let (_, effects) = self.shared.backend_state().auth.on_jwt_rejected(jwt_epoch);
        self.run_effects(effects);
    }

    /// Handles a `device_removed` response from `generation`; returns true when it applied.
    pub(crate) fn on_device_removed(&self, generation: u64) -> bool {
        let (applied, effects) = self
            .shared
            .backend_state()
            .auth
            .on_device_removed(generation);
        if applied {
            // The watches follow the removed identity; left subscribed
            // they would re-run under the next student's JWT.
            self.stop_live_watches();
        }
        self.run_effects(effects);
        applied
    }

    /// Developer changed the server URL: drops the old client and active JWT while leaving the
    /// single renewal coordinator intact.
    pub(crate) fn on_server_changed(&self) {
        // Watches are subscribed on the old client: left active they would
        // sit on a closed socket, never resubscribing on the new server
        // (resume sees them active), while renewal took a new identity.
        self.stop_live_watches();
        let (old, effects) = {
            let mut state = self.shared.backend_state();
            let old = state.backend.take();
            state.backend_server = None;
            state.renewal.poke();
            (old, state.auth.on_server_changed())
        };
        if let Some(old) = old {
            old.close();
        }
        self.run_effects(effects);
        self.on_access_server_changed();
        self.on_config_server_changed();
    }

    /// Another student signed in over the last one: the last one's refresh token is kept aside
    /// for [`Core::send_kept_sign_out`], and this install has no identity until the new
    /// student's.
    pub(crate) fn set_aside_identity(&self) {
        self.set_aside_sign_out(false);
    }

    /// Drops the identity here at once and keeps its refresh token aside, so
    /// [`Core::send_kept_sign_out`] signs this install out of the server with it (of every phone
    /// on the account with `everywhere`), now or on a later call while the server can't be
    /// reached.
    pub(crate) fn set_aside_sign_out(&self, everywhere: bool) {
        // The watches follow the identity being set aside; left running
        // they would re-run under the next student's JWT and report their
        // changes to the previous student's listener.
        self.stop_live_watches();
        let current = self.device().refresh;
        let effects = self
            .shared
            .backend_state()
            .auth
            .on_set_aside(current, everywhere);
        self.run_effects(effects);
    }

    /// Signs this install out of the server with the refresh token kept aside
    /// ([`KEPT_SIGN_OUT`]), so it stops getting that student's OTPs and session requests and
    /// the server drops its refresh tokens. Tried again on the next call while the server can't
    /// be reached.
    pub(crate) async fn send_kept_sign_out(&self, flow: &str) -> KeptAfter {
        let _turn = self.shared.identity_turn.lock().await;
        self.send_kept_sign_out_in_turn(flow).await
    }

    /// [`Self::send_kept_sign_out`] with the identity's turn held. The socket goes with the kept
    /// token's JWT for this one call: no other identity can be taken meanwhile, and the current
    /// student's JWT (if any) is restored afterwards.
    async fn send_kept_sign_out_in_turn(&self, flow: &str) -> KeptAfter {
        let Some(kept) = self
            .read::<StoredKeptSignOut>(KEPT_SIGN_OUT)
            .map(KeptSignOut::from)
        else {
            return KeptAfter::Nothing;
        };
        let KeptSignOut {
            refresh: last,
            everywhere,
        } = kept;
        // A student switch can set a newer sign-out aside while this one is
        // in flight, overwriting the file: only ever delete the file while
        // it still holds this sign-out, never the newer one.
        let ours = KeptSignOut {
            refresh: last.clone(),
            everywhere,
        };
        let remove_if_ours = |core: &Self| {
            if core
                .read::<StoredKeptSignOut>(KEPT_SIGN_OUT)
                .map(KeptSignOut::from)
                .as_ref()
                == Some(&ours)
            {
                core.remove_file(KEPT_SIGN_OUT);
            }
        };
        let kept = |offline: bool| KeptAfter::Kept {
            regno: last.regno.to_ascii_uppercase(),
            offline,
        };
        if auth::normalize_server(&last.server) != auth::normalize_server(&self.forwarding_server())
        {
            // For another server: never send it here, but never delete it
            // either — a developer server switch back would otherwise find
            // the old student still signed in with nothing left to send.
            // Not `offline`: an identity on this server may proceed.
            return kept(false);
        }
        let body = json!({ "renew": true, "regno": last.regno });
        // Bound to the kept sign-out's server, as `auth:token` above: the
        // check at the top and capturing the backend are not atomic, and a
        // switch in between must not send this signed renew to the new
        // server.
        let issued = match self
            .signed_call_on_server(flow, Kind::Action, "auth:token", &body, &last.server)
            .await
        {
            Ok(issued) => issued,
            Err(error) if signed_out_already(&error) => {
                info!(code = error.code(), "kept sign-out: signed out already");
                remove_if_ours(self);
                return KeptAfter::Nothing;
            }
            Err(error) => {
                info!(code = error.code(), "kept sign-out not sent yet");
                return kept(kept_sign_out_transient(&error));
            }
        };
        let jwt = issued.get("jwt").and_then(Value::as_str).filter(|jwt| {
            !jwt.trim().is_empty()
                && jwt.trim() == *jwt
                && !jwt.chars().any(|c| c.is_whitespace() || c.is_control())
        });
        let issued_for_kept = issued
            .get("regno")
            .and_then(Value::as_str)
            .is_some_and(|regno| regno.eq_ignore_ascii_case(&last.regno));
        let (Some(jwt), true, Ok(backend)) = (jwt, issued_for_kept, self.backend()) else {
            // Unusable answer: keep waiting rather than take a new identity
            // for this student that a later kept sign-out would then kill.
            warn!("kept sign-out: auth:token answer unusable, still kept");
            return kept(true);
        };
        // A server switch during `auth:token` may have replaced the
        // backend: never set the old server's JWT on the new server's
        // socket or sign out (everywhere) there. The file stays kept.
        if !auth::same_server(&last.server, &self.forwarding_server()) {
            warn!("kept sign-out: server changed, still kept");
            return kept(true);
        }
        let restore = RestoreSocketAuth {
            core: self,
            backend: backend.clone(),
        };
        backend.set_auth(Some(jwt.to_owned()));
        // On this backend, not whichever is current at dispatch: a switch
        // after `set_auth` would otherwise sign out (everywhere) on the new
        // server under its socket's identity.
        let signed_out = self
            .run_on(
                &backend,
                flow,
                Kind::Mutation,
                "auth:signOut",
                json!({ "everywhere": everywhere }),
            )
            .await;
        drop(restore);
        match signed_out.map_err(|error| edge_error("auth:signOut", error)) {
            Ok(_) => {
                info!(everywhere, "kept sign-out sent");
                remove_if_ours(self);
                KeptAfter::Nothing
            }
            Err(error) if signed_out_already(&error) => {
                info!(code = error.code(), "kept sign-out: signed out already");
                remove_if_ours(self);
                KeptAfter::Nothing
            }
            Err(error) => {
                info!(code = error.code(), "kept sign-out not sent yet");
                kept(kept_sign_out_transient(&error))
            }
        }
    }

    /// Drops the JWT and the refresh token (signed out of the server; another student; this
    /// install removed there).
    pub(crate) fn forget_identity(&self) {
        self.stop_live_watches();
        let effects = self.shared.backend_state().auth.on_forget("explicit");
        self.run_effects(effects);
    }
}

#[cfg(test)]
mod tests;
