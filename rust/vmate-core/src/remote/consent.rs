//! Consent before the VTOP session (cookies, and the password where a path sends it) goes to
//! our servers, plus the registration-number and connected-app approve prompts.
//!
//! Thin lock / oneshot / timeout / disk-store / shell-push driver over
//! [`vmate_domain::policy::consent::ConsentMachine`].

use std::collections::HashMap;
use std::mem::DropGuard;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use futures::channel::oneshot;
use tracing::{info, warn};
pub(crate) use vmate_domain::policy::consent::host;
pub use vmate_domain::policy::consent::{ConsentAnswer, ConsentAsk};
use vmate_domain::policy::consent::{
    ConsentDecision, ConsentEffect, ConsentMachine, ConsentScope, ConsentUiLog, CookieAnswer,
    CookieGateCheck, CookieKind, CookiePayload, DEFAULT_WAIT_SECS, DeniedWhy, HandoverAnswer,
    HandoverGateCheck, HandoverSheetPhase, RegnoAnswer, SentWhy, StoredConsent,
    handover_timeout_ms, wait_ms as domain_wait_ms,
};
use vmate_domain::policy::handover_board::{HandoverAsk, HandoverStatus};
use vmate_domain::policy::problem::CoreError;
use vmate_domain::policy::settings_rows::TunableKey;

use crate::{Core, Shared, traced_sync};

pub(crate) const FILE: &str = "consent.json";

/// One waiter on a (possibly coalesced) cookie prompt, with the prompt it waits on so a
/// revocation can cancel exactly the prompts of the kind being revoked.
struct CookieWaiter {
    tx: oneshot::Sender<CookieAnswer>,
    kind: CookieKind,
    prompt_id: u64,
}

/// The core's consent state ([`Shared::consent`]): pure [`ConsentMachine`] plus the live
/// oneshot channels and `consent.json` path.
#[derive(Default)]
pub(crate) struct State {
    /// `consent.json`, once the core opened.
    path: Option<PathBuf>,
    pub(crate) machine: ConsentMachine,
    cookie_waiters: HashMap<u64, CookieWaiter>,
    regno_waiters: HashMap<u64, oneshot::Sender<RegnoAnswer>>,
    handover_waiters: HashMap<u64, oneshot::Sender<bool>>,
    in_flight_waiters: HashMap<u64, oneshot::Sender<ConsentDecision>>,
    /// Serialises a machine transition with running its shell-push / waiter effects, so two
    /// concurrent transitions cannot push their prompts to the shell out of order (a stale
    /// push would hide the live prompt until it times out). Held only for the synchronous
    /// transition + push + resolve; audit logs run after it is released, so a log sink that
    /// calls back into consent cannot deadlock on it.
    effects: Arc<Mutex<()>>,
    /// Bumped when the account's consent is forgotten or reloaded (sign-out, another
    /// student, restart): an answer obtained before the bump must not send, share or be
    /// remembered for whoever comes next.
    account_epoch: u64,
    /// Bumped when that kind's grants are revoked (forget-one-kind, reset, forget, load):
    /// an in-flight yes for the kind obtained before the bump must not resurrect the grant
    /// the student just revoked, on disk or in memory.
    account_kind_epoch: u64,
    handover_kind_epoch: u64,
    #[cfg(test)]
    pub(crate) wait_ms_override: Option<u64>,
}

impl State {
    /// The revocation epoch a `kind` send must still be in when its answer is acted on.
    fn epoch(&self, kind: CookieKind) -> (u64, u64) {
        let kind_epoch = match kind {
            CookieKind::Account => self.account_kind_epoch,
            CookieKind::Handover => self.handover_kind_epoch,
        };
        (self.account_epoch, kind_epoch)
    }

    fn bump_kind(&mut self, kind: CookieKind) {
        match kind {
            CookieKind::Account => {
                self.account_kind_epoch = self.account_kind_epoch.wrapping_add(1);
            }
            CookieKind::Handover => {
                self.handover_kind_epoch = self.handover_kind_epoch.wrapping_add(1);
            }
        }
    }

    fn bump_all_kinds(&mut self) {
        self.bump_kind(CookieKind::Account);
        self.bump_kind(CookieKind::Handover);
    }

    fn bump_account(&mut self) {
        self.account_epoch = self.account_epoch.wrapping_add(1);
        self.bump_all_kinds();
    }
}

/// Denies every open cookie prompt of `kind` (or all of them), and an asking handover
/// sheet when the handover kind is among them (it is an open prompt of that kind: leaving
/// it up after the student revoked it would invite an approve the epoch then refuses).
/// Regno sheets, and a handover sheet already sending/finished/expired, stay. The waiters
/// wake with `Deny`; their leaders also see the epoch bump.
fn cancel_cookie_prompts(state: &mut State, kind: Option<CookieKind>) -> Vec<ConsentEffect> {
    let mut prompt_ids: Vec<u64> = Vec::new();
    for waiter in state.cookie_waiters.values() {
        let wanted = match kind {
            Some(kind) => waiter.kind == kind,
            None => true,
        };
        if wanted && !prompt_ids.contains(&waiter.prompt_id) {
            prompt_ids.push(waiter.prompt_id);
        }
    }
    let mut effects = Vec::new();
    for id in prompt_ids {
        effects.extend(state.machine.answer(
            id,
            ConsentAnswer::Cookie {
                answer: CookieAnswer::Deny,
            },
        ));
    }
    if kind != Some(CookieKind::Account)
        && let ConsentAsk::Handover {
            id,
            phase: HandoverSheetPhase::Asking,
            ..
        } = state.machine.current_ask()
    {
        effects.extend(state.machine.answer(
            id,
            ConsentAnswer::Handover {
                answer: HandoverAnswer::Dismiss,
            },
        ));
    }
    effects
}

/// Cancels every open consent question, including a sending/finished handover sheet (which
/// `on_app_left` deliberately keeps): after a sign-out or reload, no sheet from the previous
/// account may stay on screen or be answered.
fn cancel_all_prompts(state: &mut State) -> Vec<ConsentEffect> {
    let mut effects = state.machine.on_app_left();
    if let ConsentAsk::Handover { id, .. } = state.machine.current_ask() {
        effects.extend(state.machine.answer(
            id,
            ConsentAnswer::Handover {
                answer: HandoverAnswer::Dismiss,
            },
        ));
    }
    effects
}

/// The server identity a consent scope may name: the canonical origin [`host`] returns
/// (scheme + host + non-default port), never a URL's userinfo, path, query or fragment
/// (a remembered scope is persisted and shown on the prompt, so none of those may ride
/// along). It must be used whole: re-splitting it on `/` (as a bare-host helper once did)
/// collapses every `https://…` server to the literal `"https:"`, so a remembered yes for
/// one server would authorise sending the cookie/password to any other HTTPS server and
/// the prompt would name no server at all.
fn server_host(server: &str) -> String {
    host(server)
}

/// Whether a canonical server identity actually names a server the student could
/// recognise on a prompt: not empty, not a bare scheme (`"https:"`, `"https://:8443"`,
/// `"https://.."`), no malformed bracketed host, no whitespace or control characters.
/// Mirrors the domain machine's own gate exactly, so the driver never persists a
/// grant the machine would refuse to remember (disk and memory would diverge, with
/// the tick reading off).
fn server_identity_ok(server: &str) -> bool {
    if server.is_empty()
        || server.ends_with(':')
        || server.chars().any(|c| {
            c.is_control()
                || c.is_whitespace()
                || matches!(
                    c,
                    '\u{061c}'
                        | '\u{180e}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{202a}'..='\u{202e}'
                        | '\u{2060}'..='\u{206f}'
                        | '\u{feff}'
                )
        })
    {
        return false;
    }
    let authority = server.rsplit("://").next().unwrap_or(server);
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let name = if let Some(rest) = authority.strip_prefix('[') {
        match rest.split_once(']') {
            Some((inside, "")) => inside,
            Some((inside, after)) if after.starts_with(':') && after.len() > 1 => inside,
            _ => return false,
        }
    } else if authority.contains(['[', ']']) {
        return false;
    } else {
        match authority.split_once(':') {
            // A bare IPv6 literal (`"::1"`): the whole authority is the name.
            Some(("", rest)) if rest.contains(':') => authority,
            Some((name, _)) => name,
            None => authority,
        }
    };
    !name.is_empty() && !name.chars().all(|c| c == '.')
}

impl Shared {
    pub(crate) fn consent(&self) -> MutexGuard<'_, State> {
        self.consent.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn consent_write(&self) -> MutexGuard<'_, ()> {
        self.consent_write
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// Side effects extracted while holding the consent lock, then executed lock-free.
#[derive(Default)]
struct PendingEffects {
    cookies: Vec<(oneshot::Sender<CookieAnswer>, CookieAnswer)>,
    regnos: Vec<(oneshot::Sender<RegnoAnswer>, RegnoAnswer)>,
    handovers: Vec<(oneshot::Sender<bool>, bool)>,
    logs: Vec<ConsentUiLog>,
    push: Option<ConsentAsk>,
}

impl PendingEffects {
    fn collect(state: &mut State, effects: Vec<ConsentEffect>) -> Self {
        let mut pending = Self::default();
        for effect in effects {
            match effect {
                ConsentEffect::Push(ask) => pending.push = Some(ask),
                ConsentEffect::ResolveCookie { waiter_ids, answer } => {
                    for wid in waiter_ids {
                        if let Some(waiter) = state.cookie_waiters.remove(&wid) {
                            pending.cookies.push((waiter.tx, answer));
                        }
                    }
                }
                ConsentEffect::ResolveRegno { prompt_id, answer } => {
                    if let Some(tx) = state.regno_waiters.remove(&prompt_id) {
                        pending.regnos.push((tx, answer));
                    }
                }
                ConsentEffect::ResolveHandover {
                    prompt_id,
                    approved,
                } => {
                    if let Some(tx) = state.handover_waiters.remove(&prompt_id) {
                        pending.handovers.push((tx, approved));
                    }
                }
                ConsentEffect::Log(log) => pending.logs.push(log),
            }
        }
        pending
    }

    /// Pushes the shell view before waking any waiter, so a waiter that immediately opens
    /// the next prompt cannot have it hidden by this transition's (older) push. Runs under
    /// the effects lock (see [`State::effects`]); returns the audit logs to emit once that
    /// lock is released.
    fn run_locked(self, shared: &Shared) -> Vec<ConsentUiLog> {
        if let Some(ask) = self.push {
            shared.events.shell.update(|view| view.consent = ask);
        }
        for (tx, answer) in self.cookies {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "waiter dropped its future before we replied"
            )]
            let _ = tx.send(answer);
        }
        for (tx, answer) in self.regnos {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "waiter dropped its future before we replied"
            )]
            let _ = tx.send(answer);
        }
        for (tx, approved) in self.handovers {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "waiter dropped its future before we replied"
            )]
            let _ = tx.send(approved);
        }
        self.logs
    }
}

/// Runs one machine transition and its effects as a single serialised step: the effects
/// lock is taken before the consent lock, so the order transitions happen in is the order
/// their shell pushes land in. Callers that already hold `consent_write` (revocations,
/// reload) therefore nest `consent_write` → effects → consent; no path takes them in the
/// reverse order while holding one (a woken waiter that wants `consent_write` blocks on
/// its own thread until this step finishes, which never waits for it).
fn run_transition<T>(
    shared: &Shared,
    step: impl FnOnce(&mut State) -> (T, Vec<ConsentEffect>),
) -> T {
    let effects_lock = shared.consent().effects.clone();
    let effects_guard = effects_lock.lock().unwrap_or_else(PoisonError::into_inner);
    let (value, pending) = {
        let mut state = shared.consent();
        let (value, effects) = step(&mut state);
        let pending = PendingEffects::collect(&mut state, effects);
        (value, pending)
    };
    let logs = pending.run_locked(shared);
    drop(effects_guard);
    for log in logs {
        emit_log(log);
    }
    value
}

/// Whether no revocation of `kind` (or of the account) landed since `captured` was read.
/// Takes `consent_write`, which every revocation holds while it bumps the epoch, so the
/// check cannot straddle a revocation.
fn epoch_unchanged(shared: &Shared, captured: (u64, u64), kind: CookieKind) -> bool {
    let _write = shared.consent_write();
    shared.consent().epoch(kind) == captured
}

/// A settings tick/forget/reset captured the account epoch on entry and rechecks it
/// under `consent_write` (which sign-out/reload hold while bumping it): a call that
/// started for the previous student and only got the write lock after the sign-out
/// must neither resurrect that student's tick for whoever comes next nor delete the
/// next student's grants. It fails instead, and the student can tap again.
fn account_epoch_unchanged(shared: &Shared, captured: u64) -> Result<(), CoreError> {
    if shared.consent().account_epoch == captured {
        Ok(())
    } else {
        Err(CoreError::Other {
            reason: "The signed-in account changed, so this choice was not saved.".into(),
        })
    }
}

fn wait_ms(shared: &Shared) -> u64 {
    #[cfg(test)]
    {
        let override_ms = shared.consent().wait_ms_override;
        if let Some(ms) = override_ms {
            return ms;
        }
    }
    let secs = shared.settings.as_ref().map_or(DEFAULT_WAIT_SECS, |store| {
        store.get().tunable(TunableKey::CookieAsk)
    });
    domain_wait_ms(secs)
}

fn log_ui(src: &str, message: &str, flow: &str, fields: &[(&str, String)]) {
    let map: HashMap<String, String> = fields
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    crate::obs::log_event(
        "info".into(),
        src.into(),
        Some(flow.into()),
        message.into(),
        map,
    );
}

fn emit_log(log: ConsentUiLog) {
    match log {
        ConsentUiLog::CookieShown { flow, kind } => {
            log_ui(
                "ui.consent",
                "shown",
                &flow,
                &[("kind", kind.as_str().into())],
            );
        }
        ConsentUiLog::CookieAnswered {
            flow,
            kind,
            send,
            remember,
        } => {
            log_ui(
                "ui.consent",
                "answered",
                &flow,
                &[
                    ("kind", kind.as_str().into()),
                    ("send", send.to_string()),
                    ("remember", remember.to_string()),
                ],
            );
        }
        ConsentUiLog::RegnoShown { flow } => log_ui("ui.regno", "shown", &flow, &[]),
        ConsentUiLog::RegnoAnswered { flow, answer } => {
            log_ui(
                "ui.regno",
                "answered",
                &flow,
                &[("answer", answer.as_str().into())],
            );
        }
        ConsentUiLog::HandoverShown { flow, via, ip_seen } => {
            log_ui(
                "ui.handover",
                "shown",
                &flow,
                &[("via", via.into()), ("ip_seen", ip_seen)],
            );
        }
        ConsentUiLog::HandoverAnswered { flow, approve } => {
            log_ui(
                "ui.handover",
                "answered",
                &flow,
                &[("approve", approve.to_string())],
            );
        }
        ConsentUiLog::HandoverStatus { flow, status } => {
            log_ui("ui.handover", "status", &flow, &[("status", status.into())]);
        }
        ConsentUiLog::UnexpectedAnswer { id, prompt, answer } => {
            warn!(id, prompt, ?answer, "unexpected consent answer");
        }
    }
}

/// Loads the remembered grants; called when the core opens. Legacy kind-only ticks in the
/// file name no payload/action/server, so they are dropped, never honoured. Serialised
/// with every consent write and treated as a new account epoch: no prompt or in-flight yes
/// from before the load may act on the loaded grants.
pub(crate) fn load(core: &Core) {
    let _write = core.shared.consent_write();
    // Only a grant already in the exact canonical form this build writes may load.
    // Anything else — a scope collapsed to a bare scheme (`"https:"`, written by the
    // old bare-host helper), one still carrying userinfo/path/query, or an action
    // carrying padding/control/bidi characters the prompt would have cleaned — is
    // dropped rather than canonicalised into a live grant the student never saw in
    // that form, and so it cannot keep the remembered tick lit, or be re-persisted
    // (secret and all) by the next remember/forget. The student is simply asked again.
    let path = core.at(FILE);
    // Capped: the grants are a few KB at most, so an oversized file is corrupt
    // or tampered — reading it whole at every start would OOM before the
    // cleaning rewrite below could ever replace it. It loads as no grants and
    // is rewritten cleaned, like a corrupt file; other read errors keep the
    // file untouched (a transient failure must not destroy saved grants).
    let on_disk = match core.shared.fs.read_capped_with_stamp(&path, 256 * 1024) {
        Ok((bytes, _stamp)) => Some(bytes),
        Err(error) if error.kind() == std::io::ErrorKind::InvalidData => Some(Vec::new()),
        Err(_) => None,
    };
    let remembered: std::collections::BTreeSet<ConsentScope> = on_disk
        .as_deref()
        .and_then(|bytes| {
            serde_json::from_slice::<StoredConsent>(bytes)
                .inspect_err(|error| warn!(file = FILE, %error, "unreadable"))
                .ok()
        })
        .unwrap_or_default()
        .grants
        .into_iter()
        .filter(|scope| {
            server_identity_ok(&scope.server)
                && !scope.action.is_empty()
                && *scope
                    == ConsentScope::new(scope.kind, scope.payload, &scope.action, &scope.server)
        })
        .collect();
    // Dropping a grant in memory alone would leave it on disk indefinitely — a
    // secret-bearing scope (userinfo in the server) would sit in `consent.json`
    // until some later remember/forget happened to rewrite the file, and a
    // corrupt file would stay corrupt. Rewrite the file to exactly what loaded
    // whenever it differs (best effort: the cleaned memory stands either way).
    let cleaned = StoredConsent {
        grants: remembered.clone(),
        legacy_remembered: Vec::new(),
    };
    if let Some(bytes) = &on_disk
        && serde_json::to_vec(&cleaned).is_ok_and(|canonical| canonical != *bytes)
        && let Err(error) = persist_stored(&core.shared.fs, Some(&path), &cleaned)
    {
        warn!(%error, "consent file not cleaned on load");
    }
    run_transition(&core.shared, |state| {
        state.bump_account();
        state.path = Some(path);
        // A load is a new account epoch, so this session's flow yeses go too: only
        // the remembered grants just read may authorise a send after it.
        state.machine.forget_all();
        state.machine.load_remembered(remembered);
        ((), cancel_all_prompts(state))
    });
}

/// Forgets the remembered grants and this session's answers, cancels every open prompt,
/// invalidates in-flight yeses and removes the file — all under `consent_write`, so a
/// leader persisting a remembered yes either finishes before this runs (and is then
/// forgotten, file and all) or sees the epoch bump and never writes the grant back for
/// the next student. Removing the file here, rather than leaving it to `Core::forget`'s
/// later sweep (which does not hold `consent_write`), closes the window where a grant
/// remembered during sign-out was written, then deleted by the sweep, yet stayed live
/// in memory with no file behind it.
pub(crate) fn forget(shared: &Shared) {
    let _write = shared.consent_write();
    let path = run_transition(shared, |state| {
        state.bump_account();
        state.machine.forget_all();
        (state.path.clone(), cancel_all_prompts(state))
    });
    if let Some(path) = path
        && let Err(error) = shared.fs.remove_file(&path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        // Memory is forgotten regardless; `Core::forget`'s sweep retries the
        // removal. Until it lands, overwrite the grants with none, so a restart
        // before the sweep cannot resurrect the previous student's consent.
        let empty = StoredConsent::default();
        if let Err(error) = persist_stored(&shared.fs, Some(&path), &empty) {
            warn!(%error, "consent file not removed or emptied");
        }
    }
}

/// Persists `stored` to `path` atomically (called under [`Shared::consent_write`], outside
/// [`Shared::consent`]), so callers persist before mutating memory and never diverge on `ENOSPC`.
fn persist_stored(
    fs: &crate::store::fs::Fs,
    path: Option<&PathBuf>,
    stored: &StoredConsent,
) -> Result<(), CoreError> {
    // No path means `load` never ran: claiming the grant was saved would leave it
    // remembered in memory only, silently gone at the next start. Fail instead, so the
    // caller downgrades to a one-time yes (or reports the tick could not be saved).
    let Some(path) = path else {
        return Err(std::io::Error::other("consent store is not loaded").into());
    };
    let bytes = serde_json::to_vec(stored).map_err(std::io::Error::other)?;
    fs.write_atomic(path, &bytes)?;
    Ok(())
}

/// Whether `flow` has the student on screen (no shell watching, no flow, backgrounded or
/// unattended: no). The shell's unattended answer is read first: it is a foreign callback
/// that may take its time (and the app may leave while it runs), so the watching/on-screen
/// facts it is combined with must be read after it, never before.
pub(crate) fn attended(shared: &Shared, flow: &str) -> bool {
    if flow.is_empty() {
        return false;
    }
    let shell_unattended = shared.events.is_flow_unattended(flow);
    let watching = shared.events.shell.watching();
    let on_screen = shared.events.on_screen();
    shared
        .consent()
        .machine
        .is_attended(flow, watching, on_screen, shell_unattended)
}

/// The shell's unattended answer for `flow`, read with no consent lock held (it is a
/// foreign callback). Gate checks capture it first, then re-read watching/on-screen and
/// the machine's own unattended mark inside the consent lock that decides, so the app
/// leaving (or a background mark landing) while the callback ran cannot leave the gate
/// deciding on a stale "attended".
fn shell_unattended(shared: &Shared, flow: &str) -> bool {
    !flow.is_empty() && shared.events.is_flow_unattended(flow)
}

/// Cancels every open consent question when the app leaves the screen. A sending/finished
/// handover sheet stays for its result.
pub(crate) fn on_app_left(shared: &Shared) {
    run_transition(shared, |state| ((), state.machine.on_app_left()));
}

/// Resolves a prompt by `id` from [`Core::consent_answer`].
pub(crate) fn answer_shared(shared: &Shared, id: u64, answer: ConsentAnswer) {
    run_transition(shared, |state| ((), state.machine.answer(id, answer)));
}

/// Whether a prompt opened now would have anyone to show it to. Checked inside the
/// opening transition (under the effects lock `on_app_left` also takes), so the check
/// and the open are atomic against the app leaving: either the app already left and
/// no prompt opens unseen in the background, or the prompt opens first and
/// `on_app_left` then cancels it. Checking before the transition left a window where
/// `on_app_left` ran first and the prompt then opened with nobody to answer it until
/// its timeout. A flow marked unattended in the machine (background sync) likewise
/// never opens a prompt, even if the mark landed after the caller's attended check.
/// The locks it takes (`shown`, the shell hub) are leaves that never
/// call back into consent, so nesting them under effects/consent cannot deadlock.
fn prompt_visible(shared: &Shared, state: &State, flow: &str) -> bool {
    !state.machine.is_unattended(flow)
        && shared.events.on_screen()
        && shared.events.shell.watching()
}

async fn ask_cookie(
    shared: &Shared,
    flow: &str,
    kind: CookieKind,
    payload: CookiePayload,
    action: &str,
    server: &str,
) -> CookieAnswer {
    let opened = run_transition(shared, |state| {
        if !prompt_visible(shared, state, flow) {
            return (None, Vec::new());
        }
        let opened = state
            .machine
            .open_cookie_prompt(flow, kind, payload, action, server);
        let (tx, rx) = oneshot::channel();
        state.cookie_waiters.insert(
            opened.waiter_id,
            CookieWaiter {
                tx,
                kind,
                prompt_id: opened.prompt_id,
            },
        );
        (
            Some((opened.prompt_id, opened.waiter_id, rx)),
            opened.effects,
        )
    });
    let Some((prompt_id, waiter_id, rx)) = opened else {
        return CookieAnswer::Deny;
    };
    let guard = DropGuard::new((), |()| {
        run_transition(shared, |state| {
            state.cookie_waiters.remove(&waiter_id);
            ((), state.machine.drop_cookie_waiter(prompt_id, waiter_id))
        });
    });
    let result = shared.runtime.timeout(wait_ms(shared), rx).await;
    DropGuard::dismiss(guard);
    match result {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => CookieAnswer::Deny,
        Err(_) => {
            // This waiter's time ran out, not necessarily the dialog's: other flows may
            // have coalesced onto the same prompt later and still be within their wait.
            // Drop only this waiter (the prompt goes only with its last waiter), exactly
            // as a cancelled ask does, instead of answering Deny for everyone.
            run_transition(shared, |state| {
                state.cookie_waiters.remove(&waiter_id);
                ((), state.machine.drop_cookie_waiter(prompt_id, waiter_id))
            });
            CookieAnswer::Deny
        }
    }
}

/// Shows the "Share your registration number?" sheet and awaits the student's answer. A
/// share answered before a sign-out/reload but acted on after it is dismissed instead:
/// the next student never inherits the previous one's yes.
pub(crate) async fn ask_regno(shared: &Shared, flow: &str) -> RegnoAnswer {
    let opened = run_transition(shared, |state| {
        if !prompt_visible(shared, state, flow) {
            return (None, Vec::new());
        }
        let opened = state.machine.open_regno_prompt(flow);
        let (tx, rx) = oneshot::channel();
        state.regno_waiters.insert(opened.prompt_id, tx);
        (
            Some((opened.prompt_id, state.account_epoch, rx)),
            opened.effects,
        )
    });
    let Some((prompt_id, epoch, rx)) = opened else {
        return RegnoAnswer::Dismissed;
    };
    let guard = DropGuard::new((), |()| {
        run_transition(shared, |state| {
            state.regno_waiters.remove(&prompt_id);
            ((), state.machine.drop_regno_prompt(prompt_id))
        });
    });
    let result = shared.runtime.timeout(wait_ms(shared), rx).await;
    DropGuard::dismiss(guard);
    let answer = match result {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => RegnoAnswer::Dismissed,
        Err(_) => {
            answer_shared(
                shared,
                prompt_id,
                ConsentAnswer::Regno {
                    answer: RegnoAnswer::Dismissed,
                },
            );
            RegnoAnswer::Dismissed
        }
    };
    if answer == RegnoAnswer::Share {
        let _write = shared.consent_write();
        if shared.consent().account_epoch != epoch {
            return RegnoAnswer::Dismissed;
        }
    }
    answer
}

/// Shows the handover approve sheet and awaits Approve or Deny (or timeout -> Expired).
/// A request already expired when it arrives goes straight to the Expired sheet: it is
/// never shown as approvable, so no approve can win a race against the timeout. An
/// approval acted on after the account/kind was revoked is refused and its sheet closed.
async fn ask_handover(shared: &Shared, flow: &str, ask: HandoverAsk) -> bool {
    // The wait duration is read before the transition (`wait_ms` takes the consent
    // lock for its test override, which the transition already holds); the expiry
    // check and the limit are computed inside it, at the moment the sheet opens, so
    // a request that expires while this call waits for the effects lock is shown
    // Expired — never approvable for the remainder of a limit computed earlier.
    let wait = wait_ms(shared);
    let opened = run_transition(shared, move |state| {
        if !prompt_visible(shared, state, flow) {
            return (None, Vec::new());
        }
        let now_ms = shared.runtime.clock().now_ms();
        if ask
            .expires_at
            .is_some_and(|expires_at| expires_at <= now_ms)
        {
            let opened = state.machine.open_handover_prompt(flow, ask);
            let mut effects = opened.effects;
            effects.extend(state.machine.expire_handover_prompt(opened.prompt_id));
            return (None, effects);
        }
        let limit = handover_timeout_ms(wait, ask.expires_at, now_ms);
        let opened = state.machine.open_handover_prompt(flow, ask);
        let (tx, rx) = oneshot::channel();
        state.handover_waiters.insert(opened.prompt_id, tx);
        (
            Some((
                opened.prompt_id,
                state.epoch(CookieKind::Handover),
                rx,
                limit,
            )),
            opened.effects,
        )
    });
    let Some((prompt_id, epoch, rx, limit)) = opened else {
        return false;
    };
    let guard = DropGuard::new((), |()| {
        run_transition(shared, |state| {
            state.handover_waiters.remove(&prompt_id);
            // Cancelled before the answer was acted on: nobody will send or report a
            // status, so the sheet must go whatever phase it reached. An asking sheet
            // is the current ask (highest priority) and drops silently; a sheet the
            // student already approved is `Sending` — `drop_handover_prompt` leaves
            // it up forever, stuck mid-send — and only a Dismiss closes it. A sheet
            // with another id (a newer request replaced this one) is untouched either
            // way: both calls match on `prompt_id`.
            let asking = matches!(
                state.machine.current_ask(),
                ConsentAsk::Handover {
                    id,
                    phase: HandoverSheetPhase::Asking,
                    ..
                } if id == prompt_id
            );
            let effects = if asking {
                state.machine.drop_handover_prompt(prompt_id)
            } else {
                state.machine.answer(
                    prompt_id,
                    ConsentAnswer::Handover {
                        answer: HandoverAnswer::Dismiss,
                    },
                )
            };
            ((), effects)
        });
    });
    let result = shared.runtime.timeout(limit, rx).await;
    DropGuard::dismiss(guard);
    match result {
        Ok(Ok(true)) => {
            if epoch_unchanged(shared, epoch, CookieKind::Handover) {
                true
            } else {
                // Revoked after the approve: close the Sending sheet the caller will
                // never report a status for, and refuse the send.
                answer_shared(
                    shared,
                    prompt_id,
                    ConsentAnswer::Handover {
                        answer: HandoverAnswer::Dismiss,
                    },
                );
                false
            }
        }
        Ok(Ok(false)) | Ok(Err(_)) => false,
        Err(_) => {
            run_transition(shared, |state| {
                state.handover_waiters.remove(&prompt_id);
                ((), state.machine.expire_handover_prompt(prompt_id))
            });
            false
        }
    }
}

/// Whether the session may go to `server` for `action` now, sending exactly `payload`.
/// Grants are scope-exact (kind + payload + action + server): a cookie-only yes never
/// authorises `CookieAndPassword`, another action, or another server. With `ask` false (a
/// call the student didn't start) only a remembered grant for this exact scope sends.
/// Logs the decision, never the session.
pub(crate) async fn allowed(
    shared: &Shared,
    flow: &str,
    kind: CookieKind,
    payload: CookiePayload,
    action: &str,
    server: &str,
    ask: bool,
) -> bool {
    // Scope and prompt name the canonical origin only, whatever spelling the caller passed.
    let server = server_host(server);
    let decision = decide(shared, flow, kind, payload, action, &server, ask).await;
    info!(
        kind = kind.as_str(),
        decision = decision.as_str(),
        "cookie consent"
    );
    decision.is_sent()
}

async fn decide(
    shared: &Shared,
    flow: &str,
    kind: CookieKind,
    payload: CookiePayload,
    action: &str,
    server: &str,
    ask: bool,
) -> ConsentDecision {
    // The grant this call needs: exactly this kind, payload, action and server. A yes for
    // any other scope (e.g. cookie-only) must not authorise this send.
    let scope = ConsentScope::new(kind, payload, action, server);
    // The epoch this call first entered the gate in. A waiter whose leader was
    // cancelled loops to re-evaluate, but only within that epoch: if the account
    // changed or the kind was revoked while it waited, re-evaluating would open a
    // fresh prompt in the new epoch for a call the previous student started (and
    // whoever is on screen now could approve a send they never initiated). The
    // leader path already refuses a yes across an epoch bump; the waiter loop
    // must not walk around it.
    let mut first_epoch: Option<(u64, u64)> = None;
    loop {
        let shell_unattended = shell_unattended(shared, flow);
        let (wait_rx, epoch, decided) = {
            let mut state = shared.consent();
            let epoch = state.epoch(kind);
            if first_epoch.is_some_and(|first| first != epoch) {
                (None, epoch, Some(ConsentDecision::Denied(DeniedWhy::Flow)))
            } else {
                // Watching/on-screen/unattended are read here, inside the lock that
                // decides, after the shell callback returned: deciding on facts
                // captured before that callback let a remembered grant send for a
                // flow the app had already left.
                let shell_watching = shared.events.shell.watching();
                let is_attended = state.machine.is_attended(
                    flow,
                    shell_watching,
                    shared.events.on_screen(),
                    shell_unattended,
                );
                let now = shared.unix_now();
                let (wait_rx, decided) = match state.machine.begin_cookie_check(
                    flow,
                    &scope,
                    ask,
                    shell_watching,
                    is_attended,
                    now,
                ) {
                    CookieGateCheck::Decided(decision) => (None, Some(decision)),
                    CookieGateCheck::WaitInFlight { waiter_id } => {
                        let (tx, rx) = oneshot::channel();
                        state.in_flight_waiters.insert(waiter_id, tx);
                        (Some((waiter_id, rx)), None)
                    }
                    CookieGateCheck::AskLeader => (None, None),
                };
                (wait_rx, epoch, decided)
            }
        };
        if first_epoch.is_none() {
            first_epoch = Some(epoch);
        }
        if let Some(decision) = decided {
            // As on the waiter path, a revocation that landed after the gate read
            // the grant wins over that remembered/flow yes.
            if decision.is_sent() && !epoch_unchanged(shared, epoch, kind) {
                return ConsentDecision::Denied(DeniedWhy::Flow);
            }
            return decision;
        }
        if let Some((waiter_id, rx)) = wait_rx {
            // A waiter cancelled while waiting must not leave its sender in
            // the map for the leader to find (one leak per cancelled call).
            let guard = DropGuard::new((), move |()| {
                shared.consent().in_flight_waiters.remove(&waiter_id);
            });
            // Leader completed -> use its decision; leader cancelled -> loop and re-evaluate.
            let decision = rx.await;
            DropGuard::dismiss(guard);
            if let Ok(decision) = decision {
                // A revocation that landed while waiting wins over the leader's yes.
                if decision.is_sent() && !epoch_unchanged(shared, epoch, kind) {
                    return ConsentDecision::Denied(DeniedWhy::Flow);
                }
                return decision;
            }
            continue;
        }
        // A leader cancelled before it answers frees the slot, so a waiter asks again.
        let guard_scope = scope.clone();
        let guard = DropGuard::new((), move |()| {
            let mut state = shared.consent();
            for wid in state.machine.cancel_cookie_check(flow, &guard_scope) {
                state.in_flight_waiters.remove(&wid);
            }
        });
        let answer = ask_cookie(shared, flow, kind, payload, action, server).await;
        // Hold `consent_write` from the epoch check through persisting and finishing, so a
        // revocation (forget-one-kind, reset, sign-out, reload — all of which bump the
        // epoch under the same lock) either lands before this yes is acted on, and the yes
        // is refused, or after it, and then revokes what it recorded. Without this, a
        // remembered yes answered just before a revocation would be written back to disk
        // and memory after it, resurrecting the revoked grant.
        let _write_guard = shared.consent_write();
        let revoked = shared.consent().epoch(kind) != epoch;
        // Persist remembered consent before mutating in-memory state (outside `Shared::consent`),
        // downgrading to remember=false if disk persistence fails so memory never diverges from disk.
        let wants_remember = matches!(answer, CookieAnswer::Allow { remember: true });
        let effective_answer = if wants_remember && !revoked {
            let (path, mut stored) = {
                let state = shared.consent();
                (state.path.clone(), state.machine.stored())
            };
            stored.grants.insert(scope.clone());
            if let Err(error) = persist_stored(&shared.fs, path.as_ref(), &stored) {
                warn!(%error, "consent not saved");
                CookieAnswer::Allow { remember: false }
            } else {
                CookieAnswer::Allow { remember: true }
            }
        } else {
            answer
        };
        let (decision, waiter_decision, waiters) = {
            let mut state = shared.consent();
            // A revoked leader frees its slot without finishing: finishing with a
            // synthetic Deny would record a flow answer the student never gave in
            // the new epoch, suppressing the very re-ask the revocation promised
            // ("asks every time again") for the flow-grant window — or, after a
            // sign-out/reload, planting the previous account's flow deny in the
            // next one's machine. Waiters still wake denied.
            let (leader_decision, waiter_decision, waiter_ids) = if revoked {
                (
                    ConsentDecision::Denied(DeniedWhy::Asked),
                    ConsentDecision::Denied(DeniedWhy::Flow),
                    state.machine.cancel_cookie_check(flow, &scope),
                )
            } else {
                let now = shared.unix_now();
                let finished =
                    state
                        .machine
                        .finish_cookie_check(flow, &scope, effective_answer, now);
                (
                    finished.leader_decision,
                    finished.waiter_decision,
                    finished.waiter_ids,
                )
            };
            let waiters: Vec<_> = waiter_ids
                .into_iter()
                .filter_map(|wid| state.in_flight_waiters.remove(&wid))
                .collect();
            DropGuard::dismiss(guard);
            (leader_decision, waiter_decision, waiters)
        };
        drop(_write_guard);
        for tx in waiters {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "waiter dropped its future before we replied"
            )]
            let _ = tx.send(waiter_decision);
        }
        return decision;
    }
}

/// Whether the session may go to a connected app for `ask`: only with the student on screen,
/// then a remembered cookie-only handover grant for `ask`'s exact server, or Approve on the
/// sheet. Logs the decision like [`allowed`], never the session.
pub(crate) async fn allowed_handover(shared: &Shared, flow: &str, mut ask: HandoverAsk) -> bool {
    ask.server = server_host(&ask.server);
    // As in `decide`: the shell callback runs lock-free first, then
    // watching/on-screen/unattended are re-read inside the deciding lock.
    let shell_unattended = shell_unattended(shared, flow);
    let (gate, epoch) = {
        let state = shared.consent();
        let shell_watching = shared.events.shell.watching();
        let is_attended = state.machine.is_attended(
            flow,
            shell_watching,
            shared.events.on_screen(),
            shell_unattended,
        );
        (
            state
                .machine
                .check_handover(flow, &ask.server, shell_watching, is_attended),
            state.epoch(CookieKind::Handover),
        )
    };
    // A remembered grant does not revive an expired request: show the Expired sheet and
    // refuse, exactly as the ask path does, instead of fetching a session nobody can take.
    let expired = ask
        .expires_at
        .is_some_and(|expires_at| expires_at <= shared.runtime.clock().now_ms());
    let decision = match gate {
        HandoverGateCheck::Decided(decision) if decision.is_sent() && expired => {
            // Shows the Expired sheet; its answer is always no.
            let _expired = ask_handover(shared, flow, ask).await;
            ConsentDecision::Denied(DeniedWhy::Asked)
        }
        // As on the approve path, a revocation that landed after the gate read the
        // remembered grant wins over it.
        HandoverGateCheck::Decided(decision)
            if decision.is_sent() && !epoch_unchanged(shared, epoch, CookieKind::Handover) =>
        {
            ConsentDecision::Denied(DeniedWhy::Flow)
        }
        HandoverGateCheck::Decided(decision) => decision,
        HandoverGateCheck::Ask => {
            if ask_handover(shared, flow, ask).await {
                ConsentDecision::Sent(SentWhy::Asked)
            } else {
                ConsentDecision::Denied(DeniedWhy::Asked)
            }
        }
    };
    info!(
        kind = CookieKind::Handover.as_str(),
        decision = decision.as_str(),
        "cookie consent"
    );
    decision.is_sent()
}

/// Tells the app how request `request_id`'s answer is going (notification and sheet phase).
pub(crate) fn handover_status(
    shared: &Shared,
    flow: &str,
    request_id: &str,
    status: HandoverStatus,
) {
    run_transition(shared, |state| {
        (
            (),
            state
                .machine
                .update_handover_status(flow, request_id, &status),
        )
    });
    shared.events.tell("handover_status", |e| {
        e.on_handover_status(flow.to_string(), request_id.to_string(), status);
    });
}

impl Core {
    /// Delivers the student's answer to consent prompt `id` (or closes a finished handover sheet).
    pub fn consent_answer(&self, flow: String, id: u64, answer: ConsentAnswer) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("consent_answer", &flow, || {
            answer_shared(&self.shared, id, answer);
            Ok(())
        });
    }

    /// The kinds with a remembered grant (tick projection only; grants are scope-exact).
    pub fn cookie_consent_remembered(&self, flow: String) -> Vec<CookieKind> {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("cookie_consent_remembered", &flow, || Ok(()));
        self.shared.consent().machine.remembered_kinds()
    }

    /// Remembers a yes for `kind` given in the app's own words (choosing Server fetch already
    /// says the cookie goes to the server). The tick is scoped to the cookie only, on the
    /// currently configured server: it never authorises the password, another action, or a
    /// different server later.
    pub fn remember_cookie_consent(&self, flow: String, kind: CookieKind) -> Result<(), CoreError> {
        traced_sync("remember_cookie_consent", &flow, || {
            let epoch = self.shared.consent().account_epoch;
            let server = server_host(&self.forwarding_server());
            if !server_identity_ok(&server) {
                // No usable server to scope the tick to: persisting it would write a
                // grant the machine refuses to remember (disk/memory divergence) and
                // still report success for a tick that reads off.
                return Err(CoreError::Other {
                    reason: "No server is configured, so this choice cannot be saved.".into(),
                });
            }
            let scope = ConsentScope::settings_cookie(kind, &server);
            let _write = self.shared.consent_write();
            account_epoch_unchanged(&self.shared, epoch)?;
            let (path, mut stored) = {
                let state = self.shared.consent();
                (state.path.clone(), state.machine.stored())
            };
            stored.grants.insert(scope.clone());
            persist_stored(&self.shared.fs, path.as_ref(), &stored)?;
            self.shared.consent().machine.remember(scope);
            info!(?kind, "cookie consent remembered");
            Ok(())
        })
    }

    /// Asks every time again for `kind` only (revokes all its scopes; other kinds stay).
    /// Open prompts of that kind are denied and in-flight yeses for it are invalidated, so
    /// the revocation cannot be undone by an answer already on its way back. If the
    /// revocation cannot be persisted, nothing is revoked and the error says so.
    pub fn forget_cookie_consent(&self, flow: String, kind: CookieKind) -> Result<(), CoreError> {
        traced_sync("forget_cookie_consent", &flow, || {
            let epoch = self.shared.consent().account_epoch;
            let _write = self.shared.consent_write();
            account_epoch_unchanged(&self.shared, epoch)?;
            let (path, mut stored) = {
                let state = self.shared.consent();
                (state.path.clone(), state.machine.stored())
            };
            stored.grants.retain(|scope| scope.kind != kind);
            persist_stored(&self.shared.fs, path.as_ref(), &stored)?;
            run_transition(&self.shared, |state| {
                state.bump_kind(kind);
                state.machine.forget_kind(kind);
                ((), cancel_cookie_prompts(state, Some(kind)))
            });
            info!(?kind, "cookie consent forgotten");
            Ok(())
        })
    }

    /// Asks every time again: every remembered and flow grant goes, open cookie prompts
    /// and an asking handover sheet are denied and in-flight yeses are invalidated.
    /// Regno sharing and a handover sheet already approved are not cookie consent and
    /// stay as they are.
    pub fn reset_cookie_consent(&self, flow: String) -> Result<(), CoreError> {
        traced_sync("reset_cookie_consent", &flow, || {
            let epoch = self.shared.consent().account_epoch;
            let _write = self.shared.consent_write();
            account_epoch_unchanged(&self.shared, epoch)?;
            // The file `load` read (and every remember writes), not merely the
            // one beside this core: removing a different path would leave the
            // loaded grants on disk to resurrect at the next load.
            let path = self
                .shared
                .consent()
                .path
                .clone()
                .unwrap_or_else(|| self.at(FILE));
            match self.shared.fs.remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    // As in `forget`: an overwrite with no grants is as good as
                    // a removal, and may land where the removal could not.
                    let empty = StoredConsent::default();
                    persist_stored(&self.shared.fs, Some(&path), &empty)
                        .map_err(|_| CoreError::from(error))?;
                }
                _ => {}
            }
            run_transition(&self.shared, |state| {
                state.bump_all_kinds();
                state.machine.forget_all();
                ((), cancel_cookie_prompts(state, None))
            });
            info!("cookie consent reset");
            Ok(())
        })
    }
}

#[cfg(test)]
pub(crate) mod tests;
