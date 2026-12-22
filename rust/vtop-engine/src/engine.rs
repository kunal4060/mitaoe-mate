//! The engine's side of the edge: VTOP work and nothing else kept. The
//! edge holds accounts, keys and requests; it asks here whose a session is,
//! to seal saved credentials (only the engine has `VAULT_KEY`) and to sign
//! in with them. A sign-in runs one step per call and answers when the step
//! is done: with the OTP read from the student's Gmail (with the access
//! sealed in their credentials), the step signs in whole; with forwarded
//! mail, it stops at VTOP's OTP and hands back the half-done sign-in sealed.
//! Convex sends it back with the code when the mail comes.
//!
//! Routes (`Authorization: Bearer $INTERNAL_TOKEN`):
//! `POST /engine/session`, `/engine/seal`, `/engine/login`, `/engine/mcp/evict`
//! and [`OWNER_HASH`](vmate_shared::engine::OWNER_HASH) (a proved regno's owner hash).

use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use serde_json::json;
use vmate_shared::account::account_id;
use vmate_shared::engine::{
    GmailGrant, LoginOutcome, LoginStep, LoginStepped, McpEvict, OtpMethod, OwnerHashRequest,
    OwnerHashResponse, SealVault, SealedVault, SessionCheck, SessionChecked, SessionStatus,
};
use vmate_shared::mailbox::owner_hash;
use vmate_shared::tokens;
use vtop_client::SessionState;

use crate::AppState;
use crate::error::ApiError;
use crate::gmail::{GmailCodes, RefreshError};
use crate::login::{LoginError, Started};
use crate::verify::VerifyError;

/// Mail dates come from VTOP's clock; allow it to run a little behind.
const CLOCK_SLACK_SECS: u64 = 120;

/// Distinct rejected OTP codes a waiting sign-in tolerates before it is
/// declared dead instead of resealed.
const MAX_TRIED_OTPS: usize = 10;

/// Most key hashes one eviction call may name (the body limit already caps
/// well-formed hashes below this; the bound keeps the route honest if the
/// limit ever grows).
const MAX_EVICT_HASHES: usize = 1024;

/// Longest account id (registration number) the engine seals for, matching
/// the owner-hash route's bound: a longer one can never be the owner a
/// sign-in or session check reports, so sealing for it only mints a vault
/// that can never open into a usable sign-in.
const MAX_ACCOUNT_LEN: usize = 20;

/// Whether `account` (already through [`account_id`]) can be a
/// registration number at all: the same plain-token shape the client's
/// `RegistrationNumber` parse accepts, at the engine's length bound. An
/// id with a slash, a space inside or non-ASCII can never be the owner
/// a sign-in or session check reports, so sealing or hashing for it
/// only mints a vault or mailbox hash nothing can ever match.
fn valid_account(account: &str) -> bool {
    !account.is_empty()
        && account.len() <= MAX_ACCOUNT_LEN
        && account
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

/// Longest username/password the sign-in client accepts
/// (`vtop-proto`'s text-input bound).
const MAX_CREDENTIAL_LEN: usize = 256;

/// Whether saved credentials can ever be presented to VTOP: the same
/// shape the client's `Username`/`Password` parse accepts (username
/// trimmed, non-empty, no control characters; password verbatim but
/// not whitespace-only; both bounded). Sealing anything else mints a
/// vault whose every sign-in fails before VTOP is asked, and reporting
/// that as a retryable failure keeps the dead vault in place.
fn usable_credentials(username: &str, password: &str) -> bool {
    // Controls are checked on the raw username, as the client's
    // `Username` parse does: a legacy vault's trailing tab/newline
    // trims away here but is refused there, so checking the trimmed
    // form kept a dead vault retrying as a transient failure.
    let raw_has_control = username.chars().any(char::is_control);
    let username = username.trim();
    !username.is_empty()
        && username.len() <= MAX_CREDENTIAL_LEN
        && !raw_has_control
        && !password.trim().is_empty()
        && password.len() <= MAX_CREDENTIAL_LEN
}

/// Whether a sealed value can be presented back in a later request body
/// (`{"account":…,"sealedVault":…}` and friends) under the router's body
/// limit. Sealing is base64, so a plaintext near the limit seals to a blob
/// no later call can submit: handing one out traps the caller with a
/// stored value whose every use is a 413, instead of failing at seal time.
fn fits_return_trip(account: &str, sealed: &str) -> bool {
    // Worst return trip is a resume: 38 bytes of JSON framing around
    // account + sealedState, plus a 64-char OTP whose every char may
    // JSON-escape to 2 bytes (`"` or `\`) = 166 bytes of overhead.
    // 192 covers that with margin; 64 did not, so a maximal sealed
    // state could pass here and still 413 on resume.
    sealed
        .len()
        .saturating_add(account.len())
        .saturating_add(192)
        <= crate::MAX_BODY_BYTES
}

/// Saved credentials, sealed to `accounts/<id>`. No `Debug`.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vault {
    /// The VTOP login name; it can change, the registration number cannot.
    pub username: String,
    pub password: String,
    /// Gmail access, used when the student has no forwarding address.
    /// Vaults from the old bridge carry one too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gmail: Option<GmailGrant>,
    /// The OTP auto-fill picked on the phone: Gmail goes straight to Gmail, even with a
    /// forwarding address the student never set up in their mail.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub otp: Option<OtpMethod>,
}

fn bad_request(message: &str) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, "bad_request", message)
}

/// An upstream failure reason, made safe for one log line: reasons carry
/// VTOP/Google page text, so control characters (a newline would forge
/// a log line) are dropped and the length is capped.
fn log_reason(reason: &str) -> String {
    reason
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect()
}

/// What sealed account fields are bound to, as the bridge always did.
fn accounts_aad(account: &str) -> String {
    format!("accounts/{account}")
}

/// Every route needs `INTERNAL_TOKEN`, shared with the edge.
pub(crate) fn require_secret(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    check_token(headers, &[Some(state.config.internal_token.as_str())])
}

pub(crate) fn check_token(headers: &HeaderMap, accepted: &[Option<&str>]) -> Result<(), ApiError> {
    let presented = vmate_server::bearer_token(headers).unwrap_or_default();
    let presented = tokens::hash(presented);
    // An empty configured token must never match a missing bearer header
    // (both hash the empty string); env config already requires 32+ chars,
    // this guards a `Config` built programmatically.
    if !accepted
        .iter()
        .flatten()
        .filter(|token| !token.is_empty())
        .any(|token| tokens::hashes_equal(&tokens::hash(token), &presented))
    {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "The internal token is required.",
        ));
    }
    Ok(())
}

fn cookies_only(cookies: &str) -> SessionState {
    SessionState {
        cookies: cookies.trim().to_string(),
        csrf_token: None,
        registration_number: None,
        otp_issued_at: None,
        logged_in_at: None,
    }
}

fn checked(status: SessionStatus) -> SessionChecked {
    SessionChecked {
        status,
        registration_number: None,
        cookies: None,
        csrf_token: None,
        sealed_session: None,
        owner_hash: None,
    }
}

/// Whose session fresh cookies are, or whether an account's cached one
/// still works. A cached session VTOP cannot be asked about is handed back
/// as it is, as the bridge always did.
pub async fn session(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<SessionCheck>, JsonRejection>,
) -> Result<Response, ApiError> {
    require_secret(&state, &headers)?;
    let Json(check) = body.map_err(|_| bad_request("Invalid JSON body."))?;
    // Two session sources at once is ambiguous: silently preferring the
    // fresh cookies would drop the cached session's expected-owner check.
    if check
        .cookies
        .as_deref()
        .is_some_and(|cookies| !cookies.trim().is_empty())
        && check.sealed_session.is_some()
    {
        return Err(bad_request(
            "cookies and sealedSession are alternatives; send one.",
        ));
    }
    // `expected` is the owner the caller named, `cached` whether the
    // session came out of a seal: only a cached one is handed back
    // unchecked when VTOP cannot be asked.
    let (session, expected, cached) = match (&check.cookies, &check.sealed_session, &check.account)
    {
        (Some(cookies), _, account) if !cookies.trim().is_empty() => (
            cookies_only(cookies),
            // An account named beside fresh cookies is an expected-owner
            // check, not decoration: ignoring it vouched for another
            // student's session under the named account. A blank one
            // names nobody.
            account
                .as_deref()
                .map(account_id)
                .filter(|account| !account.is_empty()),
            false,
        ),
        (_, Some(sealed), Some(account)) => {
            let account = account_id(account);
            match state
                .accounts_sealer()
                .open_json::<SessionState>(&accounts_aad(&account), sealed)
            {
                // Its CSRF token too: handed back with the cached session, it saves the
                // caller a trip to VTOP for one. `logged_in_at` rides
                // along so the resealed copy keeps the session's age:
                // dropping it resets the caller's re-login clock on
                // every check.
                Ok(session) => (
                    SessionState {
                        csrf_token: session.csrf_token,
                        logged_in_at: session.logged_in_at,
                        ..cookies_only(&session.cookies)
                    },
                    Some(account),
                    true,
                ),
                Err(_) => return Ok(Json(checked(SessionStatus::Expired)).into_response()),
            }
        }
        _ => {
            return Err(bad_request(
                "cookies, or sealedSession and account, are required.",
            ));
        }
    };
    let seal = check.seal.unwrap_or(true);
    let outcome = match state.verifier.registration_number(&session).await {
        // Normalise before comparing/sealing: a verifier answer that is
        // blank or differently cased must not seal under `accounts/` or
        // fail the expected-account check on case alone.
        Ok(owner)
            if valid_account(&account_id(&owner))
                && expected
                    .as_ref()
                    .is_none_or(|expected| *expected == account_id(&owner)) =>
        {
            let owner = account_id(&owner);
            SessionChecked {
                status: SessionStatus::Valid,
                // Omit a sealed copy too large to present back (the
                // cookies still vouch for the session) rather than hand
                // out a blob whose only use would be a 413.
                sealed_session: seal
                    .then(|| {
                        state
                            .accounts_sealer()
                            .seal_json(&accounts_aad(&owner), &session)
                    })
                    .filter(|sealed| fits_return_trip(&owner, sealed)),
                owner_hash: Some(owner_hash(&state.config.vault_key, &owner)),
                csrf_token: session.csrf_token.clone(),
                cookies: Some(session.cookies),
                registration_number: Some(owner),
            }
        }
        Ok(_) | Err(VerifyError::Expired) => checked(SessionStatus::Expired),
        Err(VerifyError::Unavailable(reason)) => {
            tracing::info!("engine: cannot check a session: {}", log_reason(&reason));
            SessionChecked {
                // Only a cached session is handed out unchecked.
                csrf_token: cached.then(|| session.csrf_token.clone()).flatten(),
                cookies: cached.then_some(session.cookies),
                ..checked(SessionStatus::Unknown)
            }
        }
    };
    Ok(Json(outcome).into_response())
}

/// Seals saved credentials for an account; the edge stores the result.
pub async fn seal(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<SealVault>, JsonRejection>,
) -> Result<Response, ApiError> {
    require_secret(&state, &headers)?;
    let Json(body) = body.map_err(|_| bad_request("Invalid JSON body."))?;
    let account = account_id(&body.account);
    let username = body.username.trim().to_string();
    if !valid_account(&account) || !usable_credentials(&username, &body.password) {
        return Err(bad_request("account, username and password are required."));
    }
    let vault = Vault {
        username,
        password: body.password,
        gmail: body.gmail.and_then(GmailGrant::usable),
        otp: body.otp,
    };
    let sealed_vault = state
        .accounts_sealer()
        .seal_json(&accounts_aad(&account), &vault);
    if !fits_return_trip(&account, &sealed_vault) {
        return Err(bad_request(
            "credentials are too large to seal for later sign-in.",
        ));
    }
    Ok(Json(SealedVault { sealed_vault }).into_response())
}

/// Parsed [`LoginStep`]: either the first step with a sealed vault, or a resumed step with a
/// mailed OTP and sealed pending state. No `Debug`.
enum LoginCommand {
    Start {
        account: String,
        sealed_vault: String,
        forwarding: bool,
    },
    Resume {
        account: String,
        sealed_state: String,
        otp: String,
    },
}

impl TryFrom<LoginStep> for LoginCommand {
    type Error = ApiError;

    fn try_from(step: LoginStep) -> Result<Self, Self::Error> {
        let account = account_id(&step.account);
        // Same shape `seal`/`owner_hash_of` require: a non-registration
        // account can never be the owner `signed_in` checks for, so
        // exercising its (legacy) credentials only sends OTP mail for a
        // sign-in that must end `VaultUnusable` — and its raw bytes
        // (newlines included) would reach the sign-in log lines.
        if !valid_account(&account) {
            return Err(bad_request("account is required."));
        }
        match (step.sealed_state, step.otp, step.sealed_vault) {
            (Some(sealed_state), Some(otp), None) => {
                let otp = otp.trim().to_string();
                // Same shape VTOP's own parser accepts (4–64 printable
                // non-whitespace ASCII). Anything else can never succeed,
                // and storing it in `Pending::tried` would bloat the sealed
                // state until the next resume exceeds the body limit.
                if !(4..=64).contains(&otp.len())
                    || !otp.bytes().all(|byte| (0x21..=0x7e).contains(&byte))
                {
                    return Err(bad_request("otp is not a usable code."));
                }
                Ok(Self::Resume {
                    account,
                    sealed_state,
                    otp,
                })
            }
            (None, None, Some(sealed_vault)) => Ok(Self::Start {
                account,
                sealed_vault,
                forwarding: step.forwarding.unwrap_or(false),
            }),
            _ => Err(bad_request(
                "sealedVault, or sealedState and otp, are required.",
            )),
        }
    }
}

/// A sign-in waiting for its OTP, between two steps. No `Debug`.
#[derive(Serialize, Deserialize)]
struct Pending {
    session: SessionState,
    since: u64,
    /// Codes VTOP turned down, so a mail sent again is not tried again.
    tried: Vec<String>,
}

/// What a waiting sign-in is sealed to, apart from saved sessions.
fn logins_aad(account: &str) -> String {
    format!("logins/{account}")
}

/// Runs one step of a sign-in with saved credentials and answers how it
/// ended; nothing waits here for mail.
pub async fn login(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<LoginStep>, JsonRejection>,
) -> Result<Response, ApiError> {
    require_secret(&state, &headers)?;
    let Json(step) = body.map_err(|_| bad_request("Invalid JSON body."))?;
    let command = LoginCommand::try_from(step)?;
    let stepped = match command {
        LoginCommand::Start {
            account,
            sealed_vault,
            forwarding,
        } => start(&state, &account, &sealed_vault, forwarding).await,
        LoginCommand::Resume {
            account,
            sealed_state,
            otp,
        } => resume(&state, &account, &sealed_state, &otp).await,
    };
    Ok(Json(stepped).into_response())
}

async fn start(
    state: &AppState,
    account: &str,
    sealed_vault: &str,
    forwarding: bool,
) -> LoginStepped {
    let Ok(vault) = state
        .accounts_sealer()
        .open_json::<Vault>(&accounts_aad(account), sealed_vault)
    else {
        return LoginOutcome::VaultUnusable.into();
    };
    // A vault sealed before seal-time validation (or by the old bridge)
    // can hold credentials the client parse refuses outright; that is
    // unusable, not a retryable failure, or the dead vault is kept and
    // retried forever. Checked before Gmail too: a revoked grant must
    // not reseal credentials that can never sign in.
    if !usable_credentials(&vault.username, &vault.password) {
        return LoginOutcome::VaultUnusable.into();
    }
    // Gmail when the phone picked it; else forwarding first, Gmail only
    // for students without it. Without either VTOP is not asked: it would
    // mail an OTP nobody can read here.
    match vault.gmail.clone().and_then(GmailGrant::usable) {
        Some(grant) if vault.otp == Some(OtpMethod::Gmail) || !forwarding => {
            return sign_in_with_gmail(state, account, vault, grant)
                .await
                .into();
        }
        None if !forwarding => return LoginOutcome::ForwardingRequired.into(),
        _ => {}
    }
    match state
        .forwarded_login
        .start(&vault.username, &vault.password)
        .await
    {
        Ok(Started::SignedIn(session)) => signed_in(state, account, Ok(session)).into(),
        Ok(Started::OtpNeeded { session, issued_at }) => {
            let pending = Pending {
                session,
                since: issued_at.saturating_sub(CLOCK_SLACK_SECS),
                tried: Vec::new(),
            };
            otp_needed(state, account, &pending)
        }
        Err(error) => signed_in(state, account, Err(error)).into(),
    }
}

/// Sends the mailed code on the waiting sign-in; one VTOP turns down (an
/// older mail's) leaves it waiting for the next mail.
async fn resume(state: &AppState, account: &str, sealed: &str, code: &str) -> LoginStepped {
    let Ok(mut pending) = state
        .accounts_sealer()
        .open_json::<Pending>(&logins_aad(account), sealed)
    else {
        return LoginOutcome::Failed {
            code: Some("login_expired".into()),
            reason: "the waiting sign-in does not open".into(),
        }
        .into();
    };
    // Bound guessing and sealed-state growth on the honest path: a handful
    // of older mails is plausible, dozens of distinct wrong codes is not.
    // The cap is checked first: at it the sign-in is dead even for a code
    // already tried, and answering `otp_needed` would keep the caller
    // waiting on a sign-in that can never resume.
    if pending.tried.len() >= MAX_TRIED_OTPS {
        return LoginOutcome::Failed {
            code: Some("login_expired".into()),
            reason: "too many OTP codes were turned down".into(),
        }
        .into();
    }
    if pending.tried.iter().any(|tried| tried == code) {
        return otp_needed(state, account, &pending);
    }
    match state.forwarded_login.submit(&pending.session, code).await {
        Err(LoginError::OtpRejected(session)) => {
            // VTOP may have rotated the CSRF token and re-issued the code
            // on the rejected submit: reseal the session as it now stands
            // and date the wait from the re-issue, or the next try posts a
            // stale token for a code whose mail predates `since`.
            if let Some(issued_at) = session.otp_issued_at {
                pending.since = issued_at.saturating_sub(CLOCK_SLACK_SECS);
            }
            pending.session = session;
            pending.tried.push(code.to_string());
            otp_needed(state, account, &pending)
        }
        result => signed_in(state, account, result).into(),
    }
}

fn otp_needed(state: &AppState, account: &str, pending: &Pending) -> LoginStepped {
    let sealed_state = state
        .accounts_sealer()
        .seal_json(&logins_aad(account), pending);
    // A waiting sign-in too large to present back can never resume; end it
    // now instead of after the OTP mail arrives and the resume is a 413.
    if !fits_return_trip(account, &sealed_state) {
        return LoginOutcome::Failed {
            code: Some("login_expired".into()),
            reason: "the waiting sign-in is too large to resume".into(),
        }
        .into();
    }
    LoginStepped::OtpNeeded {
        sealed_state,
        since: pending.since,
    }
}

/// Signs in with the OTP read from the student's Gmail. Access Google
/// refuses is dropped from the credentials; the rest are kept.
async fn sign_in_with_gmail(
    state: &AppState,
    account: &str,
    vault: Vault,
    grant: GmailGrant,
) -> LoginOutcome {
    let token = match state.gmail.refresh(&grant).await {
        Ok(token) => token,
        Err(RefreshError::InvalidGrant) => {
            tracing::info!("engine: Gmail access of {account} was revoked; dropping it");
            let vault = Vault {
                gmail: None,
                ..vault
            };
            return LoginOutcome::GmailRevoked {
                sealed_vault: state
                    .accounts_sealer()
                    .seal_json(&accounts_aad(account), &vault),
            };
        }
        Err(RefreshError::Unavailable(reason)) => {
            tracing::info!(
                "engine: no Gmail access token for {account} for now: {}",
                log_reason(&reason)
            );
            return LoginOutcome::Failed {
                code: Some("gmail_unavailable".into()),
                reason: "Gmail could not be reached".into(),
            };
        }
    };
    let codes = GmailCodes::new(token, grant.delete_after_reading);
    let result = state
        .forwarded_login
        .login(
            &vault.username,
            &vault.password,
            &codes,
            state.config.otp_wait,
        )
        .await;
    // Only tidy the OTP mail when the sign-in is this account's own:
    // `signed_in` rejects a foreign session as unusable, and deleting or
    // marking read that student's mail on the way out helps no one.
    if matches!(&result, Ok(session)
        if session.registration_number.as_deref().map(account_id).as_deref() == Some(account))
    {
        codes.tidy_up().await;
    }
    signed_in(state, account, result)
}

/// What a sign-in with saved credentials ended in.
fn signed_in(
    state: &AppState,
    account: &str,
    result: Result<SessionState, LoginError>,
) -> LoginOutcome {
    match result {
        Ok(session) => {
            let owner = session.registration_number.as_deref().map(account_id);
            if owner.as_deref() != Some(account) {
                tracing::warn!("engine: saved credentials of {account} sign in someone else");
                return LoginOutcome::VaultUnusable;
            }
            tracing::info!("engine: signed {account} in with saved credentials");
            let sealed_session = state
                .accounts_sealer()
                .seal_json(&accounts_aad(account), &session);
            LoginOutcome::Ok {
                // A sealed copy too large to present back would trap
                // the caller with a stored blob whose every use is a
                // 413; the cookies still vouch for the session, and an
                // empty sealed copy reads as expired on its next check
                // instead of failing the request that carries it.
                sealed_session: if fits_return_trip(account, &sealed_session) {
                    sealed_session
                } else {
                    String::new()
                },
                csrf_token: session.csrf_token.clone(),
                cookies: session.cookies,
            }
        }
        Err(LoginError::InvalidCredentials) => LoginOutcome::InvalidCredentials,
        // Only a later step sends an OTP of its own; Gmail's are tried in its sign-in.
        Err(LoginError::OtpRejected(_)) => LoginOutcome::Failed {
            code: Some("otp_rejected".into()),
            reason: "VTOP did not take the OTP".into(),
        },
        Err(LoginError::OtpExpired) => LoginOutcome::Failed {
            code: Some("login_expired".into()),
            reason: "the OTP has expired".into(),
        },
        Err(LoginError::OtpNotFound) => LoginOutcome::Failed {
            code: Some("otp_not_found".into()),
            reason: "the OTP mail did not arrive".into(),
        },
        Err(LoginError::Failed(reason)) => {
            tracing::info!(
                "engine: sign-in of {account} failed for now: {}",
                log_reason(&reason)
            );
            LoginOutcome::Failed {
                code: Some("login_failed".into()),
                reason,
            }
        }
    }
}

/// Evicts cached MCP sessions and key-check entries for the given SHA-256 hex key hashes.
pub async fn mcp_evict(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<McpEvict>, JsonRejection>,
) -> Result<Response, ApiError> {
    require_secret(&state, &headers)?;
    let Json(body) = body.map_err(|_| bad_request("Invalid JSON body."))?;
    // The caches key on lower-case SHA-256 hex: an upper-case or malformed
    // hash would silently evict nothing and leave a revoked key cached
    // until its TTL, so normalise case and refuse anything else outright.
    if body.key_hashes.len() > MAX_EVICT_HASHES
        || body
            .key_hashes
            .iter()
            .any(|hash| hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(bad_request("keyHashes must be SHA-256 hex digests."));
    }
    let key_hashes: Vec<String> = body
        .key_hashes
        .iter()
        .map(|hash| hash.to_ascii_lowercase())
        .collect();
    let evicted = match &state.mcp_evictor {
        Some(evictor) => evictor.evict(&key_hashes).await,
        None => 0,
    };
    Ok(Json(json!({ "evicted": evicted })).into_response())
}

/// `POST` [`OWNER_HASH`](vmate_shared::engine::OWNER_HASH): the owner hash of a regno the
/// verifier (`vtop-verifier`) proved, `{registrationNumber}` → `{ownerHash}`. Convex never
/// holds `VAULT_KEY`, which keys the hash and seals the vaults.
pub async fn owner_hash_of(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Json<OwnerHashRequest>, JsonRejection>,
) -> Result<Response, ApiError> {
    require_secret(&state, &headers)?;
    let Json(body) = body.map_err(|_| bad_request("Invalid JSON body."))?;
    let account = account_id(&body.registration_number);
    if !valid_account(&account) {
        return Err(bad_request("registrationNumber is required."));
    }
    Ok(Json(OwnerHashResponse {
        owner_hash: owner_hash(&state.config.vault_key, &account),
    })
    .into_response())
}

#[cfg(test)]
mod tests;
