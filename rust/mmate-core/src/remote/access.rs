//! Global invite-only gate (`invite_only`), per-feature server gate (`server_invite_only` +
//! `invites` table), runtime feature flags, and live Discord link synced from Convex `access:check`
//! and cached on disk in `access.json`.
//!
//! Offline invariants:
//! - Cached global admission, feature flags, and `discord_url` survive restarts and offline
//!   launches; transient network errors or disconnects never lock out an already-admitted student.
//! - Fresh installs (with a configured server URL) fail closed on `InviteStatus::Checking` /
//!   `InviteStatus::Failed` until Convex answers whether the global `invite_only` gate is enabled.
//! - When global `invite_only` is ON and the student isn't in `invites`, the whole app shows
//!   `InviteGateScreen` and unlocks live when invited or when `invite_only` is turned off.
//! - When global `invite_only` is OFF and `server_invite_only` is ON, every student enters the app
//!   and uses local ERP directly while server-side features and Backup backup stay gated on the
//!   shared `invites` table.
//! - Builds compiled without `MMATE_SERVER_URL` (and no server configured in Settings → Advanced)
//!   run in local-only mode with no Convex calls and all server features disabled.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, PoisonError, Weak};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, warn};

use crate::device::EdgeError;
use crate::host::PlatformCleanup;
use crate::obs::mint_flow_id;
use crate::remote::backend::{Backend, Kind, auth};
use crate::{Core, demo, traced};
use mmate_domain::foundations::session_phase::{InviteFailureKind, InviteStatus, SessionEvent};
use mmate_domain::policy::problem::{CoreError, Problem, ProblemKind};
use mmate_domain::shell::FeatureFlags;

pub(crate) const FILE: &str = "access.json";

/// Fallback Discord invite URL used only until Convex `access:check` has answered at least once.
/// Once Convex answers, `discordUrl: null` means the admin explicitly cleared the link.
pub(crate) const DEFAULT_DISCORD_INVITE_URL: &str = "https://discord.gg/ENKbGUjZuT";

const BIT_CONNECTED_APPS: u8 = 1 << 0;
const BIT_ACCOUNT_SYNC: u8 = 1 << 1;
const BIT_MAIL_FORWARDING: u8 = 1 << 2;
const BIT_PROXY: u8 = 1 << 3;
const BIT_BACKUP_BACKUP: u8 = 1 << 4;
const BIT_SERVER_CONFIGURED: u8 = 1 << 5;

/// Lock-free storage for [`FeatureFlags`] on [`crate::Shared`] so hot paths like `Routed::send`
/// read the active flags without taking any lock.
#[derive(Default)]
pub(crate) struct FeatureFlagsCell(AtomicU8);

impl FeatureFlagsCell {
    fn from_bits(bits: u8) -> FeatureFlags {
        FeatureFlags {
            server_configured: bits & BIT_SERVER_CONFIGURED != 0,
            connected_apps: bits & BIT_CONNECTED_APPS != 0,
            account_sync: bits & BIT_ACCOUNT_SYNC != 0,
            mail_forwarding: bits & BIT_MAIL_FORWARDING != 0,
            proxy: bits & BIT_PROXY != 0,
            backup_backup: bits & BIT_BACKUP_BACKUP != 0,
        }
    }

    pub(crate) fn load(&self) -> FeatureFlags {
        Self::from_bits(self.0.load(Ordering::Acquire))
    }

    pub(crate) fn store(&self, flags: FeatureFlags) -> FeatureFlags {
        let mut bits = 0u8;
        if flags.server_configured {
            bits |= BIT_SERVER_CONFIGURED;
        }
        if flags.connected_apps {
            bits |= BIT_CONNECTED_APPS;
        }
        if flags.account_sync {
            bits |= BIT_ACCOUNT_SYNC;
        }
        if flags.mail_forwarding {
            bits |= BIT_MAIL_FORWARDING;
        }
        if flags.proxy {
            bits |= BIT_PROXY;
        }
        if flags.backup_backup {
            bits |= BIT_BACKUP_BACKUP;
        }
        Self::from_bits(self.0.swap(bits, Ordering::AcqRel))
    }
}

/// Legacy `verified` entry written by early 3.2.6 builds (`3002600`..`3002604`) before
/// `flags_server` / `allowed_regno` / `global_allowed` existed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct LegacyVerifiedAccess {
    server: String,
    regno: String,
    #[serde(default)]
    proved: bool,
}

/// On-disk JSON shape of `access.json`. Preserves backward compatibility with every shipped shape
/// (`invite_exempt` / `verified` from early 3.2.6 and `allowed` without `global_allowed` from
/// mid-3.2.6) so app updates never invalidate cached admission and lock students out offline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct StoredAccess {
    /// Last live Discord invite URL pushed by Convex `access:check`. Preserved across sign-out
    /// and restarts so About and invite-required screens work offline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    discord_url: Option<String>,
    /// True once Convex `access:check` has answered at least once (distinguishes "never synced"
    /// from an admin explicitly clearing the link to `None`).
    #[serde(default)]
    discord_url_synced: bool,
    /// Normalized server URL whose `feature_flags` and `allowed_regno` are cached below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flags_server: Option<String>,
    /// Last live `flags` map pushed by Convex `access:check`, cached for offline launches.
    #[serde(default)]
    feature_flags: BTreeMap<String, bool>,
    /// Upper-cased registration number for which `global_allowed`, `allowed`, and `invite_message`
    /// were confirmed on `flags_server` (from Convex `access:check({ regno })`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    allowed_regno: Option<String>,
    /// Last confirmed global-gate admission (`!inviteOnly || allowed`) for `allowed_regno`.
    /// `None` on pre-3002608 files written before this field existed, where `allowed: true`
    /// implies global admission.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    global_allowed: Option<bool>,
    /// Last confirmed server-feature access (`serverAllowed`) for `allowed_regno`.
    #[serde(default)]
    allowed: bool,
    /// Last custom invite-only message pushed by Convex `access:check` when gated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invite_message: Option<String>,
    /// Legacy pre-3002605 exemption flag; honored as cached offline admission until the server
    /// pushes an explicit verdict for this student.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    invite_exempt: bool,
    /// Legacy pre-3002605 verified admission; honored for matching `(server, regno)` until the
    /// server pushes an explicit verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    verified: Option<LegacyVerifiedAccess>,
}

/// A Discord invite the shell may offer: https on a Discord host, bounded,
/// not payment-like. The host is checked exactly (no userinfo, port or
/// percent-escapes in the authority): a compromised or misconfigured server
/// must not be able to put an arbitrary https page — a lookalike login or a
/// payment page under an innocent path — behind the "Discord" label.
fn usable_discord_url(url: &str) -> bool {
    if url.len() > 2048
        || !url
            .get(..8)
            .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
        || url.chars().any(|c| c.is_control() || c.is_whitespace())
        || crate::erp_recent::is_payment_like_url(url)
    {
        return false;
    }
    // The guard above proved the first 8 bytes are `https://` (ASCII), so
    // byte 8 is a char boundary; `get` keeps that proof local instead of
    // slicing on it.
    let Some(rest) = url.get(8..) else {
        return false;
    };
    let authority = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ["discord.gg", "discord.com", "discordapp.com"].contains(&authority.as_str()) {
        return true;
    }
    // `www.discord.com` and friends, still Discord-owned: plain DNS labels
    // only, so no userinfo (`@`), port (`:`) or escapes (`%`) can sneak in.
    authority.strip_suffix(".discord.com").is_some_and(|sub| {
        !sub.is_empty()
            && sub
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
            && !sub.starts_with(['-', '.'])
            && !sub.ends_with(['-', '.'])
            && !sub.contains("..")
    })
}

fn same_server(a: &str, b: &str) -> bool {
    auth::normalize_server(a).eq_ignore_ascii_case(&auth::normalize_server(b))
}

impl StoredAccess {
    fn effective_discord_url(&self) -> Option<String> {
        if let Some(url) = &self.discord_url {
            // A payment link cached before this guard (or pushed by a
            // compromised server) is never offered: payment is
            // permanently out, whatever name the link arrived under.
            // Nor is a non-https link: a server-pushed `intent:`/`file:`
            // URL must not reach the shell's opener as the Discord invite.
            (usable_discord_url(url)).then(|| url.clone())
        } else if !self.discord_url_synced {
            Some(DEFAULT_DISCORD_INVITE_URL.to_owned())
        } else {
            None
        }
    }

    fn matches_server_and_regno(&self, server: &str, regno: &str) -> bool {
        self.flags_server
            .as_deref()
            .is_some_and(|saved| same_server(saved, server))
            && self
                .allowed_regno
                .as_deref()
                .is_some_and(|saved| saved.eq_ignore_ascii_case(regno))
    }

    fn is_globally_admitted(&self, server: &str, regno: &str) -> bool {
        if self.matches_server_and_regno(server, regno) {
            return self.allowed
                || self.global_allowed.unwrap_or_else(|| {
                    !self.feature_flags.is_empty()
                        && !self
                            .feature_flags
                            .get("invite_only")
                            .copied()
                            .unwrap_or(false)
                });
        }
        if self
            .verified
            .as_ref()
            .is_some_and(|v| same_server(&v.server, server) && v.regno.eq_ignore_ascii_case(regno))
        {
            return true;
        }
        // `invite_exempt` carries no server of its own. Honor it only while
        // no other server has claimed this file (`flags_server` unset on a
        // pure legacy file, or naming this server): after a server change
        // it must not admit the student past the new server's gate offline.
        self.invite_exempt
            && self
                .flags_server
                .as_deref()
                .is_none_or(|saved| same_server(saved, server))
    }

    /// `alt` is the same student's login username: verdicts cached under it
    /// by shipped builds before `registration_number` was resolved are
    /// honored for admission (`run_access_gate`), so their flags and message
    /// must be too — otherwise an invited student was admitted offline with
    /// every server feature off until the server answered again.
    fn effective_state(
        &self,
        server: Option<&str>,
        regno: Option<&str>,
        alt: Option<&str>,
    ) -> (FeatureFlags, Option<String>) {
        let Some(server) = server else {
            return (FeatureFlags::default(), None);
        };
        let server_matches = self
            .flags_server
            .as_deref()
            .is_some_and(|saved| same_server(saved, server));
        if !server_matches {
            return (FeatureFlags::server_only(), None);
        }
        // The cached message was confirmed for `allowed_regno` (see its
        // field doc): never show it to a different student, or before a
        // student is known, just because it is still in the file.
        if regno.is_none() && alt.is_none() {
            return (FeatureFlags::server_only(), None);
        }
        if [regno, alt]
            .into_iter()
            .flatten()
            .any(|id| self.matches_server_and_regno(server, id))
        {
            let flags = FeatureFlags::resolve(true, self.allowed, &self.feature_flags);
            let message = (!self.allowed)
                .then(|| self.invite_message.clone())
                .flatten();
            (flags, message)
        } else {
            (FeatureFlags::server_only(), None)
        }
    }
}

fn deserialize_null_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

/// Wire response of Convex `access:check`.
/// `invite_only` and `allowed` are intentionally required (no `#[serde(default)]`) so an empty or
/// malformed JSON payload fails deserialization instead of decoding as `allowed: false` and
/// revoking cached access.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AccessAnswer {
    pub(crate) invite_only: bool,
    pub(crate) allowed: bool,
    #[serde(default)]
    pub(crate) message: Option<String>,
    #[serde(default)]
    pub(crate) discord_url: Option<String>,
    #[serde(default)]
    pub(crate) server_invite_only: Option<bool>,
    #[serde(default)]
    pub(crate) server_allowed: Option<bool>,
    #[serde(default)]
    pub(crate) server_message: Option<String>,
    #[serde(default, deserialize_with = "deserialize_null_default")]
    pub(crate) flags: BTreeMap<String, bool>,
}

struct ActiveWatch {
    backend: Arc<dyn Backend>,
    id: u64,
}

/// Subsystem state on [`crate::Shared::access`] (Level 5 — never nested with `Shared::backend` or
/// `Core::phase`, and never held across `.await` or callbacks).
#[derive(Default)]
pub(crate) struct State {
    /// Monotonic generation bumped on every student change, sign-out, retry, or server change.
    generation: u64,
    /// Signed-in username this generation is tracking (None when signed out).
    student: Option<String>,
    /// Upper-cased registration number passed to `access:check({ regno })`, or `None` for demo /
    /// flag-only sync.
    regno: Option<String>,
    /// Whether the student has been admitted past the global `invite_only` gate for `generation`.
    admitted: bool,
    /// Whether we want the live watch subscribed while `app_shown` is true.
    want_watch: bool,
    /// Active subscription on `access:check`, if currently subscribed.
    watch: Option<ActiveWatch>,
    /// Generation whose live watch has already applied an answer. The
    /// one-shot fetch spawned beside the watch is only a fallback for when
    /// the watch never answers: its snapshot may predate a live update
    /// (invite granted or revoked in between), and applying it afterwards
    /// overwrote the live verdict with the stale one — with no further
    /// watch push coming to correct it.
    watch_applied_generation: Option<u64>,
}

impl State {
    fn take_watch(&mut self) -> Option<ActiveWatch> {
        self.watch.take()
    }
}

fn unwatch(active: Option<ActiveWatch>) {
    if let Some(active) = active {
        active.backend.unwatch(active.id);
    }
}

fn watch_args(regno: Option<&str>) -> Value {
    match regno {
        Some(regno) => json!({ "regno": regno }),
        None => json!({}),
    }
}

/// Demo check for identities that may arrive padded (saved account, sign-in
/// argument): trim before comparing, any case. Local to this module until
/// `demo::is_username` itself trims; never log the identity being checked.
fn is_demo_identity(identity: &str) -> bool {
    identity.trim().eq_ignore_ascii_case(demo::USERNAME)
}

fn saved_session_regno_of(core: &Core, username: &str) -> Option<String> {
    core.read::<page_client::types::PersistedErpSession>(crate::SESSION)
        .filter(|saved| saved.username.eq_ignore_ascii_case(username))
        .and_then(|saved| saved.registration_number)
        .map(|regno| regno.trim().to_owned())
        .filter(|regno| !regno.is_empty())
}

fn saved_non_demo_regno(core: &Core) -> Option<String> {
    let (username, regno) = core.saved_account_identity()?;
    if is_demo_identity(&username) {
        return None;
    }
    let resolved = regno
        .filter(|r| !r.trim().is_empty())
        .or_else(|| saved_session_regno_of(core, &username))
        .unwrap_or(username);
    let trimmed = resolved.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_ascii_uppercase())
}

fn gate_failure(error: EdgeError, flow: &str) -> (InviteFailureKind, String) {
    let core_err = CoreError::from(error);
    let problem = Problem::of(&core_err, flow, true);
    let kind = match problem.kind {
        ProblemKind::Offline => InviteFailureKind::Offline,
        ProblemKind::SignInNeeded => InviteFailureKind::SignInAgain,
        _ => InviteFailureKind::Retry,
    };
    (kind, problem.message)
}

/// Loads cached Discord link, invite message, and feature flags from `access.json` on `Core::open`
/// and publishes them to [`crate::Shared`] and `ShellHub`.
pub(crate) fn init(core: &Core) {
    let server = core.configured_server();
    let regno = saved_non_demo_regno(core);
    let username = core
        .saved_account_identity()
        .map(|(username, _)| username)
        .filter(|username| !is_demo_identity(username));
    let (initial_discord_url, initial_features, initial_invite_message) = {
        let _guard = core
            .shared
            .locks
            .access
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let stored = core
            .read_access_cached()
            .map(Arc::unwrap_or_clone)
            .unwrap_or_default();
        let (features, invite_message) =
            stored.effective_state(server.as_deref(), regno.as_deref(), username.as_deref());
        (stored.effective_discord_url(), features, invite_message)
    };
    core.shared.features.store(initial_features);
    core.shared
        .events
        .shell
        .set_discord_url(initial_discord_url);
    core.shared
        .events
        .shell
        .set_invite_message(initial_invite_message);
    core.shared.events.shell.set_features(initial_features);
}

/// Resets per-student feature flags in memory on sign-out / account switch, clears unscoped
/// legacy `invite_exempt` / `verified` entries so another student cannot inherit them, and
/// preserves server-wide cached `discord_url` and regno-scoped cache in `access.json`.
pub(crate) fn forget(core: &Core) {
    {
        let _guard = core
            .shared
            .locks
            .access
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = core.read_access_cached()
            && (cached.invite_exempt || cached.verified.is_some())
        {
            let mut next = (*cached).clone();
            next.invite_exempt = false;
            next.verified = None;
            core.write_plain(FILE, &next);
        }
    }
    let next = if core.configured_server().is_some() {
        FeatureFlags::server_only()
    } else {
        FeatureFlags::default()
    };
    core.shared.events.shell.set_invite_message(None);
    core.apply_feature_flags(next);
}

impl Core {
    /// Reads `access.json` through [`crate::store::decoded::Decoded`] (Level 6 leaf lock; safe
    /// under Level 3 `locks.access`).
    fn read_access_cached(&self) -> Option<Arc<StoredAccess>> {
        self.shared
            .decoded
            .read_arc(&*self.shared.fs, &self.at(FILE), |bytes| {
                serde_json::from_slice::<StoredAccess>(bytes)
                    .inspect_err(|error| warn!(file = FILE, %error, "unreadable"))
                    .ok()
            })
    }

    #[cfg(test)]
    fn read_access(&self) -> StoredAccess {
        let _guard = self
            .shared
            .locks
            .access
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        self.read_access_cached()
            .map(Arc::unwrap_or_clone)
            .unwrap_or_default()
    }

    /// Saves `discord_url`, global & server invite access for `regno`, and `flags` for `server` to
    /// `access.json`, pushes them to `ShellHub`, and enforces the global `invite_only` gate.
    fn apply_access_answer(
        self: &Arc<Self>,
        generation: u64,
        server: &str,
        regno: Option<&str>,
        answer: AccessAnswer,
        from_watch: bool,
    ) {
        {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation {
                return;
            }
            if from_watch {
                state.watch_applied_generation = Some(generation);
            } else if state.watch_applied_generation == Some(generation) {
                // The live watch already applied a (newer) answer for this
                // generation; this one-shot snapshot must not overwrite it.
                return;
            }
        }
        let normalized_server = auth::normalize_server(server);
        let next_discord = answer.discord_url.and_then(|raw| {
            let trimmed = raw.trim();
            // Never cache or offer a payment link as the Discord invite:
            // payment is permanently out, server-supplied links included.
            usable_discord_url(trimmed).then(|| trimmed.to_owned())
        });
        let global_allowed = regno.is_none() || !answer.invite_only || answer.allowed;
        // An explicit server gate with no server verdict is not an invite:
        // `allowed` there is only global admission (true for everyone when
        // the global gate is off), so falling back to it granted every
        // server feature to uninvited students. The fallback stays for
        // older servers that send neither server field.
        let server_allowed = global_allowed
            && answer
                .server_allowed
                .unwrap_or_else(|| answer.allowed && answer.server_invite_only != Some(true));
        // Bounded: server text is shown and stored verbatim otherwise.
        let bounded = |raw: String| {
            let trimmed = raw.trim();
            (!trimmed.is_empty()).then(|| trimmed.chars().take(500).collect::<String>())
        };
        let global_message = answer.message.and_then(bounded);
        let server_message = answer
            .server_message
            .and_then(bounded)
            .or_else(|| global_message.clone());
        let next_features = match regno {
            Some(_) => FeatureFlags::resolve(true, server_allowed, &answer.flags),
            None => FeatureFlags::server_only(),
        };
        // Only a real student who is actually gated sees the invite
        // message: a demo / flag-only sync (no regno) neither shows it
        // nor (below) overwrites the real student's cached copy.
        let shown_message = match regno {
            Some(_) if !server_allowed => server_message.clone(),
            _ => None,
        };
        {
            let _guard = self
                .shared
                .locks
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Rechecked under the file lock (Level 3 -> Level 5): the check
            // at entry left a window where a sign-out/switch/server change
            // bumped the generation and this stale answer still wrote
            // `access.json` and applied the old student's flags after
            // `forget` had reset them.
            if !self.is_access_generation(generation) {
                return;
            }
            let cached = self.read_access_cached();
            let mut next_stored = cached.as_ref().map(|s| (**s).clone()).unwrap_or_default();
            let server_changed = next_stored
                .flags_server
                .as_deref()
                .is_some_and(|saved| !same_server(saved, &normalized_server));
            next_stored.discord_url = next_discord.clone();
            next_stored.discord_url_synced = true;
            next_stored.flags_server = Some(normalized_server);
            // Bounded: only short flag names are ever read back
            // (`invite_only`, the server-features flag); a compromised
            // server must not bloat `access.json` with a huge map.
            // Known keys first: taking the first 64 alphabetically let
            // a flood of junk flags evict `invite_only` /
            // `server_features`, and the offline cache then resolved
            // as if the gate were off.
            let mut flags: Vec<(String, bool)> = answer
                .flags
                .into_iter()
                .filter(|(name, _)| name.len() <= 64)
                .collect();
            flags.sort_by_key(|(name, _)| {
                !matches!(name.as_str(), "invite_only" | "server_features")
            });
            next_stored.feature_flags = flags.into_iter().take(64).collect();
            next_stored.invite_message = match regno {
                Some(_) => shown_message.clone(),
                None if server_changed => None,
                None => next_stored.invite_message.clone(),
            };
            if let Some(regno) = regno {
                next_stored.allowed_regno = Some(regno.to_ascii_uppercase());
                next_stored.global_allowed = Some(global_allowed);
                next_stored.allowed = server_allowed;
                // Server answered authoritatively for this student; clear legacy fields so a
                // genuine server revocation is never masked by pre-3002605 cache entries.
                next_stored.invite_exempt = false;
                next_stored.verified = None;
            } else if server_changed {
                next_stored.allowed_regno = None;
                next_stored.global_allowed = None;
                next_stored.allowed = false;
                next_stored.verified = None;
                // The legacy exemption belonged to the old server; a
                // flag-only sync from the new one must not carry it over
                // (the read side also refuses it for another server).
                next_stored.invite_exempt = false;
            }
            let unchanged = cached
                .as_ref()
                .is_some_and(|stored| **stored == next_stored);
            if !unchanged {
                self.write_plain(FILE, &next_stored);
            }
        }
        if !self.is_access_generation(generation) {
            return;
        }
        self.shared
            .events
            .shell
            .set_discord_url(next_discord.clone());
        self.shared.events.shell.set_invite_message(shown_message);
        self.apply_feature_flags(next_features);

        let Some(regno) = regno else {
            return;
        };

        if !global_allowed {
            let still_current = {
                let mut state = self
                    .shared
                    .access
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                if state.generation != generation {
                    false
                } else {
                    state.admitted = false;
                    true
                }
            };
            if still_current {
                self.stop_live_watches();
                self.step_phase(SessionEvent::AccessGate {
                    status: InviteStatus::NotInvited {
                        regno: regno.to_owned(),
                        message: global_message,
                        discord_url: next_discord,
                    },
                });
            }
            return;
        }

        let should_admit = {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation || state.admitted {
                false
            } else {
                state.admitted = true;
                true
            }
        };
        if should_admit {
            info!(server_allowed, "access gate passed: admitting account");
            self.admit_account(next_features.any_server());
        }
    }

    /// Updates in-memory and shell feature flags, refreshing dependent subsystems on transitions.
    pub(crate) fn apply_feature_flags(&self, next: FeatureFlags) {
        let prev = self.shared.features.store(next);
        self.shared.events.shell.set_features(next);
        if prev == next {
            return;
        }
        info!(
            server_configured = next.server_configured,
            connected_apps = next.connected_apps,
            account_sync = next.account_sync,
            mail_forwarding = next.mail_forwarding,
            proxy = next.proxy,
            backup_backup = next.backup_backup,
            "feature flags updated"
        );
        if prev.backup_backup != next.backup_backup {
            self.push_backup_loaded(false);
            if next.backup_backup {
                self.schedule_backup_warm();
            }
        }
        if (prev.connected_apps || prev.account_sync) && !next.connected_apps && !next.account_sync
        {
            self.stop_live_watches();
        }
        if !prev.any_server() && next.any_server() {
            self.shared.identity_may_have_changed();
        }
        if prev.mail_forwarding != next.mail_forwarding {
            self.platform_cleanup(PlatformCleanup::MailSourcesChanged);
        }
    }

    /// Stops any live `access:check` subscription and invalidates in-flight flag syncs.
    pub(crate) fn stop_access_watch(&self) {
        let old = {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            state.generation = state.generation.saturating_add(1);
            state.student = None;
            state.regno = None;
            state.admitted = false;
            state.want_watch = false;
            state.take_watch()
        };
        unwatch(old);
    }

    /// Pauses the live `access:check` watch when the app leaves the screen and resumes it on
    /// foreground.
    pub(crate) fn on_access_app_shown(&self, on_screen: bool) {
        if !on_screen {
            let old = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take_watch();
            unwatch(old);
            return;
        }
        let target = {
            let state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            (state.want_watch && state.watch.is_none())
                .then(|| (state.generation, state.regno.clone()))
        };
        if let Some((generation, regno)) = target
            && let Some(core) = self.me.get().and_then(Weak::upgrade)
        {
            core.subscribe_access_watch(generation, regno);
        }
    }

    /// Refreshes the `access:check` subscription if ERP reveals a registration number different
    /// from the student's login username.
    pub(crate) fn on_access_regno_updated(&self, regno: &str) {
        let normalized = regno.trim().to_ascii_uppercase();
        if normalized.is_empty() || normalized.eq_ignore_ascii_case(demo::USERNAME) {
            return;
        }
        let student = {
            let state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if !state.want_watch || state.regno.as_deref() == Some(normalized.as_str()) {
                return;
            }
            state
                .student
                .clone()
                .map(|student| (student, state.generation))
        };
        if let Some((student, generation)) = student
            && let Some(core) = self.me.get().and_then(Weak::upgrade)
        {
            core.spawn_access_gate(student, generation, "access.regno");
        }
    }

    /// Spawns [`Self::run_access_gate`] for `student` as of `generation`.
    /// The guard is checked when the task runs, not when it is queued:
    /// `run_access_gate` captures the generation at its own start, so a
    /// task queued before a sign-out / account switch / newer gate run
    /// would otherwise re-run the gate for the old student afterwards
    /// and overwrite the new student's state, watch and flags.
    fn spawn_access_gate(self: &Arc<Self>, student: String, generation: u64, flow: &'static str) {
        let flow = mint_flow_id(flow);
        let task_core = self.clone();
        self.schedule
            .runtime
            .spawn(&flow.clone(), async move {
                let current = {
                    let state = task_core
                        .shared
                        .access
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    state.generation == generation
                        && state
                            .student
                            .as_deref()
                            .is_some_and(|current| current.eq_ignore_ascii_case(&student))
                };
                if current {
                    task_core.run_access_gate(student).await;
                }
            })
            .detach();
    }

    /// User or developer changed the server URL: drops the old `access:check` subscription,
    /// switches active flags to the new server's cache (or off when unset/unsynced), and re-syncs
    /// against the new server if a student is signed in.
    pub(crate) fn on_access_server_changed(&self) {
        let (student, regno, generation) = {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let old = state.take_watch();
            let student = state.student.clone();
            let regno = state.regno.clone();
            state.generation = state.generation.saturating_add(1);
            state.admitted = false;
            state.want_watch = false;
            let generation = state.generation;
            drop(state);
            unwatch(old);
            (student, regno, generation)
        };
        let server = self.configured_server();
        let (cached_flags, cached_message) = {
            let _guard = self
                .shared
                .locks
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let username = student.as_deref().filter(|name| !is_demo_identity(name));
            self.read_access_cached()
                .map(|stored| stored.effective_state(server.as_deref(), regno.as_deref(), username))
                .unwrap_or_else(|| {
                    (
                        if server.is_some() {
                            FeatureFlags::server_only()
                        } else {
                            FeatureFlags::default()
                        },
                        None,
                    )
                })
        };
        self.shared.events.shell.set_invite_message(cached_message);
        self.apply_feature_flags(cached_flags);
        if let Some(student) = student
            && let Some(core) = self.me.get().and_then(Weak::upgrade)
        {
            core.spawn_access_gate(student, generation, "access.server_changed");
        }
    }

    /// Entry point from [`Core::on_account`] once a student is signed in: enforces the global
    /// `invite_only` gate when enabled on Convex (with offline admission cache for returning
    /// students), and watches `access:check({ regno })` for live global + server-feature access
    /// and Discord link updates.
    pub(crate) async fn run_access_gate(self: Arc<Self>, student: String) {
        if !self.has_convex_backend() {
            self.stop_access_watch();
            self.admit_account(false);
            return;
        }
        let server = self.forwarding_server();
        let is_demo = is_demo_identity(&student);
        // Capture generation before any `.await` so a concurrent sign-out, account switch, or
        // newer gate run cancels this call instead of writing stale `admitted` state afterwards.
        let start_gen = self
            .shared
            .access
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .generation;
        let regno = if is_demo {
            None
        } else {
            // Prefer disk metadata (`account.json` / `session.json`) first so startup neither
            // blocks behind an in-flight ERP login nor falls back to a ERP username when the
            // Keystore is temporarily locked (`Signed::Locked`).
            let from_disk = self
                .saved_regno_of(&student)
                .filter(|r| !r.trim().is_empty())
                .or_else(|| saved_session_regno_of(&self, &student));
            let resolved = match from_disk {
                Some(r) => r,
                None => self
                    .signed_in_regno()
                    .await
                    .unwrap_or_else(|| student.clone()),
            };
            let trimmed = resolved.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_ascii_uppercase())
        };
        let (cached_flags, cached_message, cached_global) = {
            let _guard = self
                .shared
                .locks
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            let file_exists = self.shared.fs.exists(&self.at(FILE));
            let stored = self
                .read_access_cached()
                .map(Arc::unwrap_or_clone)
                .unwrap_or_default();
            let username = (!is_demo).then_some(student.as_str());
            let (flags, msg) = stored.effective_state(Some(&server), regno.as_deref(), username);
            // Upgrades from <=3.2.5 have no `access.json` yet but already hold `semester.json`
            // (gated students never reach the semester picker, and sign-out / switch deletes it).
            // Admit them provisionally in memory so an offline first launch never locks them out.
            let legacy_pre_access_upgrade =
                !file_exists && self.shared.fs.exists(&self.at(crate::SELECTED));
            let cached_for_regno = regno
                .as_deref()
                .is_some_and(|r| stored.matches_server_and_regno(&server, r));
            let global = is_demo
                || legacy_pre_access_upgrade
                || regno.as_deref().is_some_and(|r| {
                    if cached_for_regno {
                        stored.is_globally_admitted(&server, r)
                    } else {
                        // Also accept a verdict cached under the ERP username on shipped builds
                        // before `registration_number` was resolved.
                        stored.is_globally_admitted(&server, r)
                            || stored.is_globally_admitted(&server, &student)
                    }
                });
            (flags, msg, global)
        };

        let (generation, keep_admitted, effective_admitted) = {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.generation != start_gen {
                return;
            }
            let old = state.take_watch();
            // Keep an already-admitted student in the app when re-checking for the same account
            // (e.g. ERP reveals a different regno mid-session) so a transient failure never kicks
            // them back to InviteGate; an explicit server revocation still gates them immediately.
            let keep_admitted = state.admitted
                && state
                    .student
                    .as_deref()
                    .is_some_and(|prev| prev.eq_ignore_ascii_case(&student));
            let admitted = cached_global || keep_admitted;
            state.generation = state.generation.saturating_add(1);
            let generation = state.generation;
            state.student = Some(student);
            state.regno = regno.clone();
            state.admitted = admitted;
            state.want_watch = true;
            drop(state);
            unwatch(old);
            (generation, keep_admitted, admitted)
        };

        if !keep_admitted {
            self.shared.events.shell.set_invite_message(cached_message);
            self.apply_feature_flags(cached_flags);
        }

        if effective_admitted {
            let run_proof = if keep_admitted {
                self.feature_flags().any_server()
            } else {
                cached_flags.any_server()
            };
            self.admit_account(run_proof);
        } else {
            self.step_phase(SessionEvent::AccessGate {
                status: InviteStatus::Checking,
            });
        }
        self.subscribe_access_watch(generation, regno.clone());

        let core = self.clone();
        let flow = mint_flow_id("access.check");
        self.schedule
            .runtime
            .spawn(&flow.clone(), async move {
                core.fetch_flags_once(flow, generation, server, regno).await;
            })
            .detach();
    }

    async fn fetch_flags_once(
        self: Arc<Self>,
        flow: String,
        generation: u64,
        server: String,
        regno: Option<String>,
    ) {
        let raw = match self
            .public_call(
                &flow,
                Kind::Query,
                "access:check",
                watch_args(regno.as_deref()),
            )
            .await
        {
            Ok(raw) => raw,
            Err(error) => {
                let show_failed = {
                    let state = self
                        .shared
                        .access
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    state.generation == generation && !state.admitted
                };
                if show_failed {
                    let (kind, message) = gate_failure(error, &flow);
                    self.step_phase(SessionEvent::AccessGate {
                        status: InviteStatus::Failed {
                            regno,
                            message,
                            kind,
                        },
                    });
                }
                return;
            }
        };
        if !self.is_access_generation(generation) {
            return;
        }
        match serde_json::from_value::<AccessAnswer>(raw) {
            Ok(answer) => {
                self.apply_access_answer(generation, &server, regno.as_deref(), answer, false);
            }
            Err(error) => {
                warn!(%error, "unexpected access:check payload");
                let show_failed = {
                    let state = self
                        .shared
                        .access
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    state.generation == generation && !state.admitted
                };
                if show_failed {
                    self.step_phase(SessionEvent::AccessGate {
                        status: InviteStatus::Failed {
                            regno,
                            message: "Couldn't read the server's access response.".into(),
                            kind: InviteFailureKind::Retry,
                        },
                    });
                }
            }
        }
    }

    /// Re-fetches invite status, feature flags, and Discord URL from Convex `access:check`.
    pub async fn retry_access_check(self: Arc<Self>, flow: String) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced logs the call and flag refresh is best-effort"
        )]
        let _ = traced("retry_access_check", &flow, async {
            let Some(student) = self.signed_in_user(flow.clone()) else {
                return Ok::<_, CoreError>(());
            };
            self.clone().run_access_gate(student).await;
            Ok(())
        })
        .await;
    }

    fn is_access_generation(&self, generation: u64) -> bool {
        self.shared
            .access
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .generation
            == generation
    }

    /// Subscribes to Convex `access:check` while `app_shown` is true.
    fn subscribe_access_watch(self: &Arc<Self>, generation: u64, regno: Option<String>) {
        let should_subscribe = {
            let state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation || !state.want_watch || state.watch.is_some() {
                return;
            }
            self.events.on_screen()
        };
        if !should_subscribe {
            return;
        }
        let Ok(backend) = self.backend() else {
            return;
        };
        let server = self.forwarding_server();
        let weak = Arc::downgrade(self);
        let watched_regno = regno.clone();
        let on_update = move |update: Result<Value, convex_client::CallError>| {
            let Some(core) = weak.upgrade() else { return };
            match update {
                Ok(raw) => {
                    let Ok(answer) = serde_json::from_value::<AccessAnswer>(raw) else {
                        warn!("unexpected live access:check payload");
                        return;
                    };
                    let task_core = core.clone();
                    let server = server.clone();
                    let regno = watched_regno.clone();
                    core.schedule
                        .runtime
                        .spawn("access.watch", async move {
                            task_core.apply_access_answer(
                                generation,
                                &server,
                                regno.as_deref(),
                                answer,
                                true,
                            );
                        })
                        .detach();
                }
                Err(error) => {
                    // Offline / transient socket drop: keep cached admission & flags intact.
                    info!(?error, "access live watch transient error");
                }
            }
        };
        let id = backend.watch(
            "access:check",
            watch_args(regno.as_deref()),
            Box::new(on_update),
        );
        info!(has_regno = regno.is_some(), "access live watch");
        let old = {
            let mut state = self
                .shared
                .access
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if state.generation != generation || !state.want_watch || !self.events.on_screen() {
                drop(state);
                backend.unwatch(id);
                return;
            }
            state.watch.replace(ActiveWatch {
                backend: backend.clone(),
                id,
            })
        };
        unwatch(old);
    }
}

#[cfg(test)]
mod tests;
