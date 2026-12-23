//! Pure domain model and evaluator for no-auth remote client config: notices, parser
//! kill-switches, and version policy.
//!
//! Wire payloads arrive from Convex `config:status` or `GET /v1/config`. Unknown schema versions
//! fail open (`WireClientConfig::parse_value` returns `None`) so older builds keep working safely.

use std::collections::{BTreeMap, BTreeSet};

use crate::foundations::dates;
use serde::{Deserialize, Serialize};

/// Supported wire schema version for `config:status` and `GET /v1/config`.
pub const CLIENT_CONFIG_SCHEMA: i64 = 1;

/// Default Play Store listing URL used when no trusted `playUrl` is supplied.
pub const DEFAULT_PLAY_URL: &str = "https://play.google.com/store/apps/details?id=com.mitaoe.mate";

/// Default GitHub releases URL used when no trusted `sideloadUrl` is supplied.
pub const DEFAULT_SIDELOAD_URL: &str = "https://github.com/kunal4060/mitaoe-mate/releases/latest";

/// Remote config is untrusted input (a compromised/mistyped config must not be able to send
/// students to a lookalike update/APK/notice page), so every URL it carries is validated
/// fail-closed against these exact destinations; anything else is dropped / replaced by the
/// bundled default. See `sanitize_trusted_url`.
const TRUSTED_PLAY_HOST: &str = "play.google.com";
const TRUSTED_PLAY_PATH: &str = "/store/apps/details";
const TRUSTED_PLAY_ID: &str = "com.mitaoe.mate";
const TRUSTED_GITHUB_HOST: &str = "github.com";
const TRUSTED_REPO_PATH: &str = "/kunal4060/mitaoe-mate";
const TRUSTED_ERP_HOST: &str = "mitaoe.mastersofterp.in";

/// Canonical kill-switch scope that pauses all ERP login, read, write, and background sync flows.
pub const SCOPE_ERP_ALL: &str = "erp_all";

/// Canonical kill-switch scope that pauses ERP sign-in.
pub const SCOPE_ERP_LOGIN: &str = "erp_login";

/// Canonical kill-switch scope that pauses ERP write mutations.
pub const SCOPE_ERP_WRITES: &str = "erp_writes";

/// Canonical kill-switch scope that pauses scheduled/background ERP sync.
pub const SCOPE_BACKGROUND_SYNC: &str = "background_sync";

/// Canonical kill-switch scope that pauses the secondary Backup backup source.
/// Intentionally independent of [`SCOPE_ERP_ALL`] so Backup backup can remain active during a
/// ERP outage.
pub const SCOPE_BACKUP_BACKUP: &str = "backup_backup";

/// Builds the canonical kill-switch scope for a ERP page spec (`page:<spec_name>`).
pub fn page_scope(spec_name: &str) -> String {
    format!("page:{spec_name}")
}

/// How this app build was installed, used for update links and notice targeting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum InstallChannel {
    Play,
    Sideload,
    Debug,
    /// No known update destination for this build (iOS until its distribution
    /// channel is decided; also the default, so a platform that forgets to
    /// report a channel never inherits a Play/APK offer it cannot honour).
    /// Remote config must not invent a destination for it: no Play or
    /// sideload URL, no update fix action — kill-switches still pause.
    /// `#[serde(other)]` also keeps an unknown future channel name in a
    /// notice's `channels` list from failing the whole config parse (which
    /// would drop every kill-switch with it); it matches no real channel
    /// except an `Unavailable` build.
    #[default]
    #[serde(other)]
    Unavailable,
}

impl InstallChannel {
    /// Whether remote config may offer an in-app update action on this channel.
    const fn has_update_destination(self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    const fn default_update_url(self) -> &'static str {
        match self {
            Self::Play => DEFAULT_PLAY_URL,
            Self::Sideload | Self::Debug => DEFAULT_SIDELOAD_URL,
            // Empty means "no destination": callers must not render an
            // update button for it (see `evaluate_client_config`).
            Self::Unavailable => "",
        }
    }
}

/// Visual severity of a student-facing remote notice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum NoticeSeverity {
    Warning,
    Danger,
    /// `#[serde(other)]`: an unknown future severity (e.g. "critical") must not fail
    /// the whole config parse and drop every kill-switch with it; the notice still
    /// shows, at the lowest severity, until this build learns the new one. Last,
    /// as `#[serde(other)]` requires.
    #[default]
    #[serde(other)]
    Info,
}

impl NoticeSeverity {
    const fn rank(self) -> u8 {
        match self {
            Self::Info => 0,
            Self::Warning => 1,
            Self::Danger => 2,
        }
    }
}

/// The single student-facing resolution action for a paused scope or remote notice.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum StatusFixAction {
    /// Updating the app fixes the issue (set only when `below_build` / `fix_build` applies).
    Update { url: String, label: String },
    /// An explicit external link attached to a notice (not an app update).
    Link { label: String, url: String },
    /// Maintenance or informational: nothing to install, wait or check again.
    Wait,
}

/// An evaluated student-facing remote notice.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ClientNotice {
    pub id: String,
    pub revision: u32,
    pub severity: NoticeSeverity,
    pub title: String,
    pub short_message: String,
    pub body: String,
    pub below_build: Option<u64>,
    pub dismissible: bool,
    pub action_label: Option<String>,
    pub action_url: Option<String>,
    pub affected_scopes: Vec<String>,
    /// Student-facing labels for scopes tied specifically to this notice (never unrelated pauses).
    pub affected_scope_labels: Vec<String>,
    pub updated_at: u64,
    pub expires_at: Option<u64>,
    /// Short ETA suitable for a single-line status strip (only when expiry is within 48 hours).
    pub eta_short: Option<String>,
    /// Detailed ETA suitable for the status sheet header card.
    pub eta_detail: Option<String>,
    pub fix_action: StatusFixAction,
    /// True when this notice affects ERP flows and "Open ERP in browser" is relevant.
    pub is_erp_scope: bool,
}

/// An active evaluated kill-switch pausing a scope on this build.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct PausedScope {
    pub scope: String,
    /// Student-facing label for this scope (e.g. "Attendance", "Sign-in").
    pub label: String,
    pub title: String,
    pub message: String,
    pub notice_id: Option<String>,
    pub fix_build: Option<u64>,
    pub update_url: Option<String>,
    pub expires_at: Option<u64>,
    /// Short ETA for strips (e.g. `"Back ~6:30 PM"`), present when `expires_at` is within 48h.
    pub eta_short: Option<String>,
    /// Detailed ETA for sheets/gates (e.g. `"Expected back around 6:30 PM"`).
    pub eta_detail: Option<String>,
    pub fix_action: StatusFixAction,
    /// True when this pause covers ERP (not `backup_backup`).
    pub is_erp_scope: bool,
}

/// Evaluated app version policy for this build and install channel.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ClientUpdateInfo {
    pub force_update: bool,
    pub update_available: bool,
    pub min_build: Option<u64>,
    pub latest_build: Option<u64>,
    pub latest_version: Option<String>,
    pub allow_offline_read: bool,
    pub update_url: String,
    pub notice_id: Option<String>,
    pub note: Option<String>,
}

/// Pre-evaluated pause for a specific feature screen route (computed in Rust with `erp_all`
/// fallback already resolved).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct RoutePause {
    pub route_id: String,
    pub paused: PausedScope,
}

/// Evaluated client config snapshot exposed on [`crate::shell::ShellView`].
/// Defaults to empty/open: zero paused scopes, zero notices, no update banner.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct ClientConfigView {
    pub synced: bool,
    pub updated_at: u64,
    pub app_build: u64,
    pub app_version: String,
    pub install_channel: InstallChannel,
    pub update: Option<ClientUpdateInfo>,
    /// Active, matching, non-expired, non-dismissed notices sorted by severity desc then
    /// `updated_at` desc.
    pub notices: Vec<ClientNotice>,
    /// All active matching non-expired notices, including dismissed ones, so tapping a
    /// kill-switch's "Read note" can always resolve its `notice_id`.
    pub all_matching_notices: Vec<ClientNotice>,
    /// Evaluated active kill-switches for this build and clock reading.
    pub paused_scopes: Vec<PausedScope>,
    /// Pre-evaluated sign-in pause (`erp_login` or `erp_all`).
    pub login_paused: Option<PausedScope>,
    /// Pre-evaluated ERP write pause (`erp_writes` or `erp_all`).
    pub writes_paused: Option<PausedScope>,
    /// Pre-evaluated per-route page pauses (including `erp_all` fallback).
    pub page_pauses: Vec<RoutePause>,
    /// Canonical single label for update buttons on this install channel (e.g. "Update on Google Play").
    pub update_button_label: String,
}

impl ClientConfigView {
    /// Returns the active [`PausedScope`] for `scope`, applying hierarchical fallback:
    /// - `erp_login`, `erp_writes`, `background_sync`, and any `page:...` check an exact match
    ///   first, then fall back to `erp_all`.
    /// - `backup_backup` checks ONLY `backup_backup` (never `erp_all`).
    /// - Any other scope checks an exact match only.
    pub fn paused_for(&self, scope: &str) -> Option<&PausedScope> {
        // Scopes are canonicalised (trim + lowercase) at ingestion; canonicalise the lookup
        // too so casing can never make a kill-switch silently miss (fail open).
        let scope = canonical_scope(scope)?;
        if let Some(exact) = self.paused_scopes.iter().find(|entry| entry.scope == scope) {
            return Some(exact);
        }
        if falls_back_to_erp_all(&scope) {
            return self
                .paused_scopes
                .iter()
                .find(|entry| entry.scope == SCOPE_ERP_ALL);
        }
        None
    }

    pub fn is_login_paused(&self) -> bool {
        self.paused_for(SCOPE_ERP_LOGIN).is_some()
    }

    pub fn is_background_sync_paused(&self) -> bool {
        self.paused_for(SCOPE_BACKGROUND_SYNC).is_some()
    }

    pub fn is_backup_paused(&self) -> bool {
        self.paused_for(SCOPE_BACKUP_BACKUP).is_some()
    }

    pub fn is_page_paused(&self, spec_name: &str) -> Option<&PausedScope> {
        self.paused_for(&page_scope(spec_name))
    }

    /// Looks up a notice by id across both visible and dismissed matching notices.
    pub fn notice_by_id(&self, id: &str) -> Option<&ClientNotice> {
        self.all_matching_notices
            .iter()
            .find(|n| n.id == id)
            .or_else(|| self.notices.iter().find(|n| n.id == id))
    }
}

const ROUTE_SCOPES: &[(&str, &str)] = &[
    ("attendance", "page:attendance"),
    ("timetable", "page:timetable"),
    ("marks", "page:marks"),
    ("exams", "page:exams"),
    ("grades", "page:results"),
    ("calendar", "page:academic_calendar"),
    ("profile", "page:profile"),
];

/// Maps a Kotlin feature route id to its canonical kill-switch scope.
pub fn route_to_scope(route_id: &str) -> Option<&'static str> {
    ROUTE_SCOPES
        .iter()
        .find_map(|&(route, scope)| (route == route_id).then_some(scope))
}

/// Human-readable student-facing label for a kill-switch scope.
pub fn scope_label(scope: &str) -> String {
    match scope {
        SCOPE_ERP_LOGIN => "Sign-in".to_owned(),
        SCOPE_ERP_ALL => "All ERP".to_owned(),
        SCOPE_ERP_WRITES => "ERP changes".to_owned(),
        SCOPE_BACKGROUND_SYNC => "Background sync".to_owned(),
        SCOPE_BACKUP_BACKUP => "Backup backup".to_owned(),
        "page:attendance" => "Attendance".to_owned(),
        "page:timetable" => "Timetable".to_owned(),
        "page:marks" => "Marks".to_owned(),
        "page:exams" => "Exams".to_owned(),
        "page:results" => "Grades".to_owned(),
        "page:academic_calendar" => "Calendar".to_owned(),
        "page:profile" => "Profile".to_owned(),
        other => {
            let clean = other
                .strip_prefix("page:")
                .unwrap_or(other)
                .replace('_', " ");
            let mut chars = clean.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

fn is_erp_scope(scope: &str) -> bool {
    scope == SCOPE_ERP_ALL || falls_back_to_erp_all(scope)
}

/// Canonical form of a kill-switch scope: trimmed, ASCII-lowercased, and shape-checked
/// (`name` or `name:sub_name`, `[a-z0-9_]` segments). `None` for anything else, so a
/// miscased scope (`ERP_LOGIN`, `Page:Attendance`) still pauses what it names instead of
/// being stored verbatim and never matching a lookup, and malformed scopes are dropped
/// rather than displayed as if they paused something.
fn canonical_scope(raw: &str) -> Option<String> {
    let scope = raw.trim().to_ascii_lowercase();
    let mut segments = scope.split(':');
    let head = segments.next().unwrap_or("");
    let tail = segments.next();
    if segments.next().is_some()
        || head.is_empty()
        || !head.starts_with(|c: char| c.is_ascii_lowercase())
        || !head
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        || tail.is_some_and(|t| {
            t.is_empty()
                || !t
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
    {
        return None;
    }
    Some(scope)
}

fn falls_back_to_erp_all(scope: &str) -> bool {
    matches!(
        scope,
        SCOPE_ERP_LOGIN | SCOPE_ERP_WRITES | SCOPE_BACKGROUND_SYNC
    ) || scope.starts_with("page:")
}

/// Deterministic developer-settings preview presets for client config UI states.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum ConfigPreviewKind {
    #[default]
    Off,
    LoginPaused,
    ErpNotice,
    AttendancePaused,
    UpdatePill,
    ForceUpdate,
}

/// Wire payload returned by Convex `config:status` and `GET /v1/config`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireClientConfig {
    pub schema: i64,
    pub updated_at: u64,
    pub version_policy: Option<WireVersionPolicy>,
    pub kill_switches: Vec<WireKillSwitch>,
    pub notices: Vec<WireClientNotice>,
}

impl WireClientConfig {
    /// Parses a raw JSON value into [`WireClientConfig`]. Returns `None` on malformed JSON or any
    /// schema other than [`CLIENT_CONFIG_SCHEMA`] so older builds fail open safely.
    ///
    /// Within a supported schema, one malformed *notice* must not take the rest down
    /// with it: a single notice with a mistyped field (or a future field shape)
    /// previously failed the whole parse, silently dropping every kill-switch — the
    /// exact fail-open a kill-switch exists to prevent. So on a whole-payload parse
    /// failure, notices are salvaged individually and malformed ones dropped. But a
    /// payload whose kill-switches or `versionPolicy` themselves cannot be read is
    /// still `None` (the caller keeps the previous config): salvaging it as "no
    /// pauses" would unpause scopes the server meant to pause.
    pub fn parse_value(value: serde_json::Value) -> Option<Self> {
        let schema = value.get("schema").and_then(serde_json::Value::as_i64)?;
        if schema != CLIENT_CONFIG_SCHEMA {
            return None;
        }
        if let Ok(parsed) = serde_json::from_value::<Self>(value.clone()) {
            return parsed.within_entry_caps().then_some(parsed);
        }
        let object = value.as_object()?;
        // Structural shape must be sane, else this is not a config we can trust
        // to replace the kept one. A JSON `null` is an absent field, not a
        // malformed one (the shape several JSON APIs emit for an empty list):
        // refusing the payload for it would keep the old config and silently
        // never apply the kill-switches this one carries.
        let updated_at = match object.get("updatedAt") {
            None | Some(serde_json::Value::Null) => 0,
            Some(value) => value.as_u64()?,
        };
        let entries = |key: &str| -> Option<Vec<serde_json::Value>> {
            match object.get(key) {
                None | Some(serde_json::Value::Null) => Some(Vec::new()),
                Some(value) => value.as_array().cloned(),
            }
        };
        let version_policy = match object.get("versionPolicy") {
            None | Some(serde_json::Value::Null) => None,
            Some(policy) => Some(serde_json::from_value(policy.clone()).ok()?),
        };
        let kill_switches = entries("killSwitches")?
            .into_iter()
            .map(|entry| serde_json::from_value(entry).ok())
            .collect::<Option<Vec<_>>>()?;
        let salvaged = Self {
            schema,
            updated_at,
            version_policy,
            kill_switches,
            // Notices are the salvageable part, container included: a
            // `notices` that is not even a list drops the notices, never the
            // kill-switches above (a non-list `killSwitches` still refuses
            // the payload, since those are the pauses themselves).
            notices: entries("notices")
                .unwrap_or_default()
                .into_iter()
                .filter_map(|entry| serde_json::from_value(entry).ok())
                .collect(),
        };
        salvaged.within_entry_caps().then_some(salvaged)
    }

    /// Size caps for untrusted remote config. The HTTP fetch is byte-capped
    /// upstream (256 KiB), but the Convex path reaches here as an already-parsed
    /// value with no size bound in this crate, and evaluation is notices ×
    /// paused-scopes: a payload with tens of thousands of entries — or a handful
    /// of entries carrying megabytes of text / affected scopes, which the entry
    /// counts alone never bounded — would hang every config sync and flood the
    /// shell view. So the caps cover entry counts, per-notice list lengths and
    /// the total string bytes (the same 256 KiB the HTTP path allows, so no
    /// config that fit over HTTP is refused here). Real configs carry a handful
    /// of each (there are ~15 scopes); anything past a cap is not a config to
    /// trust over the kept one, so the whole payload is refused (`None`), never
    /// truncated — truncating kill-switches could silently unpause a scope.
    ///
    /// A kill-switch whose scope cannot be canonicalised (`"erp-login"`, `""`)
    /// is refused for the same reason: evaluation would silently drop it, so
    /// accepting the payload would replace the kept config and unpause whatever
    /// the server meant to pause. It is a kill-switch that cannot be read.
    fn within_entry_caps(&self) -> bool {
        const MAX_KILL_SWITCHES: usize = 256;
        const MAX_NOTICES: usize = 256;
        const MAX_AFFECTED_SCOPES: usize = 64;
        const MAX_CHANNELS: usize = 16;
        const MAX_TOTAL_STRING_BYTES: usize = 256 * 1024;
        if self.kill_switches.len() > MAX_KILL_SWITCHES
            || self.notices.len() > MAX_NOTICES
            || self
                .kill_switches
                .iter()
                .any(|ks| canonical_scope(&ks.scope).is_none())
        {
            return false;
        }
        let mut total = 0usize;
        let mut add = |text: Option<&str>| {
            if let Some(text) = text {
                total = total.saturating_add(text.len());
            }
        };
        if let Some(policy) = &self.version_policy {
            add(policy.latest_version.as_deref());
            add(policy.play_url.as_deref());
            add(policy.sideload_url.as_deref());
            add(policy.notice_id.as_deref());
            add(policy.note.as_deref());
        }
        for ks in &self.kill_switches {
            add(Some(&ks.scope));
            add(ks.title.as_deref());
            add(ks.message.as_deref());
            add(ks.notice_id.as_deref());
        }
        for notice in &self.notices {
            if notice.affected_scopes.len() > MAX_AFFECTED_SCOPES
                || notice
                    .channels
                    .as_ref()
                    .is_some_and(|list| list.len() > MAX_CHANNELS)
            {
                return false;
            }
            add(Some(&notice.id));
            add(Some(&notice.title));
            add(Some(&notice.short_message));
            add(Some(&notice.body));
            add(notice.action_label.as_deref());
            add(notice.action_url.as_deref());
            for scope in &notice.affected_scopes {
                add(Some(scope));
            }
        }
        total <= MAX_TOTAL_STRING_BYTES
    }
}

/// A JSON `null` boolean is an absent field, not a malformed one (the shape
/// several JSON APIs emit for an unset flag), so it reads as the field's
/// default instead of failing the parse: `allowOfflineRead: null` previously
/// refused the whole payload — kill-switches included — and kept the older
/// config in force, and `dismissible: null` silently dropped its notice.
fn bool_or_null<'de, D>(deserializer: D, default: bool) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(default))
}

fn true_or_null<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    bool_or_null(deserializer, true)
}

fn false_or_null<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: serde::Deserializer<'de>,
{
    bool_or_null(deserializer, false)
}

/// Wire representation of `versionPolicy` in [`WireClientConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireVersionPolicy {
    pub min_build: Option<u64>,
    pub latest_build: Option<u64>,
    pub latest_version: Option<String>,
    #[serde(deserialize_with = "true_or_null")]
    pub allow_offline_read: bool,
    pub play_url: Option<String>,
    pub sideload_url: Option<String>,
    pub notice_id: Option<String>,
    pub note: Option<String>,
}

impl Default for WireVersionPolicy {
    fn default() -> Self {
        Self {
            min_build: None,
            latest_build: None,
            latest_version: None,
            allow_offline_read: true,
            play_url: None,
            sideload_url: None,
            notice_id: None,
            note: None,
        }
    }
}

/// Wire representation of an entry in `killSwitches` in [`WireClientConfig`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireKillSwitch {
    pub scope: String,
    pub below_build: Option<u64>,
    pub title: Option<String>,
    pub message: Option<String>,
    pub notice_id: Option<String>,
    pub expires_at: Option<u64>,
}

/// Wire representation of an entry in `notices` in [`WireClientConfig`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WireClientNotice {
    pub id: String,
    pub revision: u32,
    pub severity: NoticeSeverity,
    pub title: String,
    pub short_message: String,
    pub body: String,
    pub below_build: Option<u64>,
    pub min_build: Option<u64>,
    pub channels: Option<Vec<InstallChannel>>,
    #[serde(deserialize_with = "false_or_null")]
    pub dismissible: bool,
    pub action_label: Option<String>,
    pub action_url: Option<String>,
    pub affected_scopes: Vec<String>,
    pub expires_at: Option<u64>,
    pub updated_at: u64,
}

impl Default for WireClientNotice {
    fn default() -> Self {
        Self {
            id: String::new(),
            revision: 1,
            severity: NoticeSeverity::Info,
            title: String::new(),
            short_message: String::new(),
            body: String::new(),
            below_build: None,
            min_build: None,
            channels: None,
            dismissible: false,
            action_label: None,
            action_url: None,
            affected_scopes: Vec::new(),
            expires_at: None,
            updated_at: 0,
        }
    }
}

/// Running app build metadata passed into [`evaluate_client_config`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientRuntimeInfo {
    pub app_build: u64,
    pub app_version: String,
    pub install_channel: InstallChannel,
}

/// Pure evaluator turning a [`WireClientConfig`] into a [`ClientConfigView`] for the current app
/// build, install channel, dismissed notice revisions, and clock timestamp (`now_secs`).
pub fn evaluate_client_config(
    wire: &WireClientConfig,
    runtime: &ClientRuntimeInfo,
    dismissed: &BTreeMap<String, u32>,
    now_secs: u64,
) -> ClientConfigView {
    let resolved_update_url =
        resolve_update_url(wire.version_policy.as_ref(), runtime.install_channel);
    let latest_version = wire
        .version_policy
        .as_ref()
        .and_then(|p| clean_version(p.latest_version.as_deref()));
    let update_button_label =
        format_update_button_label(runtime.install_channel, latest_version.as_deref());

    let update = wire.version_policy.as_ref().map(|policy| {
        // Fail closed on an unknown build (`app_build == 0`, e.g. package info unreadable):
        // it is treated as the oldest build, so a min/latest gate still forces the update
        // instead of silently letting an unidentifiable build through.
        let force_update = policy.min_build.is_some_and(|min| runtime.app_build < min);
        let update_available = force_update
            || policy
                .latest_build
                .is_some_and(|latest| runtime.app_build < latest);
        ClientUpdateInfo {
            force_update,
            update_available,
            min_build: policy.min_build,
            latest_build: policy.latest_build,
            latest_version: latest_version.clone(),
            allow_offline_read: policy.allow_offline_read,
            update_url: resolved_update_url.clone(),
            notice_id: non_empty_trimmed(policy.notice_id.as_deref()),
            note: non_empty_cleaned(policy.note.as_deref()),
        }
    });

    let mut seen_scopes = BTreeSet::new();
    let mut paused_scopes = Vec::new();
    for ks in &wire.kill_switches {
        let Some(scope) = canonical_scope(&ks.scope) else {
            continue;
        };
        if is_expired(ks.expires_at, now_secs) {
            continue;
        }
        if !matches_below_build(ks.below_build, runtime.app_build) {
            continue;
        }
        if !seen_scopes.insert(scope.clone()) {
            continue;
        }
        let title = non_empty_cleaned(ks.title.as_deref())
            .unwrap_or_else(|| default_pause_title(&scope, ks.below_build));
        let message = non_empty_cleaned(ks.message.as_deref())
            .unwrap_or_else(|| default_pause_message(&scope, ks.below_build));
        let (eta_short, eta_detail) = format_eta(ks.expires_at, now_secs, true);
        // The pause itself always applies; only the fix differs. With no
        // update destination the honest fix is Wait ("check again"), never
        // an Update button pointing at another platform's store.
        let fix_action =
            if ks.below_build.is_some() && runtime.install_channel.has_update_destination() {
                StatusFixAction::Update {
                    url: resolved_update_url.clone(),
                    label: update_button_label.clone(),
                }
            } else {
                StatusFixAction::Wait
            };
        paused_scopes.push(PausedScope {
            label: scope_label(&scope),
            is_erp_scope: is_erp_scope(&scope),
            scope,
            title,
            message,
            notice_id: non_empty_trimmed(ks.notice_id.as_deref()),
            fix_build: ks.below_build,
            update_url: ks
                .below_build
                .filter(|_| runtime.install_channel.has_update_destination())
                .map(|_| resolved_update_url.clone()),
            expires_at: ks.expires_at,
            eta_short,
            eta_detail,
            fix_action,
        });
    }

    let mut all_matching_notices = Vec::new();
    for notice in &wire.notices {
        let id = notice.id.trim();
        let title = clean_display(notice.title.trim());
        let title = title.trim();
        let body = clean_display(notice.body.trim());
        let body = body.trim();
        let short_message = {
            let cleaned = clean_display(notice.short_message.trim());
            let trimmed = cleaned.trim();
            if trimmed.is_empty() {
                body.to_owned()
            } else {
                trimmed.to_owned()
            }
        };
        if id.is_empty() || title.is_empty() || is_expired(notice.expires_at, now_secs) {
            continue;
        }
        if !matches_below_build(notice.below_build, runtime.app_build)
            || !matches_min_build(notice.min_build, runtime.app_build)
        {
            continue;
        }
        let channel_matches = notice
            .channels
            .as_ref()
            .is_none_or(|list| list.is_empty() || list.contains(&runtime.install_channel));
        if !channel_matches {
            continue;
        }
        // Canonicalised and de-duplicated (order kept): the same scope spelled two
        // ways is one affected scope, not two chips/labels downstream.
        let mut seen_affected = BTreeSet::new();
        let affected_scopes: Vec<String> = notice
            .affected_scopes
            .iter()
            .filter_map(|s| canonical_scope(s))
            .filter(|scope| seen_affected.insert(scope.clone()))
            .collect();
        let mut linked_labels = Vec::new();
        let mut seen_labels = BTreeSet::new();
        let mut notice_erp = false;
        for paused in paused_scopes
            .iter()
            .filter(|p| p.notice_id.as_deref() == Some(id))
        {
            if paused.is_erp_scope {
                notice_erp = true;
            }
            if seen_labels.insert(paused.label.clone()) {
                linked_labels.push(paused.label.clone());
            }
        }
        for scope in &affected_scopes {
            if is_erp_scope(scope) {
                notice_erp = true;
            }
            let label = scope_label(scope);
            if !label.is_empty() && seen_labels.insert(label.clone()) {
                linked_labels.push(label);
            }
        }
        let action_label = non_empty_cleaned(notice.action_label.as_deref());
        let action_url = sanitize_trusted_url(
            notice.action_url.as_deref(),
            if runtime.install_channel.has_update_destination() {
                UrlKind::Notice
            } else {
                UrlKind::NoticeNoUpdateDestination
            },
        );
        let fix_action =
            if notice.below_build.is_some() && runtime.install_channel.has_update_destination() {
                StatusFixAction::Update {
                    url: resolved_update_url.clone(),
                    label: update_button_label.clone(),
                }
            } else if let Some(url) = action_url.clone() {
                StatusFixAction::Link {
                    label: action_label
                        .clone()
                        .unwrap_or_else(|| "Open link".to_owned()),
                    url,
                }
            } else {
                StatusFixAction::Wait
            };
        let (eta_short, eta_detail) = format_eta(notice.expires_at, now_secs, false);
        all_matching_notices.push(ClientNotice {
            id: id.to_owned(),
            revision: notice.revision,
            severity: notice.severity,
            title: title.to_owned(),
            short_message,
            body: body.to_owned(),
            below_build: notice.below_build,
            dismissible: notice.dismissible,
            action_label,
            action_url,
            affected_scopes,
            affected_scope_labels: linked_labels,
            updated_at: notice.updated_at,
            expires_at: notice.expires_at,
            eta_short,
            eta_detail,
            fix_action,
            is_erp_scope: notice_erp,
        });
    }

    // One notice per id: duplicates (a server bug, or a compromised config
    // shadowing a real notice with a same-id impostor) must not both render,
    // and `notice_by_id` / dismissal-by-id must resolve to exactly one. Keep
    // the highest revision (then latest `updated_at`, then first seen) — the
    // same ordering dismissal already assumes when a revision bump re-shows.
    {
        let mut best: BTreeMap<String, usize> = BTreeMap::new();
        for (index, notice) in all_matching_notices.iter().enumerate() {
            match best.get(&notice.id) {
                None => {
                    best.insert(notice.id.clone(), index);
                }
                Some(&kept) => {
                    if let Some(current) = all_matching_notices.get(kept)
                        && (notice.revision, notice.updated_at)
                            > (current.revision, current.updated_at)
                    {
                        best.insert(notice.id.clone(), index);
                    }
                }
            }
        }
        let keep: BTreeSet<usize> = best.into_values().collect();
        let mut index = 0;
        all_matching_notices.retain(|_| {
            let kept = keep.contains(&index);
            index += 1;
            kept
        });
    }

    all_matching_notices.sort_by(|a, b| {
        b.severity
            .rank()
            .cmp(&a.severity.rank())
            .then_with(|| b.updated_at.cmp(&a.updated_at))
            .then_with(|| a.id.cmp(&b.id))
    });

    let notices = all_matching_notices
        .iter()
        .filter(|notice| {
            !(notice.dismissible
                && dismissed
                    .get(&notice.id)
                    .is_some_and(|&rev| rev >= notice.revision))
        })
        .cloned()
        .collect();

    let mut view = ClientConfigView {
        synced: true,
        updated_at: wire.updated_at,
        app_build: runtime.app_build,
        app_version: runtime.app_version.clone(),
        install_channel: runtime.install_channel,
        update,
        notices,
        all_matching_notices,
        paused_scopes,
        login_paused: None,
        writes_paused: None,
        page_pauses: Vec::new(),
        update_button_label,
    };
    view.login_paused = view.paused_for(SCOPE_ERP_LOGIN).cloned();
    view.writes_paused = view.paused_for(SCOPE_ERP_WRITES).cloned();
    view.page_pauses = ROUTE_SCOPES
        .iter()
        .filter_map(|&(route_id, scope)| {
            view.paused_for(scope).cloned().map(|paused| RoutePause {
                route_id: route_id.to_owned(),
                paused,
            })
        })
        .collect();
    view
}

/// Generates a deterministic [`ClientConfigView`] for Developer Settings previews on-device or on
/// the emulator.
pub fn client_config_preview(
    kind: ConfigPreviewKind,
    runtime: &ClientRuntimeInfo,
    now_secs: u64,
) -> ClientConfigView {
    if kind == ConfigPreviewKind::Off {
        return ClientConfigView {
            app_build: runtime.app_build,
            app_version: runtime.app_version.clone(),
            install_channel: runtime.install_channel,
            update_button_label: format_update_button_label(runtime.install_channel, None),
            ..ClientConfigView::default()
        };
    }

    // Use a realistic fallback build number when `app_build == 0` so build-gated previews still
    // render deterministically in tests and dev builds.
    let effective_build = if runtime.app_build > 0 {
        runtime.app_build
    } else {
        3_002_607
    };
    let effective_runtime = ClientRuntimeInfo {
        app_build: effective_build,
        app_version: runtime.app_version.clone(),
        install_channel: runtime.install_channel,
    };
    let next_build = effective_build.saturating_add(1);
    let expires_at = Some(now_secs.saturating_add(2 * 3_600));

    let wire = match kind {
        ConfigPreviewKind::Off => WireClientConfig::default(),
        ConfigPreviewKind::LoginPaused => WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: now_secs,
            version_policy: Some(WireVersionPolicy {
                min_build: None,
                latest_build: Some(next_build),
                latest_version: Some("3.2.7".into()),
                allow_offline_read: true,
                play_url: None,
                sideload_url: None,
                notice_id: Some("preview-login-paused".into()),
                note: Some("Update MITAOE Mate to sign in with the latest ERP flow.".into()),
            }),
            kill_switches: vec![WireKillSwitch {
                scope: SCOPE_ERP_LOGIN.into(),
                below_build: Some(next_build),
                title: Some("Sign-in paused on this version".into()),
                message: Some(
                    "ERP changed its login flow. Update MITAOE Mate to sign in safely.".into(),
                ),
                notice_id: Some("preview-login-paused".into()),
                expires_at,
            }],
            notices: vec![WireClientNotice {
                id: "preview-login-paused".into(),
                revision: 1,
                severity: NoticeSeverity::Danger,
                title: "ERP login changed".into(),
                short_message:
                    "Sign-in is paused on older versions so your account isn't locked.".into(),
                body: "ERP updated its sign-in page. Update to the latest MITAOE Mate release for the fix."
                    .into(),
                below_build: Some(next_build),
                min_build: None,
                channels: None,
                dismissible: false,
                action_label: None,
                action_url: None,
                affected_scopes: vec![SCOPE_ERP_LOGIN.into()],
                expires_at,
                updated_at: now_secs,
            }],
        },
        ConfigPreviewKind::ErpNotice => WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: now_secs,
            version_policy: None,
            kill_switches: Vec::new(),
            notices: vec![WireClientNotice {
                id: "preview-erp-notice".into(),
                revision: 1,
                severity: NoticeSeverity::Warning,
                title: "ERP is slow right now".into(),
                short_message: "Refreshes may take longer than usual during ERP maintenance."
                    .into(),
                body: "ERP is responding slowly right now. Your saved pages are still available to view, and refreshing will resume normally once ERP recovers."
                    .into(),
                below_build: None,
                min_build: None,
                channels: None,
                dismissible: true,
                action_label: None,
                action_url: None,
                affected_scopes: Vec::new(),
                expires_at,
                updated_at: now_secs,
            }],
        },
        ConfigPreviewKind::AttendancePaused => WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: now_secs,
            version_policy: None,
            kill_switches: vec![WireKillSwitch {
                scope: page_scope("attendance"),
                below_build: Some(next_build),
                title: Some("Attendance refresh paused".into()),
                message: Some(
                    "ERP updated its attendance layout. Update MITAOE Mate to refresh attendance; your saved records remain visible."
                        .into(),
                ),
                notice_id: Some("preview-attendance-paused".into()),
                expires_at,
            }],
            notices: vec![WireClientNotice {
                id: "preview-attendance-paused".into(),
                revision: 1,
                severity: NoticeSeverity::Warning,
                title: "Attendance layout changed on ERP".into(),
                short_message: "Attendance refresh is paused on this version until you update."
                    .into(),
                body: "ERP changed the attendance table markup. Update MITAOE Mate to refresh attendance cleanly while keeping your saved attendance visible."
                    .into(),
                below_build: Some(next_build),
                min_build: None,
                channels: None,
                dismissible: true,
                action_label: None,
                action_url: None,
                affected_scopes: vec![page_scope("attendance")],
                expires_at,
                updated_at: now_secs,
            }],
        },
        ConfigPreviewKind::UpdatePill => WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: now_secs,
            version_policy: Some(WireVersionPolicy {
                min_build: None,
                latest_build: Some(next_build),
                latest_version: Some("3.2.7".into()),
                allow_offline_read: true,
                play_url: None,
                sideload_url: None,
                notice_id: None,
                note: Some("A new MITAOE Mate update is available with ERP fixes.".into()),
            }),
            kill_switches: Vec::new(),
            notices: Vec::new(),
        },
        ConfigPreviewKind::ForceUpdate => WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: now_secs,
            version_policy: Some(WireVersionPolicy {
                min_build: Some(next_build),
                latest_build: Some(next_build),
                latest_version: Some("3.2.7".into()),
                allow_offline_read: true,
                play_url: None,
                sideload_url: None,
                notice_id: Some("preview-force-update".into()),
                note: Some("ERP changed its session format. Update to keep syncing.".into()),
            }),
            kill_switches: vec![WireKillSwitch {
                scope: SCOPE_ERP_ALL.into(),
                below_build: Some(next_build),
                title: Some("Update required to sync with ERP".into()),
                message: Some(
                    "ERP changed its session format. Update MITAOE Mate to resume syncing.".into(),
                ),
                notice_id: Some("preview-force-update".into()),
                expires_at,
            }],
            notices: vec![WireClientNotice {
                id: "preview-force-update".into(),
                revision: 1,
                severity: NoticeSeverity::Danger,
                title: "Update required for ERP sync".into(),
                short_message: "This version can no longer sync with ERP. Update to continue."
                    .into(),
                body: "ERP changed its session format. Update to the latest MITAOE Mate release to keep syncing. Your saved pages remain readable offline."
                    .into(),
                below_build: Some(next_build),
                min_build: None,
                channels: None,
                dismissible: false,
                action_label: None,
                action_url: None,
                affected_scopes: vec![SCOPE_ERP_ALL.into()],
                expires_at,
                updated_at: now_secs,
            }],
        },
    };

    let mut view = evaluate_client_config(&wire, &effective_runtime, &BTreeMap::new(), now_secs);
    view.app_build = runtime.app_build;
    view
}

fn is_expired(expires_at: Option<u64>, now_secs: u64) -> bool {
    expires_at.is_some_and(|exp| now_secs >= exp)
}

/// Fail closed: an unknown build (`0`) counts as the oldest build, so a `below_build`
/// kill-switch/notice still applies to it instead of failing open.
fn matches_below_build(below_build: Option<u64>, app_build: u64) -> bool {
    below_build.is_none_or(|b| app_build < b)
}

fn matches_min_build(min_build: Option<u64>, app_build: u64) -> bool {
    min_build.is_none_or(|m| app_build >= m)
}

fn non_empty_trimmed(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Remote-config copy is rendered as-is, so strip the characters that can
/// spoof it: C0/C1 controls (newlines kept for body text) and bidi/format
/// controls (U+202E and friends can visually reorder a title or button
/// label into a different instruction). `clean_version` already guards
/// the update button; titles, messages, notes and action labels get the
/// same treatment here instead of reaching the shell verbatim.
fn clean_display(text: &str) -> String {
    text.chars()
        .filter(|c| {
            *c == '\n'
                || (!c.is_control()
                    && !matches!(
                        c,
                        '\u{00ad}'
                            // Arabic letter mark (a bidi control like
                            // U+200F) and the line/paragraph separators,
                            // which can fake a second line in a title.
                            | '\u{061c}'
                            | '\u{2028}'..='\u{2029}'
                            | '\u{200b}'..='\u{200f}'
                            | '\u{202a}'..='\u{202e}'
                            | '\u{2060}'..='\u{2064}'
                            | '\u{2066}'..='\u{206f}'
                            | '\u{feff}'
                    ))
        })
        .collect()
}

fn non_empty_cleaned(raw: Option<&str>) -> Option<String> {
    let cleaned = clean_display(raw?.trim());
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// A remote `latestVersion` is interpolated into the update button ("Download v… APK"),
/// so only a plain version shape may reach it: a compromised/mistyped config must not
/// be able to put newlines, bidi controls, or a paragraph of spoofed copy on the
/// button. Anything else is dropped (the button falls back to "Download APK").
fn clean_version(raw: Option<&str>) -> Option<String> {
    let version = non_empty_trimmed(raw)?;
    // The button adds its own "v", so a supplied one is stripped, not doubled.
    let version = version
        .strip_prefix(|c: char| c == 'v' || c == 'V')
        .map_or(version.as_str(), |rest| rest)
        .to_owned();
    let valid = version.len() <= 32
        && version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'));
    valid.then_some(version)
}

/// Which trusted destination a remote-config URL is allowed to point at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UrlKind {
    /// `versionPolicy.playUrl`: this app's Play listing only.
    Play,
    /// `versionPolicy.sideloadUrl`: this repo's GitHub releases (incl. direct APK assets) only.
    Sideload,
    /// Notice `actionUrl`: the Play listing, this repo, or the MITAOE ERP only.
    Notice,
    /// Notice `actionUrl` on a build with no update destination: the MITAOE
    /// ERP only. A Play listing or a GitHub release/APK link would offer an
    /// update this platform cannot install, so both are dropped.
    NoticeNoUpdateDestination,
}

/// True when `host` + `path` (or the query/fragment `tail`) names a payment
/// gateway or pay route. Payment is permanently out of the app (fees
/// read-only, no gateway, no hand-off), so a payment URL must not survive
/// remote-config sanitising into shell state either — the Kotlin opener
/// refuses it, but a retained pay link is one future caller away from a
/// hand-off (the ERP host is allowlisted below, its fee-payment path is
/// not). Mirrors Kotlin's `isPaymentLikeHostAndPath` + `isPaymentLikeUrlTail`:
/// percent-decoded (bounded), segment-exact short words, long gateway names
/// anywhere in the squashed host+path, short ones only at a segment
/// start/end, a compound segment ending in `pay` (`stripepay`, `amazonpay`,
/// `autopay` — the pay-brand shape no token list enumerates; this copy had
/// drifted from Kotlin's `isPayCompoundSegment`, so such a link survived
/// sanitising here and was only refused at the opener), the exam-fee route
/// in every spelling (forward short/long and reversed, segment/compound-
/// aware so `examination/feedback` stays a notice link) and the fee-office
/// route names (challan/remit/net-banking, bank-transfer acronyms at a
/// segment edge), and the tail segment-scanned only so an opaque token
/// there does not trip it. A read-only payable segment
/// (`billPayableAmount`) is neutralised before the squashed scan, as in
/// Kotlin, so its `billpay` letters do not refuse an amount-due link.
fn is_payment_like_url(host: &str, path: &str, tail: &str) -> bool {
    fn percent_decoded(text: &str) -> String {
        fn once(text: &str) -> String {
            let bytes = text.as_bytes();
            let mut out = String::with_capacity(text.len());
            let mut i = 0;
            while i < bytes.len() {
                let hex = (bytes.get(i) == Some(&b'%') && i + 2 < bytes.len())
                    .then(|| {
                        let digit = |byte: u8| (byte as char).to_digit(16);
                        match (
                            bytes.get(i + 1).copied().and_then(digit),
                            bytes.get(i + 2).copied().and_then(digit),
                        ) {
                            (Some(hi), Some(lo)) => u8::try_from(hi * 16 + lo).ok(),
                            _ => None,
                        }
                    })
                    .flatten()
                    .filter(|byte| (0x20..=0x7e).contains(byte) || matches!(byte, 0 | 9 | 10 | 13));
                match hex {
                    Some(byte) => {
                        // Percent-encoded tab/newline/NUL separates, it
                        // does not glue: "pa%09yment" is not a clean path.
                        out.push(if (0x20..=0x7e).contains(&byte) {
                            byte as char
                        } else {
                            ' '
                        });
                        i += 3;
                    }
                    None => {
                        let ch = text
                            .get(i..)
                            .and_then(|tail| tail.chars().next())
                            .unwrap_or_default();
                        out.push(ch);
                        i += ch.len_utf8().max(1);
                    }
                }
            }
            out
        }
        let mut current = text.to_owned();
        for _ in 0..3 {
            let next = once(&current);
            if next == current {
                break;
            }
            current = next;
        }
        current
    }
    const SEGMENTS: &[&str] = &[
        "pay", "payment", "payments", "checkout", "gateway", "upi", "gpay", "stripe", "paypal",
        "adyen", "bharatpe", "mobikwik",
    ];
    const TOKENS: &[&str] = &[
        "onlinepayment",
        "paynow",
        "hdfc",
        "billdesk",
        "razorpay",
        "payu",
        "ccavenue",
        "easebuzz",
        "sabpaisa",
        "eazypay",
        "cashfree",
        "juspay",
        "paytm",
        "phonepe",
        "instamojo",
        "worldline",
        "pinelabs",
        "payment",
        "checkout",
        "googlepay",
        "billpay",
        "paybill",
        "paylink",
        "feepay",
        "payfee",
        "payonline",
        "payfees",
        "proceedtopay",
        // `paygateway` is payment-specific in every context, unlike the
        // bare `gateway` segment above.
        "paygateway",
        "freecharge",
        "sbiepay",
        // Fee-office route names, judged as in Kotlin: the long ones match
        // squashed (`net/banking` is net banking), the short ones only at
        // a segment edge, so `glimpses` and `online/ftp` stay ordinary.
        // The exam-fee tokens are deliberately not here: they are judged
        // segment/compound-aware below, never squashed, or the benign
        // `exam/feedback` would read as an exam fee.
        "challan",
        "remit",
        "remittance",
        "netbanking",
        "neft",
        "rtgs",
        "imps",
    ];
    // `display`/`gateway`/`company` end in `lay`/`way`/`pany`, never `pay`.
    let is_pay_compound = |segment: &str| segment.len() > 3 && segment.ends_with("pay");
    // What follows the "fee" in "feedback"/"feeding"/"feeling"/"feeble"/
    // "feet", where "fee" is not a fee at all (Kotlin's
    // `isBenignFeeContinuation`); "details" is not in it, so
    // "examinationfeedetails" stays the exam-fee route with a suffix.
    let is_benign_fee_continuation = |after_fee: &str| {
        matches!(after_fee, "d" | "ds" | "l" | "ls" | "t")
            || ["dback", "ding", "ling", "ble", "ler"]
                .iter()
                .any(|prefix| after_fee.starts_with(prefix))
    };
    let is_fee_segment = |segment: &str| {
        segment
            .strip_prefix("fee")
            .is_some_and(|after| !is_benign_fee_continuation(after))
    };
    // One segment carrying the exam-fee route flat, forward short/long
    // ("applyforexamfees", "applyforexaminationfees" — the long spelling
    // does not contain "examfee") or reversed ("feesexamination"), with
    // the feedback carve-out on both sides ("examinationfeedback",
    // "feeexamfeedback" are fees beside exam feedback).
    let is_exam_fee_segment = |segment: &str| {
        ["examinationfee", "examfee"].iter().any(|needle| {
            segment.match_indices(needle).any(|(at, _)| {
                !is_benign_fee_continuation(segment.get(at + needle.len()..).unwrap_or(""))
            })
        }) || ["feeexamination", "feesexamination", "feeexam", "feesexam"]
            .iter()
            .any(|needle| {
                segment.match_indices(needle).any(|(at, _)| {
                    !segment
                        .get(at + needle.len()..)
                        .unwrap_or("")
                        .starts_with("feedback")
                })
            })
    };
    // The delimited pair beside each other too ("exam-fees",
    // "examination/fees", "applyforexamination/fees", reversed
    // "fees/examination"), exact on the reversed exam side so
    // "fees/example" stays ordinary.
    let is_exam_fee_segments = |segments: &[&str]| {
        segments.iter().any(|segment| is_exam_fee_segment(segment))
            || segments.windows(2).any(|pair| {
                let &[first, second] = pair else { return false };
                ((first.ends_with("exam") || first.ends_with("examination"))
                    && is_fee_segment(second))
                    || ((first == "fee"
                        || first == "fees"
                        || first.ends_with("forfee")
                        || first.ends_with("forfees"))
                        && (second == "exam" || second == "examination"))
            })
    };
    // Fee-office names inside one segment: challan/remit/netbanking
    // anywhere ("generatechallan", "feeremittance"), the bank-transfer
    // acronyms only at a segment edge ("nefttransfer", "transferneft").
    let is_fee_office_segment = |segment: &str| {
        ["challan", "remit", "netbanking"]
            .iter()
            .any(|token| segment.contains(token))
            || ["neft", "rtgs", "imps"]
                .iter()
                .any(|token| segment.starts_with(token) || segment.ends_with(token))
    };
    // A read-only amount-due segment ("billpayableamount",
    // "feepayabledetails"): only a benign amount/details suffix is
    // exempt — "billpayablenow" stays a pay route.
    let is_payable_route_segment = |segment: &str| {
        ["fee", "fees", "bill", "online", "hostel"]
            .iter()
            .filter_map(|prefix| segment.strip_prefix(prefix))
            .filter_map(|rest| rest.strip_prefix("payable"))
            .any(|mut rest| {
                while !rest.is_empty() {
                    let Some(suffix) = [
                        "information",
                        "details",
                        "detail",
                        "amounts",
                        "amount",
                        "balance",
                        "status",
                        "summary",
                        "history",
                        "statement",
                        "total",
                        "info",
                    ]
                    .iter()
                    .find(|suffix| rest.starts_with(**suffix)) else {
                        return false;
                    };
                    rest = rest.strip_prefix(*suffix).unwrap_or(rest);
                }
                true
            })
    };
    // Full-width ASCII folded to ASCII (and the ideographic full stop to
    // `.`), mirroring Kotlin's `normalizedPaymentText`: an NFKC-normalising
    // server reads `/ｐａｙｍｅｎｔ` as the payment route it spells, so
    // judging only the ASCII spelling let it survive sanitising here
    // while the Kotlin opener refused it.
    let fold_fullwidth = |text: String| -> String {
        text.chars()
            .map(|c| match c {
                '！'..='～' => char::from_u32(c as u32 - 0xfee0).unwrap_or(c),
                '。' => '.',
                _ => c,
            })
            .collect()
    };
    let host_and_path =
        fold_fullwidth(format!("{host}{}", percent_decoded(path))).to_ascii_lowercase();
    let segments: Vec<&str> = host_and_path
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    if segments.iter().any(|segment| {
        SEGMENTS.contains(segment) || is_pay_compound(segment) || is_fee_office_segment(segment)
    }) || is_exam_fee_segments(&segments)
    {
        return true;
    }
    // Squashed from the segments, with a read-only payable segment
    // neutralised so its feepay/billpay letters do not trip the scan.
    let squashed: String = segments
        .iter()
        .map(|segment| {
            if is_payable_route_segment(segment) {
                "amountdue"
            } else {
                segment
            }
        })
        .collect();
    if TOKENS.iter().any(|token| {
        if token.len() >= 6 {
            squashed.contains(token)
        } else {
            segments
                .iter()
                .any(|segment| segment.starts_with(token) || segment.ends_with(token))
        }
    }) {
        return true;
    }
    let decoded_tail = fold_fullwidth(percent_decoded(tail)).to_ascii_lowercase();
    let tail_segments: Vec<&str> = decoded_tail
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|segment| !segment.is_empty())
        .collect();
    is_exam_fee_segments(&tail_segments)
        || tail_segments.iter().any(|segment| {
            SEGMENTS.contains(segment)
                || is_pay_compound(segment)
                || is_fee_office_segment(segment)
                || TOKENS.contains(segment)
                // The exam-fee names exact in the tail too, as in Kotlin's
                // token list; compounds are judged segment-aware above.
                || matches!(
                    *segment,
                    "examfee"
                        | "examfees"
                        | "examinationfee"
                        | "examinationfees"
                        | "feeexam"
                        | "feesexam"
                        | "feeexamination"
                        | "feesexamination"
                )
                || segment.contains("payment")
                || segment.contains("checkout")
                || segment.contains("payonline")
                || segment.contains("payfees")
                || segment.contains("proceedtopay")
                || [
                    "paynow",
                    "payonline",
                    "payfees",
                    "proceedtopay",
                    "makepayment",
                ]
                .iter()
                .any(|prefix| segment.starts_with(prefix))
        })
}

/// Validates a remote-config URL fail-closed and returns it canonicalised
/// (`https://<lowercase-host><path>[?query][#fragment]`, default port dropped).
///
/// The previous check accepted *any* `https://` host, so a compromised or mistyped config
/// could point the update/APK button — or a notice link — at an attacker page, including
/// userinfo-disguised forms like `https://github.com@evil.example/app.apk` that read as
/// GitHub but open `evil.example`. Now: exact scheme/host/path allowlist per [`UrlKind`],
/// no userinfo, no non-443 port, no trailing-dot/lookalike host, no backslashes, and no
/// literal or percent-encoded `.`/`..` path segments that could escape the trusted prefix.
fn sanitize_trusted_url(raw: Option<&str>, kind: UrlKind) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '<' | '>' | '"'))
    {
        return None;
    }
    let (scheme, rest) = trimmed.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);
    // Any '@' is userinfo: the real host is what follows it, whatever the prefix claims.
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = match authority.split_once(':') {
        Some((host, "443")) => host,
        Some(_) => return None,
        None => authority,
    }
    .to_ascii_lowercase();
    if host.ends_with('.')
        || !host
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '.')
    {
        return None;
    }
    let (path_query, fragment) = match tail.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (tail, None),
    };
    let (path, query) = match path_query.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (path_query, None),
    };
    // A `//evil.example` path on the trusted ERP host is a
    // protocol-relative escape if the server/opener normalises it;
    // no trusted destination needs an empty first segment.
    if path.starts_with("//") {
        return None;
    }
    if path.split('/').any(|segment| {
        segment == "." || segment == ".." || {
            let lower = segment.to_ascii_lowercase();
            lower.contains("%2e") || lower.contains("%2f") || lower.contains("%5c")
        }
    }) {
        return None;
    }

    let is_play_listing = host == TRUSTED_PLAY_HOST
        && path == TRUSTED_PLAY_PATH
        && query.is_some_and(|q| {
            let mut ids = q.split('&').filter_map(|pair| pair.strip_prefix("id="));
            ids.next() == Some(TRUSTED_PLAY_ID) && ids.next().is_none()
        });
    let is_repo = host == TRUSTED_GITHUB_HOST
        && (path == TRUSTED_REPO_PATH
            || path
                .strip_prefix(TRUSTED_REPO_PATH)
                .is_some_and(|rest| rest.starts_with('/')));
    let is_release = is_repo
        && path
            .strip_prefix(TRUSTED_REPO_PATH)
            .is_some_and(|rest| rest == "/releases" || rest.starts_with("/releases/"));
    let trusted = match kind {
        UrlKind::Play => is_play_listing,
        UrlKind::Sideload => is_release,
        UrlKind::Notice => is_play_listing || is_repo || host == TRUSTED_ERP_HOST,
        UrlKind::NoticeNoUpdateDestination => host == TRUSTED_ERP_HOST,
    };
    if !trusted
        || (!matches!(kind, UrlKind::Notice | UrlKind::NoticeNoUpdateDestination)
            && fragment.is_some())
        // Never a payment page on a trusted host either: the ERP's
        // fee-payment path, a repo path naming a gateway, or an SPA
        // `#/checkout` fragment all drop here, not just at the opener.
        || is_payment_like_url(&host, path, tail.strip_prefix(path).unwrap_or(tail))
    {
        return None;
    }

    let mut url = format!("https://{host}{path}");
    if let Some(query) = query {
        url.push('?');
        url.push_str(query);
    }
    if let Some(fragment) = fragment {
        url.push('#');
        url.push_str(fragment);
    }
    Some(url)
}

fn resolve_update_url(policy: Option<&WireVersionPolicy>, channel: InstallChannel) -> String {
    // No destination: remote config cannot supply one either — a `playUrl`
    // or `sideloadUrl` in the payload is ignored, not trusted, on a build
    // that has no store/sideload channel of its own.
    if !channel.has_update_destination() {
        return String::new();
    }
    let (candidate, kind) = match channel {
        InstallChannel::Play => (policy.and_then(|p| p.play_url.as_deref()), UrlKind::Play),
        InstallChannel::Sideload | InstallChannel::Debug => (
            policy.and_then(|p| p.sideload_url.as_deref()),
            UrlKind::Sideload,
        ),
        InstallChannel::Unavailable => unreachable!("returned above"),
    };
    sanitize_trusted_url(candidate, kind).unwrap_or_else(|| channel.default_update_url().to_owned())
}

fn format_update_button_label(channel: InstallChannel, latest_version: Option<&str>) -> String {
    match channel {
        InstallChannel::Play => "Update on Google Play".to_owned(),
        InstallChannel::Sideload | InstallChannel::Debug => match latest_version {
            Some(ver) => format!("Download v{ver} APK"),
            None => "Download APK".to_owned(),
        },
        // Never a store/APK claim; UI must not render this as a button.
        InstallChannel::Unavailable => "Update unavailable".to_owned(),
    }
}

/// Formats an IST-local ETA when `expires_at` is ahead of `now_secs` by at most 48 hours.
fn format_eta(
    expires_at: Option<u64>,
    now_secs: u64,
    is_pause: bool,
) -> (Option<String>, Option<String>) {
    const MAX_ETA_HORIZON_SECS: u64 = 48 * 3_600;
    let Some(exp) = expires_at else {
        return (None, None);
    };
    let Some(delta) = exp.checked_sub(now_secs) else {
        return (None, None);
    };
    if delta == 0 || delta > MAX_ETA_HORIZON_SECS {
        return (None, None);
    }
    let Ok(now_ms) = i64::try_from(now_secs.saturating_mul(1_000)) else {
        return (None, None);
    };
    let Ok(exp_ms) = i64::try_from(exp.saturating_mul(1_000)) else {
        return (None, None);
    };
    let (now_day, _) = dates::ist_day_and_minute(now_ms);
    let (exp_day, exp_min) = dates::ist_day_and_minute(exp_ms);
    let clock = format_12h(exp_min);
    let day_diff = exp_day - now_day;
    let (short_prefix, detail_prefix) = if is_pause {
        ("Back", "Expected back")
    } else {
        ("Until", "Active until")
    };
    let (short, detail) = if day_diff <= 0 {
        (
            format!("{short_prefix} ~{clock}"),
            format!("{detail_prefix} around {clock}"),
        )
    } else if day_diff == 1 {
        (
            format!("{short_prefix} tomorrow {clock}"),
            format!("{detail_prefix} tomorrow around {clock}"),
        )
    } else {
        let (_, month, day) = dates::civil_date(exp_day);
        let mon = dates::month_short(month).unwrap_or("");
        (
            format!("{short_prefix} {mon} {day}, {clock}"),
            format!("{detail_prefix} {mon} {day} around {clock}"),
        )
    };
    (Some(short), Some(detail))
}

fn format_12h(minute_of_day: i32) -> String {
    let clamped = minute_of_day.rem_euclid(1_440);
    let hour24 = clamped / 60;
    let minute = clamped % 60;
    let suffix = if hour24 < 12 { "AM" } else { "PM" };
    let hour12 = match hour24 % 12 {
        0 => 12,
        h => h,
    };
    if minute == 0 {
        format!("{hour12} {suffix}")
    } else {
        format!("{hour12}:{minute:02} {suffix}")
    }
}

fn default_pause_title(scope: &str, below_build: Option<u64>) -> String {
    if below_build.is_some() {
        match scope {
            SCOPE_ERP_LOGIN => "Sign-in needs an update".to_owned(),
            SCOPE_ERP_WRITES => "ERP changes need an update".to_owned(),
            SCOPE_BACKGROUND_SYNC => "Background sync needs an update".to_owned(),
            SCOPE_BACKUP_BACKUP => "Backup backup needs an update".to_owned(),
            SCOPE_ERP_ALL => "ERP sync needs an update".to_owned(),
            other if other.starts_with("page:") => {
                format!("{} needs an update", scope_label(other))
            }
            _ => "Update needed on this version".to_owned(),
        }
    } else {
        match scope {
            SCOPE_ERP_LOGIN => "Sign-in paused for maintenance".to_owned(),
            SCOPE_ERP_WRITES => "ERP changes paused".to_owned(),
            SCOPE_BACKGROUND_SYNC => "Background sync paused".to_owned(),
            SCOPE_BACKUP_BACKUP => "Backup backup paused".to_owned(),
            SCOPE_ERP_ALL => "ERP paused for maintenance".to_owned(),
            other if other.starts_with("page:") => {
                format!("{} paused for maintenance", scope_label(other))
            }
            _ => "Paused for maintenance".to_owned(),
        }
    }
}

fn default_pause_message(scope: &str, below_build: Option<u64>) -> String {
    if below_build.is_some() {
        match scope {
            SCOPE_ERP_LOGIN => "Update MITAOE Mate to sign in to ERP safely.",
            SCOPE_ERP_WRITES => "Update MITAOE Mate before submitting changes to ERP.",
            SCOPE_BACKGROUND_SYNC => "Update MITAOE Mate to resume background sync.",
            SCOPE_BACKUP_BACKUP => "Update MITAOE Mate to use Backup backup.",
            _ => "Update MITAOE Mate to keep refreshing from ERP. Your saved data is still available to view.",
        }
    } else {
        match scope {
            SCOPE_ERP_LOGIN => {
                "ERP sign-in is paused during ERP maintenance. Please check back soon."
            }
            SCOPE_ERP_WRITES => {
                "Submitting changes to ERP is paused during ERP maintenance. Please check back soon."
            }
            SCOPE_BACKGROUND_SYNC => {
                "Background sync is paused during ERP maintenance. Please check back soon."
            }
            SCOPE_BACKUP_BACKUP => {
                "Backup backup is paused for maintenance. Please check back soon."
            }
            _ => "Refreshing from ERP is paused during ERP maintenance. Your saved data is still available to view.",
        }
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: u64 = 1_797_150_000;

    fn sample_wire_json() -> serde_json::Value {
        json!({
            "schema": 1,
            "updatedAt": 1_797_100_000_u64,
            "versionPolicy": {
                "minBuild": 3_002_700_u64,
                "latestBuild": 3_002_700_u64,
                "latestVersion": "3.2.7",
                "allowOfflineRead": true,
                "playUrl": "https://play.google.com/store/apps/details?id=com.mitaoe.mate",
                "sideloadUrl": "https://github.com/kunal4060/mitaoe-mate/releases/latest",
                "noticeId": "erp-login-1209",
                "note": "ERP changed its session format. Update to keep syncing."
            },
            "killSwitches": [
                {
                    "scope": "erp_login",
                    "belowBuild": 3_002_700_u64,
                    "title": "Sign-in paused on this version",
                    "message": "ERP changed its login flow. Update MITAOE Mate to sign in safely.",
                    "noticeId": "erp-login-1209",
                    "expiresAt": 1_797_200_000_u64
                }
            ],
            "notices": [
                {
                    "id": "erp-login-1209",
                    "revision": 1,
                    "severity": "danger",
                    "title": "ERP login changed",
                    "shortMessage": "Sign-in is paused on older versions so your account isn't locked.",
                    "body": "ERP updated its sign-in page. Update to v3.2.7 for the fix.",
                    "belowBuild": 3_002_700_u64,
                    "minBuild": null,
                    "channels": ["play", "sideload"],
                    "dismissible": false,
                    "actionLabel": null,
                    "actionUrl": null,
                    "affectedScopes": ["erp_login", "page:attendance"],
                    "expiresAt": 1_797_200_000_u64,
                    "updatedAt": 1_797_100_000_u64
                }
            ]
        })
    }

    fn runtime(build: u64, channel: InstallChannel) -> ClientRuntimeInfo {
        ClientRuntimeInfo {
            app_build: build,
            app_version: "3.2.6".into(),
            install_channel: channel,
        }
    }

    #[test]
    fn wire_json_roundtrip_and_unknown_schema_fails_open() {
        let parsed = WireClientConfig::parse_value(sample_wire_json()).expect("valid schema 1");
        assert_eq!(parsed.schema, CLIENT_CONFIG_SCHEMA);
        assert_eq!(parsed.updated_at, 1_797_100_000);
        assert_eq!(parsed.kill_switches.len(), 1);
        assert_eq!(parsed.notices.len(), 1);

        let serialized = serde_json::to_value(&parsed).expect("serialize wire config");
        let reparsed = WireClientConfig::parse_value(serialized).expect("reparse wire config");
        assert_eq!(parsed, reparsed);

        let mut future = sample_wire_json();
        future["schema"] = json!(2);
        assert!(WireClientConfig::parse_value(future).is_none());

        let missing_schema = json!({ "updatedAt": 123 });
        assert!(WireClientConfig::parse_value(missing_schema).is_none());
        assert!(WireClientConfig::parse_value(json!("not-an-object")).is_none());
    }

    #[test]
    fn build_range_matching_and_updating_unlocks_immediately() {
        let wire = WireClientConfig::parse_value(sample_wire_json()).expect("valid wire");
        let empty = BTreeMap::new();

        // Older build 3002607 is blocked and forced to update.
        let old = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Play),
            &empty,
            NOW,
        );
        assert!(old.synced);
        assert!(old.is_login_paused());
        assert_eq!(old.notices.len(), 1);
        let update = old.update.as_ref().expect("update info");
        assert!(update.force_update);
        assert!(update.update_available);
        assert_eq!(update.update_url, DEFAULT_PLAY_URL);
        let login_pause = old.paused_for(SCOPE_ERP_LOGIN).expect("login paused");
        assert_eq!(login_pause.fix_build, Some(3_002_700));
        assert_eq!(login_pause.update_url.as_deref(), Some(DEFAULT_PLAY_URL));

        // Updated build 3002700 unlocks immediately.
        let fixed = evaluate_client_config(
            &wire,
            &runtime(3_002_700, InstallChannel::Play),
            &empty,
            NOW,
        );
        assert!(!fixed.is_login_paused());
        assert!(fixed.paused_scopes.is_empty());
        assert!(fixed.notices.is_empty());
        let fixed_update = fixed.update.as_ref().expect("update info");
        assert!(!fixed_update.force_update);
        assert!(!fixed_update.update_available);

        // Unset build (0) fails closed: treated as the oldest build, so below_build
        // kill-switches/notices and the force-update gate still apply to it. Play channel
        // because the sample notice targets play/sideload only; channel targeting is
        // orthogonal to the unknown-build fallback (a Debug build would not see it).
        let mut with_global = wire.clone();
        with_global.kill_switches.push(WireKillSwitch {
            scope: page_scope("exams"),
            below_build: None,
            title: None,
            message: None,
            notice_id: None,
            expires_at: None,
        });
        with_global.notices.push(WireClientNotice {
            id: "global-info".into(),
            revision: 1,
            severity: NoticeSeverity::Info,
            title: "Global outage".into(),
            short_message: "ERP maintenance".into(),
            body: "Details".into(),
            below_build: None,
            min_build: None,
            channels: None,
            dismissible: true,
            action_label: None,
            action_url: None,
            affected_scopes: Vec::new(),
            expires_at: None,
            updated_at: NOW,
        });
        with_global.notices.push(WireClientNotice {
            id: "min-build-only".into(),
            revision: 1,
            severity: NoticeSeverity::Info,
            title: "Newer builds only".into(),
            short_message: "Only >= 3002700".into(),
            body: "Details".into(),
            below_build: None,
            min_build: Some(3_002_700),
            channels: None,
            dismissible: true,
            action_label: None,
            action_url: None,
            affected_scopes: Vec::new(),
            expires_at: None,
            updated_at: NOW,
        });

        let zero =
            evaluate_client_config(&with_global, &runtime(0, InstallChannel::Play), &empty, NOW);
        assert!(zero.is_login_paused());
        assert!(zero.is_page_paused("exams").is_some());
        let zero_ids: Vec<&str> = zero.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(zero_ids, vec!["erp-login-1209", "global-info"]);
        let zero_update = zero.update.as_ref().expect("update info");
        assert!(zero_update.force_update);
        assert!(zero_update.update_available);

        // min_build matches when build >= min_build.
        let newer = evaluate_client_config(
            &with_global,
            &runtime(3_002_700, InstallChannel::Debug),
            &empty,
            NOW,
        );
        let ids: Vec<&str> = newer.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["global-info", "min-build-only"]);
    }

    #[test]
    fn expires_at_auto_expires_kill_switches_and_notices() {
        let wire = WireClientConfig::parse_value(sample_wire_json()).expect("valid wire");
        let empty = BTreeMap::new();
        let rt = runtime(3_002_607, InstallChannel::Play);

        let before = evaluate_client_config(&wire, &rt, &empty, 1_797_199_999);
        assert!(before.is_login_paused());
        assert_eq!(before.notices.len(), 1);

        let at_expiry = evaluate_client_config(&wire, &rt, &empty, 1_797_200_000);
        assert!(!at_expiry.is_login_paused());
        assert!(at_expiry.paused_scopes.is_empty());
        assert!(at_expiry.notices.is_empty());
        assert!(at_expiry.all_matching_notices.is_empty());
    }

    #[test]
    fn hierarchical_scopes_keep_backup_backup_independent_of_erp_all() {
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: None,
            kill_switches: vec![
                WireKillSwitch {
                    scope: SCOPE_ERP_ALL.into(),
                    below_build: None,
                    title: Some("ERP maintenance".into()),
                    message: Some("ERP is down for maintenance.".into()),
                    notice_id: Some("erp-down".into()),
                    expires_at: None,
                },
                WireKillSwitch {
                    scope: page_scope("attendance"),
                    below_build: None,
                    title: Some("Attendance specific".into()),
                    message: Some("Attendance parser paused.".into()),
                    notice_id: Some("att-note".into()),
                    expires_at: None,
                },
            ],
            notices: Vec::new(),
        };

        let view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );

        assert!(view.is_login_paused());
        assert!(view.is_background_sync_paused());
        assert!(view.paused_for(SCOPE_ERP_WRITES).is_some());
        assert!(view.is_page_paused("marks").is_some());
        assert_eq!(
            view.is_page_paused("marks").expect("marks paused").scope,
            SCOPE_ERP_ALL
        );
        // Exact page match takes precedence over erp_all.
        assert_eq!(
            view.is_page_paused("attendance")
                .expect("attendance paused")
                .scope,
            "page:attendance"
        );
        // Backup backup stays active during a ERP outage.
        assert!(!view.is_backup_paused());
        assert!(view.paused_for(SCOPE_BACKUP_BACKUP).is_none());
        // Unknown non-page scope checks exact match only.
        assert!(view.paused_for("other_scope").is_none());

        // Explicitly pausing backup_backup pauses it.
        let mut wire_backup = wire;
        wire_backup.kill_switches.push(WireKillSwitch {
            scope: SCOPE_BACKUP_BACKUP.into(),
            below_build: None,
            title: None,
            message: None,
            notice_id: None,
            expires_at: None,
        });
        let view_backup = evaluate_client_config(
            &wire_backup,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        assert!(view_backup.is_backup_paused());
    }

    #[test]
    fn dismissal_tracks_id_and_revision_and_retains_all_matching_notices() {
        let make_wire = |rev: u32| WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: None,
            kill_switches: Vec::new(),
            notices: vec![
                WireClientNotice {
                    id: "info-old".into(),
                    revision: rev,
                    severity: NoticeSeverity::Info,
                    title: "Info".into(),
                    short_message: "Short".into(),
                    body: "Body".into(),
                    dismissible: true,
                    updated_at: NOW - 10,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "warn-new".into(),
                    revision: rev,
                    severity: NoticeSeverity::Warning,
                    title: "Warning".into(),
                    short_message: "Short".into(),
                    body: "Body".into(),
                    dismissible: true,
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "danger-locked".into(),
                    revision: rev,
                    severity: NoticeSeverity::Danger,
                    title: "Danger".into(),
                    short_message: "Short".into(),
                    body: "Body".into(),
                    dismissible: false,
                    updated_at: NOW - 100,
                    ..WireClientNotice::default()
                },
            ],
        };

        let rt = runtime(3_002_607, InstallChannel::Play);
        let mut dismissed = BTreeMap::new();
        dismissed.insert("warn-new".to_owned(), 1);
        dismissed.insert("danger-locked".to_owned(), 99);

        let view = evaluate_client_config(&make_wire(1), &rt, &dismissed, NOW);
        // Sorted danger > warning > info; non-dismissible danger ignores dismissal; warn-new is
        // hidden from `notices` but retained in `all_matching_notices`.
        let visible_ids: Vec<&str> = view.notices.iter().map(|n| n.id.as_str()).collect();
        let all_ids: Vec<&str> = view
            .all_matching_notices
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(visible_ids, vec!["danger-locked", "info-old"]);
        assert_eq!(all_ids, vec!["danger-locked", "warn-new", "info-old"]);

        // Bumping revision re-shows warn-new.
        let bumped = evaluate_client_config(&make_wire(2), &rt, &dismissed, NOW);
        let bumped_ids: Vec<&str> = bumped.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(bumped_ids, vec!["danger-locked", "warn-new", "info-old"]);
    }

    #[test]
    fn channel_filtering_and_trusted_url_sanitization() {
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: Some(WireVersionPolicy {
                min_build: None,
                latest_build: Some(3_002_700),
                latest_version: Some("3.2.7".into()),
                allow_offline_read: true,
                play_url: Some(
                    "https://play.google.com/store/apps/details?id=com.mitaoe.mate&hl=en".into(),
                ),
                sideload_url: Some("http://insecure.example/apk".into()),
                notice_id: None,
                note: None,
            }),
            kill_switches: Vec::new(),
            notices: vec![
                WireClientNotice {
                    id: "play-only".into(),
                    revision: 1,
                    severity: NoticeSeverity::Info,
                    title: "Play notice".into(),
                    short_message: "For Play".into(),
                    body: "Body".into(),
                    channels: Some(vec![InstallChannel::Play]),
                    action_label: Some("Open".into()),
                    action_url: Some("https://mitaoe.mastersofterp.in/status".into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "sideload-only".into(),
                    revision: 1,
                    severity: NoticeSeverity::Info,
                    title: "Sideload notice".into(),
                    short_message: "For sideload".into(),
                    body: "Body".into(),
                    channels: Some(vec![InstallChannel::Sideload]),
                    action_label: Some("Bad".into()),
                    action_url: Some("javascript:alert(1)".into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "all-channels".into(),
                    revision: 1,
                    severity: NoticeSeverity::Info,
                    title: "All".into(),
                    short_message: "Everyone".into(),
                    body: "Body".into(),
                    channels: Some(Vec::new()),
                    updated_at: NOW - 1,
                    ..WireClientNotice::default()
                },
            ],
        };

        let play_view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Play),
            &BTreeMap::new(),
            NOW,
        );
        assert_eq!(
            play_view.update.as_ref().expect("update").update_url,
            "https://play.google.com/store/apps/details?id=com.mitaoe.mate&hl=en"
        );
        let play_ids: Vec<&str> = play_view.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(play_ids, vec!["play-only", "all-channels"]);
        assert_eq!(
            play_view.notices[0].action_url.as_deref(),
            Some("https://mitaoe.mastersofterp.in/status")
        );

        let sideload_view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        // Insecure http:// sideload_url falls back to DEFAULT_SIDELOAD_URL.
        assert_eq!(
            sideload_view.update.as_ref().expect("update").update_url,
            DEFAULT_SIDELOAD_URL
        );
        let sideload_ids: Vec<&str> = sideload_view
            .notices
            .iter()
            .map(|n| n.id.as_str())
            .collect();
        assert_eq!(sideload_ids, vec!["sideload-only", "all-channels"]);
        assert_eq!(sideload_view.notices[0].action_url, None);

        let debug_view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Debug),
            &BTreeMap::new(),
            NOW,
        );
        assert_eq!(
            debug_view.update.as_ref().expect("update").update_url,
            DEFAULT_SIDELOAD_URL
        );
        let debug_ids: Vec<&str> = debug_view.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(debug_ids, vec!["all-channels"]);
    }

    #[test]
    fn fallback_copy_and_previews_never_mention_cache() {
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: None,
            kill_switches: vec![
                WireKillSwitch {
                    scope: SCOPE_ERP_LOGIN.into(),
                    below_build: Some(3_002_700),
                    ..WireKillSwitch::default()
                },
                WireKillSwitch {
                    scope: page_scope("marks"),
                    below_build: None,
                    ..WireKillSwitch::default()
                },
            ],
            notices: Vec::new(),
        };
        let rt = runtime(3_002_607, InstallChannel::Play);
        let view = evaluate_client_config(&wire, &rt, &BTreeMap::new(), NOW);
        assert_eq!(view.paused_scopes.len(), 2);
        for paused in &view.paused_scopes {
            assert!(!paused.title.is_empty());
            assert!(!paused.message.is_empty());
            assert!(!paused.title.to_lowercase().contains("cache"));
            assert!(!paused.message.to_lowercase().contains("cache"));
        }

        for kind in [
            ConfigPreviewKind::Off,
            ConfigPreviewKind::LoginPaused,
            ConfigPreviewKind::ErpNotice,
            ConfigPreviewKind::AttendancePaused,
            ConfigPreviewKind::UpdatePill,
            ConfigPreviewKind::ForceUpdate,
        ] {
            let preview = client_config_preview(kind, &rt, NOW);
            for notice in &preview.all_matching_notices {
                assert!(!notice.title.to_lowercase().contains("cache"));
                assert!(!notice.short_message.to_lowercase().contains("cache"));
                assert!(!notice.body.to_lowercase().contains("cache"));
            }
            for paused in &preview.paused_scopes {
                assert!(!paused.title.to_lowercase().contains("cache"));
                assert!(!paused.message.to_lowercase().contains("cache"));
            }
        }

        assert!(!client_config_preview(ConfigPreviewKind::Off, &rt, NOW).synced);
        assert!(client_config_preview(ConfigPreviewKind::LoginPaused, &rt, NOW).is_login_paused());
        assert_eq!(
            client_config_preview(ConfigPreviewKind::ErpNotice, &rt, NOW)
                .notices
                .len(),
            1
        );
        assert!(
            client_config_preview(ConfigPreviewKind::AttendancePaused, &rt, NOW)
                .is_page_paused("attendance")
                .is_some()
        );
        let pill = client_config_preview(ConfigPreviewKind::UpdatePill, &rt, NOW)
            .update
            .expect("update pill");
        assert!(pill.update_available && !pill.force_update);
        let forced = client_config_preview(ConfigPreviewKind::ForceUpdate, &rt, NOW);
        assert!(forced.update.as_ref().expect("force update").force_update);
        assert!(forced.is_login_paused());
        assert!(!forced.is_backup_paused());
    }

    #[test]
    fn fix_action_eta_empty_notice_filter_and_scoped_labels() {
        let mut wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: Some(WireVersionPolicy {
                latest_build: Some(3_002_700),
                latest_version: Some("3.2.9".into()),
                ..WireVersionPolicy::default()
            }),
            kill_switches: vec![
                // Maintenance pause (no below_build): MUST get Wait even though update_available is true!
                WireKillSwitch {
                    scope: page_scope("attendance"),
                    below_build: None,
                    title: None,
                    message: None,
                    notice_id: None,
                    expires_at: Some(NOW + 3_600),
                },
                // Build-gated pause: MUST get Update.
                WireKillSwitch {
                    scope: page_scope("marks"),
                    below_build: Some(3_002_700),
                    title: None,
                    message: None,
                    notice_id: Some("marks-note".into()),
                    expires_at: Some(NOW + 90 * 3_600), // > 48h -> no ETA
                },
            ],
            notices: vec![
                // Blank title is dropped; title-only notice keeps its title and falls back short_message to body.
                WireClientNotice {
                    id: "blank-title".into(),
                    title: "   ".into(),
                    short_message: "Hi".into(),
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "title-only".into(),
                    title: "Heads up".into(),
                    short_message: "".into(),
                    body: "Fallback summary".into(),
                    updated_at: NOW - 10,
                    ..WireClientNotice::default()
                },
                // Unrelated INFO notice must NOT inherit attendance/marks paused scopes.
                WireClientNotice {
                    id: "info-only".into(),
                    severity: NoticeSeverity::Info,
                    title: "Exam schedule published".into(),
                    short_message: "Fall FAT dates are live.".into(),
                    action_label: Some("View PDF".into()),
                    action_url: Some("https://mitaoe.mastersofterp.in/exams/schedule".into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "marks-note".into(),
                    severity: NoticeSeverity::Warning,
                    title: "Marks layout changed".into(),
                    short_message: "Update to refresh marks.".into(),
                    below_build: Some(3_002_700),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
            ],
        };

        let view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Play),
            &BTreeMap::new(),
            NOW,
        );
        assert_eq!(view.update_button_label, "Update on Google Play");

        let att = view
            .is_page_paused("attendance")
            .expect("attendance paused");
        assert_eq!(att.label, "Attendance");
        assert_eq!(att.title, "Attendance paused for maintenance");
        assert_eq!(att.fix_action, StatusFixAction::Wait);
        assert!(
            att.eta_short
                .as_deref()
                .is_some_and(|s| s.starts_with("Back ~"))
        );
        assert!(
            att.eta_detail
                .as_deref()
                .is_some_and(|s| s.starts_with("Expected back"))
        );
        assert!(att.is_erp_scope);

        let marks = view.is_page_paused("marks").expect("marks paused");
        assert_eq!(marks.title, "Marks needs an update");
        assert!(matches!(marks.fix_action, StatusFixAction::Update { .. }));
        assert_eq!(marks.eta_short, None);

        // Blank-title notice dropped; marks-note, info-only, and title-only remain.
        let ids: Vec<&str> = view.notices.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, vec!["marks-note", "info-only", "title-only"]);
        assert_eq!(
            view.notice_by_id("title-only")
                .expect("title-only")
                .short_message,
            "Fallback summary"
        );
        assert!(view.page_pauses.iter().any(|p| p.route_id == "attendance"));
        assert!(view.page_pauses.iter().any(|p| p.route_id == "marks"));

        let info = view.notice_by_id("info-only").expect("info notice");
        assert!(info.affected_scope_labels.is_empty());
        assert!(!info.is_erp_scope);
        assert!(matches!(
            info.fix_action,
            StatusFixAction::Link { ref label, .. } if label == "View PDF"
        ));

        let marks_note = view.notice_by_id("marks-note").expect("marks note");
        assert_eq!(marks_note.affected_scope_labels, vec!["Marks"]);
        assert!(marks_note.is_erp_scope);
        assert!(matches!(
            marks_note.fix_action,
            StatusFixAction::Update { .. }
        ));

        // Sideload channel formats APK button label with version.
        wire.kill_switches.clear();
        let sideload = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        assert_eq!(sideload.update_button_label, "Download v3.2.9 APK");
        assert_eq!(route_to_scope("attendance"), Some("page:attendance"));
        assert_eq!(route_to_scope("unknown"), None);
    }

    #[test]
    fn untrusted_remote_urls_and_miscased_scopes_fail_closed() {
        // Any-host / userinfo-disguised / lookalike URLs are rejected for every kind.
        for hostile in [
            "https://evil.example/app.apk",
            "https://github.com@evil.example/kunal4060/mitaoe-mate/releases/latest",
            "https://play.google.com@evil.example/store/apps/details?id=com.mitaoe.mate",
            "https://user@github.com/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com.evil.example/kunal4060/mitaoe-mate/releases/latest",
            "https://evilgithub.com/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com/other/mitaoe-mate/releases/latest",
            "https://github.com/kunal4060/mitaoe-mate-evil/releases/latest",
            "https://github.com/kunal4060/mitaoe-mate/releases/%2e%2e/%2e%2e/other",
            "https://github.com:8443/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com./kunal4060/mitaoe-mate/releases/latest",
            "https://play.google.com/store/apps/details?id=com.evil.app",
            "https://play.google.com/store/apps/details?id=com.mitaoe.mate&id=com.evil.app",
            "http://github.com/kunal4060/mitaoe-mate/releases/latest",
            "https://github.com\\@evil.example/kunal4060/mitaoe-mate/releases/latest",
        ] {
            for kind in [UrlKind::Play, UrlKind::Sideload, UrlKind::Notice] {
                assert_eq!(sanitize_trusted_url(Some(hostile), kind), None, "{hostile}");
            }
        }
        // Trusted destinations pass, canonicalised (scheme/host lowercased, :443 dropped).
        assert_eq!(
            sanitize_trusted_url(
                Some("HTTPS://GitHub.COM:443/kunal4060/mitaoe-mate/releases/download/v1/app.apk"),
                UrlKind::Sideload
            )
            .as_deref(),
            Some("https://github.com/kunal4060/mitaoe-mate/releases/download/v1/app.apk")
        );
        assert_eq!(
            sanitize_trusted_url(Some(DEFAULT_PLAY_URL), UrlKind::Play).as_deref(),
            Some(DEFAULT_PLAY_URL)
        );
        assert_eq!(
            sanitize_trusted_url(
                Some("https://mitaoe.mastersofterp.in/notice#top"),
                UrlKind::Notice
            )
            .as_deref(),
            Some("https://mitaoe.mastersofterp.in/notice#top")
        );
        // Payment is permanently out, remote config included: a payment
        // page on a trusted host (the ERP's own fee-payment route, an SPA
        // checkout fragment, a gateway-named repo path) drops here, while
        // the read-only fees page on the same host stays a valid link.
        for hostile in [
            "https://mitaoe.mastersofterp.in/student/onlinePayment",
            "https://mitaoe.mastersofterp.in/payonline",
            "https://mitaoe.mastersofterp.in/app#/checkout",
            "https://mitaoe.mastersofterp.in/login?next=/paynow",
            "https://github.com/kunal4060/mitaoe-mate/releases/download/v1/payment.apk",
            // Compound pay-brand segments, in the path and in the tail alike:
            // the Kotlin opener already refused these; sanitising must too.
            "https://mitaoe.mastersofterp.in/stripepay",
            "https://mitaoe.mastersofterp.in/app#/amazonpay",
            "https://mitaoe.mastersofterp.in/login?next=/autopay",
            // Full-width spellings fold to the payment route they read as
            // (Kotlin's `normalizedPaymentText`), path and tail alike.
            "https://mitaoe.mastersofterp.in/ｐａｙｍｅｎｔ",
            "https://mitaoe.mastersofterp.in/login?next=/ｐａｙｎｏｗ",
            // The exam-fee route in every spelling, as the Kotlin opener
            // refuses it: forward short/long ("examinationfee" does not
            // contain "examfee"), reversed, delimited, and in the tail.
            "https://mitaoe.mastersofterp.in/student/applyForExamFees",
            "https://mitaoe.mastersofterp.in/student/applyForExaminationFees",
            "https://mitaoe.mastersofterp.in/examinationfee",
            "https://mitaoe.mastersofterp.in/examination/fees",
            "https://mitaoe.mastersofterp.in/exam/fees",
            "https://mitaoe.mastersofterp.in/student/feesexamination",
            "https://mitaoe.mastersofterp.in/fees/exam",
            "https://mitaoe.mastersofterp.in/login?next=/examinationfee",
            "https://mitaoe.mastersofterp.in/app#/examination/fees",
            "https://mitaoe.mastersofterp.in/app#/exam/fees",
            // Fee-office route names and the compounded gateway.
            "https://mitaoe.mastersofterp.in/student/generateChallan",
            "https://mitaoe.mastersofterp.in/neftTransfer",
            "https://mitaoe.mastersofterp.in/netBanking",
            "https://mitaoe.mastersofterp.in/paygateway",
            "https://mitaoe.mastersofterp.in/login?next=/generateChallan",
            "https://mitaoe.mastersofterp.in/billPayableNow",
        ] {
            for kind in [UrlKind::Notice, UrlKind::NoticeNoUpdateDestination] {
                assert_eq!(sanitize_trusted_url(Some(hostile), kind), None, "{hostile}");
            }
        }
        assert!(
            sanitize_trusted_url(
                Some("https://mitaoe.mastersofterp.in/fees/details"),
                UrlKind::Notice
            )
            .is_some()
        );
        // Ordinary words ending in `lay`/`pany` are not pay compounds,
        // exam/examination feedback is not an exam fee, a read-only
        // payable amount is not the pay verb, and words merely carrying
        // a bank-transfer acronym stay ordinary.
        for benign in [
            "https://mitaoe.mastersofterp.in/display/status",
            "https://mitaoe.mastersofterp.in/company/notice",
            "https://mitaoe.mastersofterp.in/exam/feedback",
            "https://mitaoe.mastersofterp.in/examination/feedback",
            "https://mitaoe.mastersofterp.in/examinationfeedback",
            "https://mitaoe.mastersofterp.in/fee/examfeedback",
            "https://mitaoe.mastersofterp.in/billPayableAmount",
            "https://mitaoe.mastersofterp.in/feePayableDetails",
            "https://mitaoe.mastersofterp.in/glimpses",
            "https://mitaoe.mastersofterp.in/online/ftp",
        ] {
            assert!(
                sanitize_trusted_url(Some(benign), UrlKind::Notice).is_some(),
                "{benign}"
            );
        }
        // A repo page is a valid notice link but not a valid APK/update destination.
        assert!(
            sanitize_trusted_url(
                Some("https://github.com/kunal4060/mitaoe-mate/issues/1"),
                UrlKind::Notice
            )
            .is_some()
        );
        assert_eq!(
            sanitize_trusted_url(
                Some("https://github.com/kunal4060/mitaoe-mate/issues/1"),
                UrlKind::Sideload
            ),
            None
        );

        // End to end: hostile update/notice URLs fall back / drop, and miscased
        // kill-switch scopes still pause (deduped against their canonical form).
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: Some(WireVersionPolicy {
                min_build: Some(3_002_700),
                latest_build: Some(3_002_700),
                play_url: Some("https://play.google.com@evil.example/x".into()),
                sideload_url: Some("https://evil.example/app.apk".into()),
                ..WireVersionPolicy::default()
            }),
            kill_switches: vec![
                WireKillSwitch {
                    scope: " ERP_LOGIN ".into(),
                    below_build: Some(3_002_700),
                    ..WireKillSwitch::default()
                },
                WireKillSwitch {
                    scope: "erp_login".into(),
                    below_build: None,
                    ..WireKillSwitch::default()
                },
                WireKillSwitch {
                    scope: "Page:Attendance".into(),
                    below_build: None,
                    ..WireKillSwitch::default()
                },
            ],
            notices: vec![WireClientNotice {
                id: "hostile-link".into(),
                title: "Notice".into(),
                body: "Body".into(),
                action_label: Some("Open".into()),
                action_url: Some("https://github.com@evil.example/x".into()),
                affected_scopes: vec!["ERP_ALL".into()],
                updated_at: NOW,
                ..WireClientNotice::default()
            }],
        };
        for (channel, expected_url) in [
            (InstallChannel::Play, DEFAULT_PLAY_URL),
            (InstallChannel::Sideload, DEFAULT_SIDELOAD_URL),
        ] {
            let view =
                evaluate_client_config(&wire, &runtime(3_002_607, channel), &BTreeMap::new(), NOW);
            assert_eq!(
                view.update.as_ref().expect("update").update_url,
                expected_url
            );
            assert!(view.is_login_paused());
            assert!(view.is_page_paused("attendance").is_some());
            assert_eq!(view.paused_scopes.len(), 2);
            let notice = view.notice_by_id("hostile-link").expect("notice");
            assert_eq!(notice.action_url, None);
            assert_eq!(notice.fix_action, StatusFixAction::Wait);
            assert_eq!(notice.affected_scopes, vec!["erp_all"]);
            assert!(notice.is_erp_scope);
        }
    }

    #[test]
    fn unavailable_channel_never_offers_play_or_apk_but_still_pauses() {
        // iOS until its distribution channel is decided: even a payload that
        // supplies (trusted) Play and sideload URLs must not turn into an
        // update offer, while kill-switches and the force-update flag still
        // apply so the UI can explain the gate honestly.
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: Some(WireVersionPolicy {
                min_build: Some(3_002_700),
                latest_build: Some(3_002_700),
                latest_version: Some("3.2.7".into()),
                play_url: Some(DEFAULT_PLAY_URL.into()),
                sideload_url: Some(DEFAULT_SIDELOAD_URL.into()),
                ..WireVersionPolicy::default()
            }),
            kill_switches: vec![WireKillSwitch {
                scope: SCOPE_ERP_LOGIN.into(),
                below_build: Some(3_002_700),
                ..WireKillSwitch::default()
            }],
            notices: vec![
                WireClientNotice {
                    id: "play-link".into(),
                    title: "Notice".into(),
                    body: "Body".into(),
                    below_build: Some(3_002_700),
                    channels: Some(vec![InstallChannel::Play]),
                    action_label: Some("Update".into()),
                    action_url: Some(DEFAULT_PLAY_URL.into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "erp-link".into(),
                    title: "Notice".into(),
                    body: "Body".into(),
                    below_build: Some(3_002_700),
                    action_label: Some("Open ERP".into()),
                    action_url: Some("https://mitaoe.mastersofterp.in/status".into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "apk-link".into(),
                    title: "Notice".into(),
                    body: "Body".into(),
                    action_label: Some("Download".into()),
                    action_url: Some(DEFAULT_SIDELOAD_URL.into()),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
            ],
        };
        let view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Unavailable),
            &BTreeMap::new(),
            NOW,
        );
        let update = view.update.as_ref().expect("update info");
        assert!(update.force_update && update.update_available);
        assert_eq!(update.update_url, "");
        assert_eq!(view.update_button_label, "Update unavailable");
        // Kill-switch still pauses; its fix is Wait, with no update URL.
        let paused = view.paused_for(SCOPE_ERP_LOGIN).expect("login paused");
        assert_eq!(paused.fix_action, StatusFixAction::Wait);
        assert_eq!(paused.update_url, None);
        // Play-targeted notice does not match; ERP link survives as a Link,
        // the GitHub-releases/APK link is dropped to Wait.
        assert!(view.notice_by_id("play-link").is_none());
        let erp = view.notice_by_id("erp-link").expect("erp notice");
        assert!(matches!(erp.fix_action, StatusFixAction::Link { .. }));
        let apk = view.notice_by_id("apk-link").expect("apk notice");
        assert_eq!(apk.action_url, None);
        assert_eq!(apk.fix_action, StatusFixAction::Wait);
        // An unknown future channel name must not fail the whole parse
        // (that would drop every kill-switch): it deserialises as
        // Unavailable and simply matches no Play/Sideload/Debug build.
        let parsed = WireClientConfig::parse_value(json!({
            "schema": 1,
            "killSwitches": [{ "scope": "erp_login", "belowBuild": 3002700 }],
            "notices": [{
                "id": "future", "title": "T", "body": "B",
                "channels": ["appstore"]
            }]
        }))
        .expect("unknown channel still parses");
        assert_eq!(parsed.kill_switches.len(), 1);
        assert_eq!(
            parsed.notices[0].channels,
            Some(vec![InstallChannel::Unavailable])
        );
        assert_eq!(InstallChannel::default(), InstallChannel::Unavailable);
    }

    #[test]
    fn one_malformed_entry_does_not_drop_kill_switches() {
        // A mistyped notice field, an unknown severity and a spoofed latestVersion
        // in one payload: the kill-switch must still pause, the unknown-severity
        // notice still shows (as Info), and the version string must not reach the
        // update button.
        let parsed = WireClientConfig::parse_value(json!({
            "schema": 1,
            "updatedAt": NOW,
            "versionPolicy": {
                "latestBuild": 3_002_700,
                "latestVersion": "3.2.7\nTap here to verify your password"
            },
            "killSwitches": [
                { "scope": "erp_login", "belowBuild": 3_002_700 }
            ],
            "notices": [
                { "id": "broken", "title": "T", "body": "B", "revision": -1 },
                {
                    "id": "future-severity", "title": "T", "body": "B",
                    "severity": "critical",
                    "affectedScopes": ["ERP_ALL", "erp_all", "page:marks"]
                }
            ]
        }))
        .expect("supported schema salvages well-formed entries");
        assert_eq!(parsed.kill_switches.len(), 1);
        assert_eq!(parsed.kill_switches[0].scope, SCOPE_ERP_LOGIN);
        assert_eq!(parsed.notices.len(), 1);
        assert_eq!(parsed.notices[0].severity, NoticeSeverity::Info);

        let view = evaluate_client_config(
            &parsed,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        assert!(
            view.is_login_paused(),
            "kill-switch survives the broken notice"
        );
        assert_eq!(view.update_button_label, "Download APK");
        assert_eq!(view.update.as_ref().expect("update").latest_version, None);
        let notice = view.notice_by_id("future-severity").expect("notice shows");
        assert_eq!(notice.affected_scopes, vec!["erp_all", "page:marks"]);
        // A plain version still reaches the button.
        assert_eq!(
            clean_version(Some(" 3.2.7-beta.1 ")).as_deref(),
            Some("3.2.7-beta.1")
        );
        assert_eq!(clean_version(Some("v3.2.7")).as_deref(), Some("3.2.7"));
        assert_eq!(clean_version(Some(&"1".repeat(33))), None);

        // But a payload whose kill-switches/versionPolicy cannot be read is None,
        // so the caller keeps the previous config instead of unpausing everything.
        for broken in [
            json!({ "schema": 1, "killSwitches": [{ "scope": "erp_login", "belowBuild": "soon" }] }),
            json!({ "schema": 1, "killSwitches": { "scope": "erp_login" } }),
            json!({ "schema": 1, "versionPolicy": { "minBuild": "soon" }, "notices": [{ "id": 1 }] }),
            json!({ "schema": 1, "updatedAt": "now", "notices": [{ "id": 1 }] }),
        ] {
            assert!(WireClientConfig::parse_value(broken).is_none());
        }

        // A `null` list/timestamp is an absent field, and a `notices` that is
        // not even a list drops only the notices: in both shapes the
        // kill-switch still applies instead of the payload being refused
        // whole and the kept (older) config staying in force.
        for salvaged in [
            json!({
                "schema": 1, "updatedAt": null,
                "killSwitches": [{ "scope": "erp_login", "belowBuild": 3_002_700 }],
                "notices": null,
            }),
            json!({
                "schema": 1,
                "killSwitches": [{ "scope": "erp_login", "belowBuild": 3_002_700 }],
                "notices": { "id": "not-a-list" },
            }),
            json!({ "schema": 1, "killSwitches": null, "notices": [] }),
        ] {
            let parsed = WireClientConfig::parse_value(salvaged)
                .expect("null/malformed notices must not refuse the payload");
            assert!(parsed.notices.is_empty());
        }
        let parsed = WireClientConfig::parse_value(json!({
            "schema": 1, "updatedAt": null,
            "killSwitches": [{ "scope": "erp_login", "belowBuild": 3_002_700 }],
            "notices": { "id": "not-a-list" },
        }))
        .expect("kill-switch survives a malformed notices container");
        assert_eq!(parsed.updated_at, 0);
        assert_eq!(parsed.kill_switches.len(), 1);
        let view = evaluate_client_config(
            &parsed,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        assert!(view.is_login_paused());

        // A `null` boolean is likewise an absent field: it must not refuse
        // the payload (dropping its kill-switch) or drop its notice.
        let parsed = WireClientConfig::parse_value(json!({
            "schema": 1,
            "versionPolicy": { "allowOfflineRead": null },
            "killSwitches": [{ "scope": "erp_login", "belowBuild": 3_002_700 }],
            "notices": [{ "id": "n", "title": "T", "body": "B", "dismissible": null }],
        }))
        .expect("null booleans must not refuse the payload");
        assert_eq!(
            parsed
                .version_policy
                .as_ref()
                .map(|policy| policy.allow_offline_read),
            Some(true)
        );
        assert_eq!(parsed.notices.len(), 1);
        assert!(!parsed.notices[0].dismissible);
        let view = evaluate_client_config(
            &parsed,
            &runtime(3_002_607, InstallChannel::Sideload),
            &BTreeMap::new(),
            NOW,
        );
        assert!(view.is_login_paused(), "kill-switch survives null booleans");
    }

    #[test]
    fn duplicate_notice_ids_collapse_and_oversized_configs_are_refused() {
        // Same id twice: only the highest revision renders/resolves.
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: None,
            kill_switches: Vec::new(),
            notices: vec![
                WireClientNotice {
                    id: "dup".into(),
                    revision: 1,
                    title: "Old".into(),
                    body: "Old body".into(),
                    updated_at: NOW,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "dup".into(),
                    revision: 2,
                    severity: NoticeSeverity::Danger,
                    title: "New".into(),
                    body: "New body".into(),
                    updated_at: NOW - 100,
                    ..WireClientNotice::default()
                },
                WireClientNotice {
                    id: "dup".into(),
                    revision: 2,
                    title: "Same revision, older".into(),
                    body: "Stale".into(),
                    updated_at: NOW - 200,
                    ..WireClientNotice::default()
                },
            ],
        };
        let view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Play),
            &BTreeMap::new(),
            NOW,
        );
        assert_eq!(view.all_matching_notices.len(), 1);
        assert_eq!(view.notice_by_id("dup").expect("dup").title, "New");

        // Entry caps: an oversized payload is refused whole (kept config stays),
        // on both the clean-parse and salvage paths.
        let many_switches = json!({
            "schema": 1,
            "killSwitches": (0..257).map(|i| json!({ "scope": format!("page:p{i}") })).collect::<Vec<_>>(),
        });
        assert!(WireClientConfig::parse_value(many_switches).is_none());
        let many_notices = json!({
            "schema": 1,
            "notices": (0..257).map(|i| json!({ "id": format!("n{i}"), "title": "T", "body": "B" })).collect::<Vec<_>>(),
        });
        assert!(WireClientConfig::parse_value(many_notices).is_none());
        let at_cap = json!({
            "schema": 1,
            "killSwitches": [{ "scope": "erp_login" }],
            "notices": [{ "id": "ok", "title": "T", "body": "B" }],
        });
        assert!(WireClientConfig::parse_value(at_cap).is_some());

        // Per-entry size is capped too: one notice with a huge body, or a huge
        // affected-scopes list, is refused whole even though the entry counts
        // are tiny (the Convex path has no upstream byte cap in this crate).
        let huge_body = json!({
            "schema": 1,
            "killSwitches": [{ "scope": "erp_login" }],
            "notices": [{ "id": "big", "title": "T", "body": "x".repeat(256 * 1024) }],
        });
        assert!(WireClientConfig::parse_value(huge_body).is_none());
        let many_scopes = json!({
            "schema": 1,
            "notices": [{
                "id": "wide", "title": "T", "body": "B",
                "affectedScopes": (0..65).map(|i| format!("page:p{i}")).collect::<Vec<_>>(),
            }],
        });
        assert!(WireClientConfig::parse_value(many_scopes).is_none());

        // A kill-switch scope that cannot be canonicalised is a kill-switch
        // that cannot be read: refused whole, so the kept config's pauses stay
        // instead of evaluation silently dropping the mistyped scope.
        for scope in ["erp-login", "", "page:", "erp login"] {
            let mistyped = json!({
                "schema": 1,
                "killSwitches": [{ "scope": scope }],
            });
            assert!(
                WireClientConfig::parse_value(mistyped).is_none(),
                "scope {scope:?} must refuse the payload"
            );
        }
    }

    #[test]
    fn display_copy_is_cleaned_and_url_escapes_drop() {
        // Bidi/control spoofing in remote copy must not reach the shell:
        // a U+202E in a title or action label can visually reorder it
        // into a different instruction.
        let wire = WireClientConfig {
            schema: CLIENT_CONFIG_SCHEMA,
            updated_at: NOW,
            version_policy: Some(WireVersionPolicy {
                note: Some("Update\u{202e} now\u{0007}".into()),
                ..WireVersionPolicy::default()
            }),
            kill_switches: vec![WireKillSwitch {
                scope: SCOPE_ERP_LOGIN.into(),
                title: Some("\u{202e}Sign-in paused".into()),
                message: Some("Wait\u{200b} please".into()),
                ..WireKillSwitch::default()
            }],
            notices: vec![WireClientNotice {
                id: "spoof".into(),
                title: "Fees\u{202e} details".into(),
                short_message: "Read\u{0001} this".into(),
                body: "Line one\nLine two".into(),
                action_label: Some("Open\u{2066} ERP".into()),
                action_url: Some("https://mitaoe.mastersofterp.in/status".into()),
                updated_at: NOW,
                ..WireClientNotice::default()
            }],
        };
        let view = evaluate_client_config(
            &wire,
            &runtime(3_002_607, InstallChannel::Play),
            &BTreeMap::new(),
            NOW,
        );
        let paused = view.paused_for(SCOPE_ERP_LOGIN).expect("paused");
        assert_eq!(paused.title, "Sign-in paused");
        assert_eq!(paused.message, "Wait please");
        assert_eq!(
            view.update.as_ref().expect("update").note.as_deref(),
            Some("Update now")
        );
        let notice = view.notice_by_id("spoof").expect("notice");
        assert_eq!(notice.title, "Fees details");
        assert_eq!(notice.short_message, "Read this");
        assert_eq!(notice.body, "Line one\nLine two");
        assert_eq!(notice.action_label.as_deref(), Some("Open ERP"));

        // Protocol-relative path escape and markup characters in a
        // trusted-host URL drop; a percent-encoded tab does not glue a
        // payment word past the payment check.
        for hostile in [
            "https://mitaoe.mastersofterp.in//evil.example/x",
            "https://mitaoe.mastersofterp.in/\"><script>",
            "https://mitaoe.mastersofterp.in/pa%09yment",
        ] {
            assert_eq!(
                sanitize_trusted_url(Some(hostile), UrlKind::Notice),
                None,
                "{hostile}"
            );
        }
    }
}
