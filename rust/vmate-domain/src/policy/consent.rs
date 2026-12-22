//! The consent and sharing types and pure state machine: which cookie a server feature asks for,
//! what the student answered, prompt queuing/coalescing, flow-grant expiry, remembered grants,
//! handover sheet phases and the decision a send was made under. Every grant (remembered,
//! flow, in-flight coalescing) is scoped to the exact [`ConsentScope`] the student approved:
//! a cookie-only yes never authorises sending the password, another action, or another server.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use super::handover_board::{HandoverAsk, HandoverAsker, HandoverStatus, KeyKind};

/// How long an answer covers its exact scope in the rest of its flow (one screen's pages).
pub const FLOW_GRANT_S: i64 = 120;
/// Default consent prompt timeout in seconds when no tunable is configured.
pub const DEFAULT_WAIT_SECS: i32 = 60;

/// Why the VTOP session would leave the phone; part of a grant's [`ConsentScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum CookieKind {
    /// The server checking who the student is (Server page, Connected apps, forwarding).
    Account,
    /// A connected app asking for a live session.
    Handover,
}

impl CookieKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Handover => "handover",
        }
    }
}

/// On-disk format for `consent.json`: `{"grants":[{kind,payload,action,server}, ...]}`.
///
/// Legacy files held kind-only ticks (`{"remembered":["account"]}`) that named no payload,
/// action or server; they are parsed only so the file still opens, never honoured (the student
/// is asked again, and the next write drops them). Honouring one would let a cookie-only yes
/// authorise a later cookie+password send.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredConsent {
    #[serde(default)]
    pub grants: BTreeSet<ConsentScope>,
    /// Pre-scoping kind-only ticks: read-and-drop, never a grant.
    #[serde(default, rename = "remembered", skip_serializing)]
    pub legacy_remembered: Vec<CookieKind>,
}

/// What leaves the phone when cookie consent is granted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum CookiePayload {
    /// Only the VTOP session cookie.
    Cookie,
    /// The VTOP session cookie and the saved password.
    CookieAndPassword,
}

/// The exact send a consent grant covers. Grants match on the whole scope, never on the kind
/// alone: approving `Cookie` for one action on one server authorises neither
/// `CookieAndPassword`, nor another action, nor another server.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ConsentScope {
    pub kind: CookieKind,
    pub payload: CookiePayload,
    /// The action as shown on the prompt (e.g. "Save your VTOP password for offline sign-in").
    pub action: String,
    /// The server host as shown on the prompt.
    pub server: String,
}

/// Canonical action for the settings "send my cookie to the server" tick ([`CookieKind::Account`]).
pub const ACCOUNT_COOKIE_ACTION: &str = "Send your VTOP session cookie to the server";
/// Canonical action for a connected-app handover ([`CookieKind::Handover`]).
pub const HANDOVER_COOKIE_ACTION: &str = "Give a connected app your VTOP session";

/// The action as the student reads it: trimmed, with control, bidi-format and
/// other invisible format characters removed, so a caller-supplied action can
/// neither break the prompt layout (line/paragraph separators) nor visually
/// reorder/spoof its own wording (zero-width and word-joiner characters made
/// two differently-scoped actions read identically, and an action of nothing
/// but them read as blank while still naming a grantable purpose). Applied
/// identically to the prompt and the grant scope, so the two can never differ
/// by invisible spelling.
fn clean_action(action: &str) -> String {
    action
        .trim()
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{00ad}'
                        | '\u{034f}'
                        | '\u{061c}'
                        | '\u{115f}'..='\u{1160}'
                        | '\u{17b4}'..='\u{17b5}'
                        | '\u{180e}'
                        | '\u{200b}'..='\u{200f}'
                        | '\u{2028}'..='\u{202e}'
                        | '\u{2060}'..='\u{206f}'
                        | '\u{2800}'
                        | '\u{fe00}'..='\u{fe0f}'
                        | '\u{feff}'
                        | '\u{fff9}'..='\u{fffb}'
                        | '\u{fffc}'
                        | '\u{e0001}'
                        | '\u{e0020}'..='\u{e007f}'
                        | '\u{e0100}'..='\u{e01ef}'
                )
        })
        .collect::<String>()
        .trim()
        .to_owned()
}

/// A handover ask as the approve sheet may show it, whatever path built it
/// (FCM data is cleaned in `push_asker`; a `sessions:pending` listing is
/// server-supplied too): the label cannot break the layout or visually
/// reorder who is asking, only an IP-shaped address is shown as one, and the
/// server is the canonical origin — never a credential-bearing URL.
fn clean_handover_ask(mut ask: HandoverAsk) -> HandoverAsk {
    ask.request_id = ask.request_id.trim().to_owned();
    ask.server = host(&ask.server);
    ask.asker = ask.asker.and_then(clean_asker);
    ask
}

/// One asker as the sheet may show it; None when the label cleans to blank.
fn clean_asker(mut asker: HandoverAsker) -> Option<HandoverAsker> {
    asker.key_label = clean_action(&asker.key_label)
        .chars()
        .take(128)
        .collect::<String>()
        .trim()
        .to_owned();
    if let Some(ip) = asker.ip.as_mut() {
        ip.address = ip.address.trim().to_owned();
        if ip.address.len() > 45 || ip.address.parse::<std::net::IpAddr>().is_err() {
            asker.ip = None;
        }
    }
    (!asker.key_label.is_empty()).then_some(asker)
}

/// Whether a canonical server identity actually names a server. An empty identity,
/// a scheme with no host (`"https:"`, `"https://"`, `"https://:8443"`, `"https://.."`),
/// a malformed bracketed host (`"https://[]:8443"`, `"https://[::1"`) or one carrying
/// whitespace/control characters names nothing the student could recognise on a prompt,
/// so a grant for it must never be honoured: every differently-broken server spelling
/// would otherwise collapse onto the same identity and share one remembered yes.
fn server_identity_ok(server: &str) -> bool {
    if server.is_empty()
        || server.ends_with(':')
        || server.chars().any(|c| c.is_control() || c.is_whitespace())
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

/// Whether a canonical scope names both a server and an action. An empty action
/// (blank, or only control/bidi characters `clean_action` removed) distinguishes
/// no purpose from any other, so a grant for it must never be honoured either:
/// two different sends that both forgot their action would share one yes, and
/// the prompt would not say what the student was approving.
fn scope_ok(scope: &ConsentScope) -> bool {
    server_identity_ok(&scope.server) && !scope.action.is_empty()
}

impl ConsentScope {
    pub fn new(kind: CookieKind, payload: CookiePayload, action: &str, server: &str) -> Self {
        Self {
            kind,
            payload,
            action: clean_action(action),
            // Server identity is the canonical origin/host (see [`host`]), whatever
            // spelling the caller passed: userinfo, path, query and fragment never
            // ride into a persisted grant or onto the prompt, and case/default-port
            // spellings of one server are one scope — never two, and never a
            // credential-bearing string stored in `consent.json`.
            server: host(server),
        }
    }

    /// This scope in canonical form, for scopes that bypassed [`ConsentScope::new`]
    /// (deserialised from `consent.json`, or built as a struct literal).
    fn canonical(&self) -> Self {
        Self::new(self.kind, self.payload, &self.action, &self.server)
    }

    /// The cookie-only scope a kind-only settings tick stands for, on `server`: the tick says
    /// the cookie may go to that server, and nothing about the password or any other action.
    pub fn settings_cookie(kind: CookieKind, server: &str) -> Self {
        let action = match kind {
            CookieKind::Account => ACCOUNT_COOKIE_ACTION,
            CookieKind::Handover => HANDOVER_COOKIE_ACTION,
        };
        Self::new(kind, CookiePayload::Cookie, action, server)
    }
}

/// The student's answer to a cookie dialog. Denials are never remembered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum CookieAnswer {
    Deny,
    Allow { remember: bool },
}

/// The phase of a connected app's approve sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum HandoverSheetPhase {
    Asking,
    Sending,
    Sent,
    Failed { reason: String },
    Expired,
}

/// The consent prompt to show now, in the shell.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum ConsentAsk {
    #[default]
    None,
    Cookie {
        id: u64,
        flow: String,
        kind: CookieKind,
        payload: CookiePayload,
        action: String,
        server: String,
    },
    Regno {
        id: u64,
        flow: String,
    },
    Handover {
        id: u64,
        flow: String,
        ask: HandoverAsk,
        phase: HandoverSheetPhase,
    },
}

/// The student's answer to a connected-app handover sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum HandoverAnswer {
    Approve,
    Deny,
    /// Closed a finished/expired sheet (or dismissed while asking, treated as deny).
    Dismiss,
}

/// The student's typed answer to a [`ConsentAsk`], sent to `Core::consent_answer`.
/// Each variant carries only the answers valid for its prompt kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum ConsentAnswer {
    Cookie { answer: CookieAnswer },
    Regno { answer: RegnoAnswer },
    Handover { answer: HandoverAnswer },
}

/// Whether this install may share the signed-in student's registration number with our server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum RegnoSharing {
    /// Never asked (fresh sign-in): the first use asks.
    Unasked,
    Shared,
    /// "Not now", or turned off in Settings: a feature that needs it asks again.
    Declined,
}

/// What the registration-number sheet produced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum RegnoAnswer {
    Share,
    NotNow,
    /// Closed without an answer (timed out, swiped away, app left): nothing changes.
    Dismissed,
}

/// When to show the registration-number sharing sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(all(feature = "ffi", feature = "remote-server"), boltffi::data)]
pub enum RegnoAsk {
    /// After a sign-in or at open: only while never asked.
    FirstTime,
    /// A feature that needs it (Server account, Connected apps, forwarding): also after a "Not now".
    ForFeature,
}

/// The log's spelling.
impl RegnoSharing {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unasked => "unasked",
            Self::Shared => "shared",
            Self::Declined => "declined",
        }
    }
}

/// The log's spelling.
impl RegnoAnswer {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Share => "share",
            Self::NotNow => "not_now",
            Self::Dismissed => "dismissed",
        }
    }
}

/// Pure decision classification for cookie consent checks; matches stable log strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsentDecision {
    Sent(SentWhy),
    Denied(DeniedWhy),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentWhy {
    Remembered,
    /// A yes earlier in the same flow.
    Flow,
    Asked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeniedWhy {
    NoGate,
    Unattended,
    /// A no earlier in the same flow.
    Flow,
    /// A quiet call with nothing remembered.
    Quiet,
    Asked,
    Error,
}

impl ConsentDecision {
    pub const fn is_sent(self) -> bool {
        matches!(self, Self::Sent(_))
    }

    /// Stable spelling used in structured logs.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sent(SentWhy::Remembered) => "sent_remembered",
            Self::Sent(SentWhy::Flow) => "sent_flow",
            Self::Sent(SentWhy::Asked) => "sent_asked",
            Self::Denied(DeniedWhy::NoGate) => "denied_no_gate",
            Self::Denied(DeniedWhy::Unattended) => "denied_unattended",
            Self::Denied(DeniedWhy::Flow) => "denied_flow",
            Self::Denied(DeniedWhy::Quiet) => "denied_quiet",
            Self::Denied(DeniedWhy::Asked) => "denied_asked",
            Self::Denied(DeniedWhy::Error) => "denied_error",
        }
    }
}

impl fmt::Display for ConsentDecision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The canonical server identity of `url`, for the consent dialog and grant scope (""
/// when there is none). The scheme is part of the identity: dropping it (the old
/// host-only form) meant a remembered yes for `https://host` also authorised sending
/// the cookie — or cookie and password — to `http://host` if the configured server was
/// ever downgraded, and the prompt could not show the difference. The port stays (a
/// different port is a different server); userinfo goes, so credentials in a server or
/// proxy URL are never shown on the prompt or written to a log, and
/// `https://trusted.example@evil.example` reads as the `evil.example` it really is.
/// Scheme/host case and a trailing DNS dot are canonicalised away.
pub fn host(url: &str) -> String {
    let trimmed = url.trim();
    let (scheme, rest) = match trimmed.split_once("://") {
        Some((scheme, rest)) => {
            // A `://` with no valid scheme before it (`"://host"`, `"foo_bar://host"`,
            // `"123://host"`) names no server this build can recognise. Dropping the
            // broken scheme and keeping the bare host would collapse it onto a
            // bare-host grant the student gave for a different spelling entirely.
            let valid = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
            if !valid {
                return String::new();
            }
            (Some(scheme.to_ascii_lowercase()), rest)
        }
        None => (None, trimmed),
    };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host)
        .trim()
        .to_ascii_lowercase();
    // `host.example.` is `host.example` (also before a port: `host.example.:8443`).
    // Every trailing dot goes, not one: stripping a single dot left
    // `host.example..` as `host.example.`, a second identity for one server that
    // a reload then dropped as non-canonical, and `..` as the nameless `.`.
    let authority = if authority.starts_with('[') {
        authority
    } else {
        match authority.rsplit_once(':') {
            Some((name, port)) if !name.contains(':') => {
                format!("{}:{port}", name.trim_end_matches('.'))
            }
            _ => authority.trim_end_matches('.').to_owned(),
        }
    };
    // A numeric port is canonicalised (`:0443` is `:443`) and the scheme's default
    // port dropped, so `https://host:443` and `https://host` are one server identity
    // instead of two scopes that re-ask — or, worse, a remembered yes that silently
    // does not cover the spelling the next call happens to use.
    let authority = canonical_port(&authority, scheme.as_deref());
    let identity = match scheme {
        Some(scheme) if !authority.is_empty() => format!("{scheme}://{authority}"),
        _ => authority,
    };
    // An authority that names no host (`https://:8443`, `https://[]:8443`, a host
    // carrying whitespace) is no identity at all, never a promptable server.
    if server_identity_ok(&identity) {
        identity
    } else {
        String::new()
    }
}

/// `authority` with a numeric port normalised and the scheme's default port removed.
/// A non-numeric or out-of-range port is left verbatim: it is not a server a client
/// could reach, and merging it into a reachable identity would widen a grant.
fn canonical_port(authority: &str, scheme: Option<&str>) -> String {
    let (name, port) = if let Some(rest) = authority.strip_prefix('[') {
        match rest.split_once(']') {
            Some((_, "")) => return authority.to_owned(),
            Some((inside, after)) => match after.strip_prefix(':') {
                Some(port) => (format!("[{inside}]"), port),
                None => return authority.to_owned(),
            },
            None => return authority.to_owned(),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((name, port)) if !name.contains(':') => (name.to_owned(), port),
            _ => return authority.to_owned(),
        }
    };
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) {
        return authority.to_owned();
    }
    let Ok(port) = port.parse::<u32>() else {
        return authority.to_owned();
    };
    if port > 65_535 {
        return authority.to_owned();
    }
    let is_default = matches!(
        (scheme, port),
        (Some("https" | "wss"), 443) | (Some("http" | "ws"), 80)
    );
    if is_default {
        name
    } else {
        format!("{name}:{port}")
    }
}

/// Longest a consent prompt may wait: the `CookieAsk` tunable's maximum (300 s).
const MAX_WAIT_MS: u64 = 300_000;

/// Converts the `CookieAsk` tunable (seconds) into a bounded wait duration in
/// milliseconds, clamped to `1..=300` s so a corrupt/out-of-range value can neither
/// dismiss the prompt instantly nor park it (and its waiters) for years.
pub fn wait_ms(tunable_secs: i32) -> u64 {
    (u64::try_from(tunable_secs.clamp(1, 300)).unwrap_or(60) * 1000).min(MAX_WAIT_MS)
}

/// Caps the handover sheet wait time against the request's `expires_at` (unix ms) and
/// the same maximum as [`wait_ms`], whatever wait the caller computed.
pub fn handover_timeout_ms(wait_ms: u64, expires_at: Option<i64>, now_ms: i64) -> u64 {
    let wait_ms = wait_ms.min(MAX_WAIT_MS);
    expires_at.map_or(wait_ms, |exp| {
        wait_ms.min(u64::try_from(exp.saturating_sub(now_ms).max(0)).unwrap_or(0))
    })
}

/// Extracts a [`CookieAnswer`] from a shell [`ConsentAnswer`]; flags mismatched prompt kinds.
pub fn map_cookie_answer(answer: ConsentAnswer) -> (CookieAnswer, bool) {
    match answer {
        ConsentAnswer::Cookie { answer } => (answer, false),
        _ => (CookieAnswer::Deny, true),
    }
}

/// Extracts a [`RegnoAnswer`] from a shell [`ConsentAnswer`]; flags mismatched prompt kinds.
pub fn map_regno_answer(answer: ConsentAnswer) -> (RegnoAnswer, bool) {
    match answer {
        ConsentAnswer::Regno { answer } => (answer, false),
        _ => (RegnoAnswer::Dismissed, true),
    }
}

/// Extracts a handover approval boolean from a shell [`ConsentAnswer`]; flags mismatched kinds.
pub fn map_handover_answer(answer: ConsentAnswer) -> (bool, bool) {
    match answer {
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Approve,
        } => (true, false),
        ConsentAnswer::Handover {
            answer: HandoverAnswer::Deny | HandoverAnswer::Dismiss,
        } => (false, false),
        _ => (false, true),
    }
}

/// Structured UI/audit log events emitted by [`ConsentMachine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentUiLog {
    CookieShown {
        flow: String,
        kind: CookieKind,
    },
    CookieAnswered {
        flow: String,
        kind: CookieKind,
        send: bool,
        remember: bool,
    },
    RegnoShown {
        flow: String,
    },
    RegnoAnswered {
        flow: String,
        answer: RegnoAnswer,
    },
    HandoverShown {
        flow: String,
        via: &'static str,
        ip_seen: String,
    },
    HandoverAnswered {
        flow: String,
        approve: bool,
    },
    HandoverStatus {
        flow: String,
        status: &'static str,
    },
    UnexpectedAnswer {
        id: u64,
        prompt: &'static str,
        answer: ConsentAnswer,
    },
}

/// Effects returned by [`ConsentMachine`] transitions for the shell/runtime driver to execute.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsentEffect {
    /// Push the updated prompt view to the shell.
    Push(ConsentAsk),
    /// Resolve all waiters attached to a cookie prompt.
    ResolveCookie {
        waiter_ids: Vec<u64>,
        answer: CookieAnswer,
    },
    /// Resolve the waiter attached to a regno prompt.
    ResolveRegno { prompt_id: u64, answer: RegnoAnswer },
    /// Resolve the waiter attached to a handover prompt.
    ResolveHandover { prompt_id: u64, approved: bool },
    /// Emit a structured UI event or warning log.
    Log(ConsentUiLog),
}

/// Result of evaluating a cookie send gate before prompting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CookieGateCheck {
    Decided(ConsentDecision),
    WaitInFlight { waiter_id: u64 },
    AskLeader,
}

/// Result of completing a leader cookie prompt in [`ConsentMachine::finish_cookie_check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieCheckFinished {
    pub leader_decision: ConsentDecision,
    pub waiter_decision: ConsentDecision,
    pub waiter_ids: Vec<u64>,
    pub save_remembered: bool,
}

/// Result of evaluating a handover send gate before prompting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandoverGateCheck {
    Decided(ConsentDecision),
    Ask,
}

/// Result of opening (or coalescing into) a cookie prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedCookiePrompt {
    pub prompt_id: u64,
    pub waiter_id: u64,
    pub effects: Vec<ConsentEffect>,
}

/// Result of opening a regno or handover prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedPrompt {
    pub prompt_id: u64,
    pub effects: Vec<ConsentEffect>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingCookiePrompt {
    id: u64,
    flow: String,
    kind: CookieKind,
    payload: CookiePayload,
    action: String,
    server: String,
    waiters: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingRegnoPrompt {
    id: u64,
    flow: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PendingHandoverPrompt {
    id: u64,
    flow: String,
    ask: HandoverAsk,
    phase: HandoverSheetPhase,
    awaiting_answer: bool,
}

/// Pure consent state machine: prompt queue, coalescing, waiter bookkeeping, scope-exact
/// flow/remembered grants and `ConsentAsk` projection. Zero I/O, zero locks, zero clocks.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConsentMachine {
    /// Remembered ("don't ask again") grants, each for one exact scope.
    remembered: BTreeSet<ConsentScope>,
    /// The answer in a flow for one exact scope, and when (unix seconds).
    answered: BTreeMap<(String, ConsentScope), (i64, bool)>,
    /// Waiter ids for an in-flight `ask_cookie` of `(flow, scope)`, so concurrent calls for the
    /// same scope share one prompt (a different payload/action/server asks separately).
    in_flight: BTreeMap<(String, ConsentScope), Vec<u64>>,
    /// Rust-marked unattended flows (background sync, sweep, tests).
    unattended: BTreeSet<String>,
    next_id: u64,
    next_waiter: u64,
    cookie_prompts: Vec<PendingCookiePrompt>,
    regno_prompt: Option<PendingRegnoPrompt>,
    handover_prompt: Option<PendingHandoverPrompt>,
    last_pushed: ConsentAsk,
}

impl ConsentMachine {
    fn alloc_id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }

    fn alloc_waiter(&mut self) -> u64 {
        self.next_waiter = self.next_waiter.saturating_add(1);
        self.next_waiter
    }

    /// Replaces the remembered grants loaded from disk (`consent.json`), canonicalised
    /// so a spelling variant in the file matches the scope a prompt would build.
    /// (Pre-origin grants stored as a bare host stop matching an `https://…` scope and
    /// are simply asked again — fail-closed, never widened to the new identity.)
    pub fn load_remembered(&mut self, remembered: BTreeSet<ConsentScope>) {
        self.remembered = remembered
            .into_iter()
            .map(|scope| scope.canonical())
            .filter(scope_ok)
            .collect();
    }

    /// Snapshot of the remembered grants for persisting to `consent.json`.
    pub fn stored(&self) -> StoredConsent {
        StoredConsent {
            grants: self.remembered.clone(),
            legacy_remembered: Vec::new(),
        }
    }

    /// The kinds with at least one remembered grant (the shell's tick projection; a kind here
    /// authorises nothing by itself — only its exact scopes do).
    pub fn remembered_kinds(&self) -> Vec<CookieKind> {
        let mut kinds: Vec<CookieKind> = Vec::new();
        for scope in &self.remembered {
            if !kinds.contains(&scope.kind) {
                kinds.push(scope.kind);
            }
        }
        kinds
    }

    pub fn is_remembered(&self, scope: &ConsentScope) -> bool {
        let scope = scope.canonical();
        scope_ok(&scope) && self.remembered.contains(&scope)
    }

    pub fn remember(&mut self, scope: ConsentScope) {
        let scope = scope.canonical();
        if scope_ok(&scope) {
            self.remembered.insert(scope);
        }
    }

    /// Revokes every grant and flow answer of `kind` (revocation may be broader than a grant).
    pub fn forget_kind(&mut self, kind: CookieKind) {
        self.remembered.retain(|scope| scope.kind != kind);
        self.answered.retain(|(_, scope), _| scope.kind != kind);
    }

    pub fn forget_all(&mut self) {
        self.remembered.clear();
        self.answered.clear();
    }

    pub fn mark_unattended(&mut self, flow: String) {
        self.unattended.insert(flow);
    }

    pub fn unmark_unattended(&mut self, flow: &str) {
        self.unattended.remove(flow);
    }

    pub fn is_unattended(&self, flow: &str) -> bool {
        self.unattended.contains(flow)
    }

    pub fn has_unattended(&self) -> bool {
        !self.unattended.is_empty()
    }

    /// Whether `flow` has the student on screen.
    pub fn is_attended(
        &self,
        flow: &str,
        shell_watching: bool,
        on_screen: bool,
        shell_unattended: bool,
    ) -> bool {
        !flow.is_empty()
            && shell_watching
            && on_screen
            && !self.unattended.contains(flow)
            && !shell_unattended
    }

    pub fn cookie_prompt_count(&self) -> usize {
        self.cookie_prompts.len()
    }

    /// Highest-priority consent prompt to show now:
    /// active handover asking > first cookie prompt > regno prompt > non-asking handover sheet.
    pub fn current_ask(&self) -> ConsentAsk {
        if let Some(handover) = &self.handover_prompt
            && handover.phase == HandoverSheetPhase::Asking
        {
            return ConsentAsk::Handover {
                id: handover.id,
                flow: handover.flow.clone(),
                ask: handover.ask.clone(),
                phase: handover.phase.clone(),
            };
        }
        if let Some(cookie) = self.cookie_prompts.first() {
            return ConsentAsk::Cookie {
                id: cookie.id,
                flow: cookie.flow.clone(),
                kind: cookie.kind,
                payload: cookie.payload,
                action: cookie.action.clone(),
                server: cookie.server.clone(),
            };
        }
        if let Some(regno) = &self.regno_prompt {
            return ConsentAsk::Regno {
                id: regno.id,
                flow: regno.flow.clone(),
            };
        }
        if let Some(handover) = &self.handover_prompt {
            return ConsentAsk::Handover {
                id: handover.id,
                flow: handover.flow.clone(),
                ask: handover.ask.clone(),
                phase: handover.phase.clone(),
            };
        }
        ConsentAsk::None
    }

    fn push_if_changed(&mut self, effects: &mut Vec<ConsentEffect>) {
        let now = self.current_ask();
        if now != self.last_pushed {
            self.last_pushed = now.clone();
            effects.push(ConsentEffect::Push(now));
        }
    }

    /// Evaluates whether a cookie send for `(flow, scope)` is decided immediately, should wait
    /// on an in-flight leader for the same `(flow, scope)`, or becomes the leader that asks.
    /// A remembered/flow yes for any other scope (payload, action or server) decides nothing.
    pub fn begin_cookie_check(
        &mut self,
        flow: &str,
        scope: &ConsentScope,
        ask: bool,
        shell_watching: bool,
        is_attended: bool,
        now_s: i64,
    ) -> CookieGateCheck {
        use ConsentDecision::{Denied, Sent};
        let scope = scope.canonical();
        let scope = &scope;
        self.answered
            .retain(|_, (at, _)| now_s >= *at && now_s.saturating_sub(*at) < FLOW_GRANT_S);
        if flow.is_empty() || !shell_watching {
            return CookieGateCheck::Decided(Denied(DeniedWhy::NoGate));
        }
        if !scope_ok(scope) {
            // No recognisable server (or no action) to name on a prompt: never ask,
            // never send.
            return CookieGateCheck::Decided(Denied(DeniedWhy::Error));
        }
        if !is_attended {
            // Account checks and handovers always require the student watching.
            return CookieGateCheck::Decided(Denied(DeniedWhy::Unattended));
        }
        if self.remembered.contains(scope) {
            return CookieGateCheck::Decided(Sent(SentWhy::Remembered));
        }
        let key = (flow.to_owned(), scope.clone());
        // Checked before `!ask`: a quiet call rides on a yes earlier in its flow, for the
        // exact scope that was approved.
        match self.answered.get(&key) {
            Some((_, true)) => return CookieGateCheck::Decided(Sent(SentWhy::Flow)),
            Some((_, false)) => return CookieGateCheck::Decided(Denied(DeniedWhy::Flow)),
            None => {}
        }
        if !ask {
            return CookieGateCheck::Decided(Denied(DeniedWhy::Quiet));
        }
        match self.in_flight.entry(key) {
            Entry::Occupied(mut entry) => {
                let waiter_id = self.next_waiter.saturating_add(1);
                self.next_waiter = waiter_id;
                entry.get_mut().push(waiter_id);
                CookieGateCheck::WaitInFlight { waiter_id }
            }
            Entry::Vacant(entry) => {
                entry.insert(Vec::new());
                CookieGateCheck::AskLeader
            }
        }
    }

    /// Records the leader's cookie prompt result and wakes any coalesced followers.
    pub fn finish_cookie_check(
        &mut self,
        flow: &str,
        scope: &ConsentScope,
        answer: CookieAnswer,
        now_s: i64,
    ) -> CookieCheckFinished {
        use ConsentDecision::{Denied, Sent};
        let scope = scope.canonical();
        let scope = &scope;
        let key = (flow.to_owned(), scope.clone());
        // Only a leader `begin_cookie_check` actually opened may record an answer:
        // a finish with no in-flight entry (cancelled leader, double finish, or a
        // caller that never asked) records no flow/remembered grant and sends
        // nothing, so a late yes cannot resurrect a grant a revocation just cleared.
        let Some(waiter_ids) = self.in_flight.remove(&key) else {
            return CookieCheckFinished {
                leader_decision: Denied(DeniedWhy::Error),
                waiter_decision: Denied(DeniedWhy::Error),
                waiter_ids: Vec::new(),
                save_remembered: false,
            };
        };
        if flow.is_empty() || !scope_ok(scope) {
            // `begin_cookie_check` never opens a leader for these; if one is
            // somehow finished anyway, its yes records and sends nothing.
            return CookieCheckFinished {
                leader_decision: Denied(DeniedWhy::Error),
                waiter_decision: Denied(DeniedWhy::Error),
                waiter_ids,
                save_remembered: false,
            };
        }
        let send = matches!(answer, CookieAnswer::Allow { .. });
        self.answered.insert(key.clone(), (now_s, send));
        let save_remembered = if let CookieAnswer::Allow { remember: true } = answer
            && scope_ok(scope)
        {
            self.remembered.insert(scope.clone());
            true
        } else {
            false
        };
        let (leader_decision, waiter_decision) = if send {
            (Sent(SentWhy::Asked), Sent(SentWhy::Flow))
        } else {
            (Denied(DeniedWhy::Asked), Denied(DeniedWhy::Flow))
        };
        CookieCheckFinished {
            leader_decision,
            waiter_decision,
            waiter_ids,
            save_remembered,
        }
    }

    /// Frees the in-flight leader slot after the leader was cancelled before answering; returns
    /// any queued follower waiter ids so their channels drop and they re-evaluate.
    pub fn cancel_cookie_check(&mut self, flow: &str, scope: &ConsentScope) -> Vec<u64> {
        self.in_flight
            .remove(&(flow.to_owned(), scope.canonical()))
            .unwrap_or_default()
    }

    /// Evaluates whether a connected-app handover to `server` is already decided or needs the
    /// approve sheet. Only a remembered cookie-only handover grant for that exact server
    /// decides it; a tick for another server (or kind) asks again.
    pub fn check_handover(
        &self,
        flow: &str,
        server: &str,
        shell_watching: bool,
        is_attended: bool,
    ) -> HandoverGateCheck {
        use ConsentDecision::{Denied, Sent};
        if flow.is_empty() || !shell_watching {
            HandoverGateCheck::Decided(Denied(DeniedWhy::NoGate))
        } else if !server_identity_ok(&host(server)) {
            HandoverGateCheck::Decided(Denied(DeniedWhy::Error))
        } else if !is_attended {
            HandoverGateCheck::Decided(Denied(DeniedWhy::Unattended))
        } else if self
            .remembered
            .contains(&ConsentScope::settings_cookie(CookieKind::Handover, server))
        {
            HandoverGateCheck::Decided(Sent(SentWhy::Remembered))
        } else {
            HandoverGateCheck::Ask
        }
    }

    /// Enqueues a cookie prompt (coalescing identical `(kind, payload, action, server)` asks).
    pub fn open_cookie_prompt(
        &mut self,
        flow: &str,
        kind: CookieKind,
        payload: CookiePayload,
        action: &str,
        server: &str,
    ) -> OpenedCookiePrompt {
        // Same canonicalisation as the grant scope, so the prompt the student reads
        // and the scope their answer covers cannot differ by spelling alone, and
        // identical asks coalesce instead of stacking duplicate dialogs.
        let action = clean_action(action);
        let action = action.as_str();
        let server = host(server);
        let waiter_id = self.alloc_waiter();
        let mut effects = Vec::new();
        let prompt_id = if let Some(existing) = self.cookie_prompts.iter_mut().find(|p| {
            p.kind == kind && p.payload == payload && p.action == action && p.server == server
        }) {
            existing.waiters.push(waiter_id);
            existing.id
        } else {
            let id = self.alloc_id();
            self.cookie_prompts.push(PendingCookiePrompt {
                id,
                flow: flow.to_owned(),
                kind,
                payload,
                action: action.to_owned(),
                server,
                waiters: vec![waiter_id],
            });
            effects.push(ConsentEffect::Log(ConsentUiLog::CookieShown {
                flow: flow.to_owned(),
                kind,
            }));
            id
        };
        self.push_if_changed(&mut effects);
        OpenedCookiePrompt {
            prompt_id,
            waiter_id,
            effects,
        }
    }

    /// Removes a cancelled cookie waiter; closes the prompt if it was the last waiter.
    pub fn drop_cookie_waiter(&mut self, prompt_id: u64, waiter_id: u64) -> Vec<ConsentEffect> {
        if let Some(pos) = self.cookie_prompts.iter().position(|p| p.id == prompt_id)
            && let Some(prompt) = self.cookie_prompts.get_mut(pos)
        {
            prompt.waiters.retain(|wid| *wid != waiter_id);
            if prompt.waiters.is_empty() {
                self.cookie_prompts.remove(pos);
            }
        }
        let mut effects = Vec::new();
        self.push_if_changed(&mut effects);
        effects
    }

    /// Opens the registration-number prompt, dismissing any earlier open regno prompt.
    pub fn open_regno_prompt(&mut self, flow: &str) -> OpenedPrompt {
        let id = self.alloc_id();
        let mut effects = Vec::new();
        if let Some(old) = self.regno_prompt.replace(PendingRegnoPrompt {
            id,
            flow: flow.to_owned(),
        }) {
            effects.push(ConsentEffect::Log(ConsentUiLog::RegnoAnswered {
                flow: old.flow,
                answer: RegnoAnswer::Dismissed,
            }));
            effects.push(ConsentEffect::ResolveRegno {
                prompt_id: old.id,
                answer: RegnoAnswer::Dismissed,
            });
        }
        effects.push(ConsentEffect::Log(ConsentUiLog::RegnoShown {
            flow: flow.to_owned(),
        }));
        self.push_if_changed(&mut effects);
        OpenedPrompt {
            prompt_id: id,
            effects,
        }
    }

    /// Removes the regno prompt if `prompt_id` is still active.
    pub fn drop_regno_prompt(&mut self, prompt_id: u64) -> Vec<ConsentEffect> {
        if self
            .regno_prompt
            .as_ref()
            .is_some_and(|p| p.id == prompt_id)
        {
            self.regno_prompt = None;
        }
        let mut effects = Vec::new();
        self.push_if_changed(&mut effects);
        effects
    }

    /// Opens a handover approve sheet, resolving any replaced asking prompt as denied.
    pub fn open_handover_prompt(&mut self, flow: &str, ask: HandoverAsk) -> OpenedPrompt {
        let ask = clean_handover_ask(ask);
        let id = self.alloc_id();
        let via = ask.asker.as_ref().map_or("-", |a| match a.via {
            KeyKind::Browser => "browser",
            KeyKind::Mcp => "mcp",
        });
        let ip_seen = ask
            .asker
            .as_ref()
            .and_then(|a| a.ip.as_ref())
            .map_or_else(|| "null".to_owned(), |ip| ip.seen.to_string());
        let mut effects = Vec::new();
        if let Some(old) = self.handover_prompt.replace(PendingHandoverPrompt {
            id,
            flow: flow.to_owned(),
            ask,
            phase: HandoverSheetPhase::Asking,
            awaiting_answer: true,
        }) && old.awaiting_answer
        {
            effects.push(ConsentEffect::ResolveHandover {
                prompt_id: old.id,
                approved: false,
            });
        }
        effects.push(ConsentEffect::Log(ConsentUiLog::HandoverShown {
            flow: flow.to_owned(),
            via,
            ip_seen,
        }));
        self.push_if_changed(&mut effects);
        OpenedPrompt {
            prompt_id: id,
            effects,
        }
    }

    /// Removes an asking handover prompt if `prompt_id` is still in `Asking`.
    pub fn drop_handover_prompt(&mut self, prompt_id: u64) -> Vec<ConsentEffect> {
        if self
            .handover_prompt
            .as_ref()
            .is_some_and(|p| p.id == prompt_id && p.phase == HandoverSheetPhase::Asking)
        {
            self.handover_prompt = None;
        }
        let mut effects = Vec::new();
        self.push_if_changed(&mut effects);
        effects
    }

    /// Moves a timed-out asking handover prompt to [`HandoverSheetPhase::Expired`].
    pub fn expire_handover_prompt(&mut self, prompt_id: u64) -> Vec<ConsentEffect> {
        if let Some(prompt) = self.handover_prompt.as_mut()
            && prompt.id == prompt_id
            && prompt.phase == HandoverSheetPhase::Asking
        {
            prompt.awaiting_answer = false;
            prompt.phase = HandoverSheetPhase::Expired;
        }
        let mut effects = Vec::new();
        self.push_if_changed(&mut effects);
        effects
    }

    /// Updates the handover sheet phase for `request_id` after approval.
    pub fn update_handover_status(
        &mut self,
        flow: &str,
        request_id: &str,
        status: &HandoverStatus,
    ) -> Vec<ConsentEffect> {
        let status_name = match status {
            HandoverStatus::Fetching { .. } => "fetching",
            HandoverStatus::Sent => "sent",
            HandoverStatus::Failed { .. } => "failed",
        };
        let mut effects = vec![ConsentEffect::Log(ConsentUiLog::HandoverStatus {
            flow: flow.to_owned(),
            status: status_name,
        })];
        // Only a sheet still sending may move: `Sent`/`Failed`/`Expired` are
        // terminal, so a late or replayed status for the same request id can
        // neither resurrect an expired sheet as sending/sent nor rewrite a
        // finished outcome.
        if let Some(prompt) = self.handover_prompt.as_mut()
            && prompt.phase == HandoverSheetPhase::Sending
            && prompt.ask.request_id == request_id.trim()
        {
            // A Fetching status may carry the asker the sheet opened
            // without (or fresher than it had): show who the session is
            // actually going to, cleaned like an opening ask. A blank
            // label never erases a known asker.
            if let HandoverStatus::Fetching {
                asker: Some(asker),
            } = status
                && let Some(asker) = clean_asker(asker.clone())
            {
                prompt.ask.asker = Some(asker);
            }
            prompt.phase = match status {
                HandoverStatus::Fetching { .. } => HandoverSheetPhase::Sending,
                HandoverStatus::Sent => HandoverSheetPhase::Sent,
                HandoverStatus::Failed { reason } => HandoverSheetPhase::Failed {
                    // Shown to the student: no layout-breaking or
                    // visually-reordering characters, and a bounded length.
                    reason: clean_action(reason)
                        .chars()
                        .take(256)
                        .collect::<String>()
                        .trim()
                        .to_owned(),
                },
            };
        }
        self.push_if_changed(&mut effects);
        effects
    }

    /// Delivers the student's answer to prompt `id` (or closes a finished handover sheet).
    pub fn answer(&mut self, id: u64, answer: ConsentAnswer) -> Vec<ConsentEffect> {
        let mut effects = Vec::new();
        // An affirmative answer (allow/share/approve) only counts for the
        // prompt actually on screen: ids are sequential, and a queued prompt
        // behind another sheet must not be approved unseen by a replayed or
        // guessed id. Denials/dismissals still reach any prompt, so
        // revocation and app-left cancellation keep working.
        let affirmative = matches!(
            answer,
            ConsentAnswer::Cookie {
                answer: CookieAnswer::Allow { .. }
            } | ConsentAnswer::Regno {
                answer: RegnoAnswer::Share
            } | ConsentAnswer::Handover {
                answer: HandoverAnswer::Approve
            }
        );
        let current_id = match self.current_ask() {
            ConsentAsk::Cookie { id, .. }
            | ConsentAsk::Regno { id, .. }
            | ConsentAsk::Handover { id, .. } => Some(id),
            ConsentAsk::None => None,
        };
        if affirmative && current_id != Some(id) {
            effects.push(ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
                id,
                prompt: "not_shown",
                answer,
            }));
            self.push_if_changed(&mut effects);
            return effects;
        }
        if let Some(pos) = self.cookie_prompts.iter().position(|p| p.id == id) {
            let prompt = self.cookie_prompts.remove(pos);
            let (mapped, unexpected) = map_cookie_answer(answer);
            if unexpected {
                effects.push(ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
                    id,
                    prompt: "cookie",
                    answer,
                }));
            }
            let (send, remember) = match mapped {
                CookieAnswer::Allow { remember } => (true, remember),
                CookieAnswer::Deny => (false, false),
            };
            effects.push(ConsentEffect::Log(ConsentUiLog::CookieAnswered {
                flow: prompt.flow,
                kind: prompt.kind,
                send,
                remember,
            }));
            effects.push(ConsentEffect::ResolveCookie {
                waiter_ids: prompt.waiters,
                answer: mapped,
            });
        } else if self.regno_prompt.as_ref().is_some_and(|p| p.id == id) {
            if let Some(prompt) = self.regno_prompt.take() {
                let (mapped, unexpected) = map_regno_answer(answer);
                if unexpected {
                    effects.push(ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
                        id,
                        prompt: "regno",
                        answer,
                    }));
                }
                effects.push(ConsentEffect::Log(ConsentUiLog::RegnoAnswered {
                    flow: prompt.flow,
                    answer: mapped,
                }));
                effects.push(ConsentEffect::ResolveRegno {
                    prompt_id: prompt.id,
                    answer: mapped,
                });
            }
        } else if self.handover_prompt.as_ref().is_some_and(|p| p.id == id) {
            let asking = self
                .handover_prompt
                .as_ref()
                .is_some_and(|p| p.phase == HandoverSheetPhase::Asking);
            if asking {
                let (approve, unexpected) = map_handover_answer(answer);
                if unexpected {
                    effects.push(ConsentEffect::Log(ConsentUiLog::UnexpectedAnswer {
                        id,
                        prompt: "handover",
                        answer,
                    }));
                }
                if approve {
                    if let Some(prompt) = self.handover_prompt.as_mut() {
                        prompt.phase = HandoverSheetPhase::Sending;
                        let flow = prompt.flow.clone();
                        let prompt_id = prompt.id;
                        let resolve = std::mem::replace(&mut prompt.awaiting_answer, false);
                        effects.push(ConsentEffect::Log(ConsentUiLog::HandoverAnswered {
                            flow,
                            approve: true,
                        }));
                        if resolve {
                            effects.push(ConsentEffect::ResolveHandover {
                                prompt_id,
                                approved: true,
                            });
                        }
                    }
                } else if let Some(prompt) = self.handover_prompt.take() {
                    effects.push(ConsentEffect::Log(ConsentUiLog::HandoverAnswered {
                        flow: prompt.flow,
                        approve: false,
                    }));
                    if prompt.awaiting_answer {
                        effects.push(ConsentEffect::ResolveHandover {
                            prompt_id: prompt.id,
                            approved: false,
                        });
                    }
                }
            } else if matches!(
                answer,
                ConsentAnswer::Handover {
                    answer: HandoverAnswer::Dismiss | HandoverAnswer::Deny
                }
            ) {
                self.handover_prompt = None;
            }
        }
        self.push_if_changed(&mut effects);
        effects
    }

    /// Cancels every open question when the app leaves the screen. A sending/finished handover
    /// sheet stays for its result.
    pub fn on_app_left(&mut self) -> Vec<ConsentEffect> {
        let mut effects = Vec::new();
        for prompt in self.cookie_prompts.drain(..) {
            effects.push(ConsentEffect::Log(ConsentUiLog::CookieAnswered {
                flow: prompt.flow,
                kind: prompt.kind,
                send: false,
                remember: false,
            }));
            effects.push(ConsentEffect::ResolveCookie {
                waiter_ids: prompt.waiters,
                answer: CookieAnswer::Deny,
            });
        }
        if let Some(prompt) = self.regno_prompt.take() {
            effects.push(ConsentEffect::Log(ConsentUiLog::RegnoAnswered {
                flow: prompt.flow,
                answer: RegnoAnswer::Dismissed,
            }));
            effects.push(ConsentEffect::ResolveRegno {
                prompt_id: prompt.id,
                answer: RegnoAnswer::Dismissed,
            });
        }
        if self
            .handover_prompt
            .as_ref()
            .is_some_and(|p| p.phase == HandoverSheetPhase::Asking && p.awaiting_answer)
            && let Some(prompt) = self.handover_prompt.take()
        {
            effects.push(ConsentEffect::ResolveHandover {
                prompt_id: prompt.id,
                approved: false,
            });
        }
        self.push_if_changed(&mut effects);
        effects
    }
}

#[cfg(test)]
mod tests;
