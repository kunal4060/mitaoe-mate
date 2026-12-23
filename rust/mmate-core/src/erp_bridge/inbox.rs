//! The clean change inbox: what a sync sweep or a per-page fetch
//! found that the cached copy did not have, one
//! [`ErpInboxChange`] each, newest first.
//!
//! [`super::sweep::diff_inbox`] produces structured
//! [`InboxChange`]s — attendance percent moves and new notices, the
//! only pages it diffs — and every store path persists them here:
//! the sweep through [`Core::record_inbox_changes`], a per-page
//! fetch or term-discovery store through
//! [`Core::record_inbox_changes_locked`] under the same cache lock
//! (and epoch check) as the envelope write it diffs. Nothing else
//! records: a legacy page write no longer diffs into the inbox
//! (the legacy `pages/changes.rs` and its `changes.json` are gone,
//! and a leftover legacy file is forgotten with the student,
//! never read).
//!
//! The store lives inside the ERP cache namespace
//! (`erp-pages/<namespace>/change-inbox.json`, reserved in
//! [`super::cache_io`]), so demo entries and a real student's are
//! structurally separate and sign-out teardown deletes the inbox
//! with the cache it describes. Signed out and in the RAM-only
//! demo preview there is no namespace, so the inbox reads empty
//! and the unseen count is 0 — the real student's count never
//! leaks into the preview. The persistent demo account is seeded
//! from its bundle ([`Core::seed_demo_inbox`]).
//!
//! Seen state is two watermarks, as before: everything at or
//! before `seen_ms` (or its kind's page-seen mark) counts as seen;
//! `notified_ms` is the background-notification watermark Kotlin
//! advances only after posting. Logs carry counts and kinds only.

use std::collections::BTreeMap;
use std::sync::PoisonError;

use serde::{Deserialize, Serialize};
use tracing::{info, warn};

use erp_proto::types::{AttendanceData, NoticesData};
use mmate_domain::erp_pages::{
    ErpInboxChange, ErpInboxChangeDetail, ErpInboxKind, ErpInboxNotificationBatch,
};

use super::cache_io::CacheNamespace;
use super::sweep::InboxChange;
use crate::{Core, traced_sync};

/// The same change again within this window is one change (a sweep
/// retry re-diffing the same stored page must not double-post it).
const DEDUPE_MS: i64 = 10 * 60 * 1000;
/// A cap on count besides the app's byte cap.
const KEEP: usize = 1000;
/// First-run background notification window when no watermark has
/// been saved yet (24 hours).
const FIRST_NOTIFY_WINDOW_MS: i64 = 86_400_000;

impl From<InboxChange> for ErpInboxChangeDetail {
    fn from(change: InboxChange) -> Self {
        match change {
            InboxChange::AttendancePercentChanged {
                course_code,
                course_name,
                old_percent,
                new_percent,
            } => Self::AttendancePercentChanged {
                course_code,
                course_name,
                old_percent,
                new_percent,
            },
            InboxChange::AttendanceSummaryPercentChanged {
                old_percent,
                new_percent,
            } => Self::AttendanceSummaryPercentChanged {
                old_percent,
                new_percent,
            },
            InboxChange::NewNotice { id, title, date } => Self::NewNotice {
                notice_id: id,
                title,
                date,
            },
        }
    }
}

/// Persisted inbox state (`change-inbox.json` in the namespace).
/// Entries this build cannot read (a newer build's detail variant)
/// drop alone, not the whole inbox with them.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
struct InboxStore {
    /// Owner stamp of the student these changes belong to
    /// (`cache_io::owner_stamp`); a store stamped for anyone else
    /// — or unstamped, from before owner stamping — reads empty
    /// for this student, so an orphaned inbox is never inherited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner: Option<String>,
    /// Newest first.
    #[serde(default, deserialize_with = "stored_changes")]
    changes: Vec<ErpInboxChange>,
    /// Changes found after this were not seen yet.
    #[serde(default)]
    seen_ms: i64,
    /// Per kind, when its page was last opened: its changes up to
    /// then count as seen.
    #[serde(default, deserialize_with = "stored_seen_kinds")]
    seen_kinds: BTreeMap<ErpInboxKind, i64>,
    /// Background notification watermark (epoch ms); `None` on
    /// first run (24 h lookback).
    #[serde(default)]
    notified_ms: Option<i64>,
}

fn stored_changes<'de, D>(d: D) -> Result<Vec<ErpInboxChange>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(items
        .into_iter()
        .filter_map(|item| serde_json::from_value(item).ok())
        .collect())
}

fn stored_seen_kinds<'de, D>(d: D) -> Result<BTreeMap<ErpInboxKind, i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let items = BTreeMap::<String, i64>::deserialize(d)?;
    Ok(items
        .into_iter()
        .filter_map(|(kind, at)| {
            serde_json::from_value(serde_json::Value::String(kind))
                .ok()
                .map(|kind| (kind, at))
        })
        .collect())
}

impl InboxStore {
    fn unseen(&self, change: &ErpInboxChange) -> bool {
        let kind = self.seen_kinds.get(&change.kind()).copied().unwrap_or(0);
        change.at_ms > self.seen_ms.max(kind)
    }

    fn unseen_count(&self) -> u32 {
        let unseen = self.changes.iter().filter(|c| self.unseen(c)).count();
        u32::try_from(unseen).unwrap_or(u32::MAX)
    }

    /// Adds `details` newest first at `at_ms`; how many were added.
    /// A detail repeating one found within [`DEDUPE_MS`], or earlier
    /// in the same batch, is skipped. The caller stamps `at_ms`
    /// strictly past every watermark (see
    /// [`Core::record_inbox_changes`]), so ids cannot collide and a
    /// same-millisecond mark-seen cannot hide a fresh change.
    fn add(&mut self, details: Vec<ErpInboxChangeDetail>, at_ms: i64) -> usize {
        let recent = |c: &ErpInboxChange| {
            (i128::from(at_ms) - i128::from(c.at_ms)).abs() < i128::from(DEDUPE_MS)
        };
        let mut fresh: Vec<ErpInboxChange> = Vec::new();
        for (n, detail) in details.into_iter().enumerate() {
            if fresh.len() >= KEEP {
                break;
            }
            let repeat = fresh
                .iter()
                .chain(self.changes.iter().filter(|c| recent(c)))
                .any(|c| c.detail == detail);
            if repeat {
                continue;
            }
            let mut id = format!("{at_ms}-{n}");
            let mut suffix = 2;
            while fresh.iter().chain(self.changes.iter()).any(|c| c.id == id) {
                id = format!("{at_ms}-{n}-{suffix}");
                suffix += 1;
            }
            fresh.push(ErpInboxChange { id, at_ms, detail });
        }
        let added = fresh.len().min(KEEP);
        fresh.append(&mut self.changes);
        fresh.truncate(KEEP);
        self.changes = fresh;
        added
    }

    /// Drops the oldest changes until the store's JSON fits
    /// `max_bytes`.
    fn trim(&mut self, max_bytes: u64) {
        let size =
            |store: &InboxStore| serde_json::to_vec(store).map_or(0, |bytes| bytes.len() as u64);
        let mut total = size(self);
        while total > max_bytes && !self.changes.is_empty() {
            // Roughly how many to drop, so a big trim isn't one
            // serialisation per change.
            let per = total / self.changes.len().max(1) as u64;
            let over = ((total - max_bytes) / per.max(1)).max(1) as usize;
            let keep = self.changes.len().saturating_sub(over);
            self.changes.truncate(keep);
            total = size(self);
        }
    }
}

fn kind_name(kind: ErpInboxKind) -> &'static str {
    match kind {
        ErpInboxKind::Attendance => "attendance",
        ErpInboxKind::Notices => "notices",
    }
}

impl Core {
    /// The recorded changes, newest first. Empty signed out and in
    /// demo preview (no namespace to read).
    pub fn changes(&self, flow: String) -> Vec<ErpInboxChange> {
        traced_sync("changes", &flow, || Ok(self.inbox_store().changes)).unwrap_or_default()
    }

    /// Changes since the last notification watermark (defaulting to
    /// 24 h on first run) whose kind is enabled in settings. Does
    /// not advance the watermark until
    /// [`Self::mark_changes_notified`] is called after Kotlin posts
    /// them.
    pub fn changes_to_notify(&self, flow: String) -> ErpInboxNotificationBatch {
        traced_sync("changes_to_notify", &flow, || {
            let now_ms = self.schedule.runtime.clock().now_ms();
            let store = self.inbox_store();
            // A change stamped past the seen/notified bound (a
            // same-millisecond mark-seen, a clock set back) is unseen
            // in the inbox now, so it must notify now too; the
            // watermark below (the batch's newest `at_ms`) stops it
            // notifying twice.
            let since = store
                .notified_ms
                .unwrap_or_else(|| now_ms.saturating_sub(FIRST_NOTIFY_WINDOW_MS));
            let notify_off = self.settings().notify_off;
            let mut batch = ErpInboxNotificationBatch {
                changes: store
                    .changes
                    .iter()
                    .filter(|change| change.at_ms > since && !notify_off.contains(&change.kind()))
                    .cloned()
                    .collect(),
                watermark_ms: since,
            };
            // Advance only past what this batch actually carries: a
            // change recorded while Kotlin posts (at or before
            // `now_ms`), or a muted one newer than the batch, must
            // not be skipped by the watermark. An empty batch
            // advances nothing.
            batch.watermark_ms = batch
                .changes
                .iter()
                .map(|change| change.at_ms)
                .max()
                .unwrap_or_else(|| {
                    store
                        .notified_ms
                        .unwrap_or_else(|| now_ms.saturating_sub(FIRST_NOTIFY_WINDOW_MS))
                });
            Ok(batch)
        })
        .unwrap_or_else(|_| ErpInboxNotificationBatch {
            changes: Vec::new(),
            // Not `now`: marking this posted must not skip
            // un-notified changes.
            watermark_ms: self
                .schedule
                .runtime
                .clock()
                .now_ms()
                .saturating_sub(FIRST_NOTIFY_WINDOW_MS),
        })
    }

    /// Advances the persisted notification watermark once Kotlin
    /// has posted the batch.
    pub fn mark_changes_notified(&self, flow: String, at_ms: i64) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("mark_changes_notified", &flow, || {
            self.update_inbox(|store| {
                store.notified_ms = Some(store.notified_ms.map_or(at_ms, |prev| prev.max(at_ms)));
            });
            Ok(())
        });
    }

    /// How many changes came after the inbox (or their page) was
    /// last seen.
    pub fn unseen_changes(&self, flow: String) -> u32 {
        traced_sync("unseen_changes", &flow, || {
            Ok(self.inbox_store().unseen_count())
        })
        .unwrap_or(0)
    }

    /// The ids of the changes [`Self::unseen_changes`] counts.
    pub fn unseen_change_ids(&self, flow: String) -> Vec<String> {
        traced_sync("unseen_change_ids", &flow, || {
            let store = self.inbox_store();
            Ok(store
                .changes
                .iter()
                .filter(|c| store.unseen(c))
                .map(|c| c.id.clone())
                .collect())
        })
        .unwrap_or_default()
    }

    /// Every change so far counts as seen.
    pub fn mark_changes_seen(&self, flow: String) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("mark_changes_seen", &flow, || {
            self.update_inbox(|store| {
                // Max, not first: a restored/skewed store need not
                // be newest-first.
                if let Some(newest) = store.changes.iter().map(|change| change.at_ms).max() {
                    store.seen_ms = store.seen_ms.max(newest);
                }
            });
            Ok(())
        });
    }

    /// The student opened the page that shows `kind`: its changes
    /// so far count as seen.
    pub fn mark_page_seen(&self, flow: String, kind: ErpInboxKind) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("mark_page_seen", &flow, || {
            self.update_inbox(|store| {
                if let Some(at) = store
                    .changes
                    .iter()
                    .filter(|c| c.kind() == kind)
                    .map(|c| c.at_ms)
                    .max()
                {
                    let seen = store.seen_kinds.entry(kind).or_default();
                    *seen = (*seen).max(at);
                }
            });
            Ok(())
        });
    }

    /// Empties the inbox. The watermarks stay, so clearing never
    /// re-notifies what was already posted.
    pub fn clear_changes(&self, flow: String) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "traced_sync already logs the error"
        )]
        let _ = traced_sync("clear_changes", &flow, || {
            self.update_inbox(|store| store.changes.clear());
            info!("changes cleared");
            Ok(())
        });
    }

    /// Persists inbox changes in `namespace`, stamped
    /// strictly after everything already recorded or marked
    /// seen/notified — even within one millisecond (parallel sync
    /// lanes) or after the clock moves back: ids are `<at_ms>-<n>`
    /// and unseen/notify compare with `>`, so an equal timestamp
    /// would collide ids and hide the change from both. Returns
    /// how many were added; an identity-gate refusal adds none.
    pub(crate) fn record_inbox_changes(
        &self,
        namespace: CacheNamespace,
        changes: Vec<InboxChange>,
    ) -> usize {
        if changes.is_empty() {
            return 0;
        }
        let mut added = 0;
        self.update_inbox_in(Some(namespace), |store| {
            added = self.add_inbox_changes(store, changes);
        });
        added
    }

    /// [`Self::record_inbox_changes`] for a caller already holding
    /// the `erp_cache` lock with the identity gate and epoch check
    /// passed — the per-page fetch / term-discovery store, which
    /// diffs and records inside the same lock as the envelope write
    /// so a sign-out or student switch cannot interleave between
    /// storing the new payload and filing its changes (or file one
    /// student's changes under the next). Returns how many were
    /// added and the unseen count to push to the shell once the
    /// caller drops the lock ([`Self::push_inbox_unseen`]).
    pub(crate) fn record_inbox_changes_locked(
        &self,
        namespace: CacheNamespace,
        changes: Vec<InboxChange>,
    ) -> (usize, u32) {
        let mut added = 0;
        let unseen = self.update_inbox_locked(namespace, |store| {
            added = self.add_inbox_changes(store, changes);
        });
        (added, unseen)
    }

    /// Pushes an unseen count computed under the `erp_cache` lock
    /// (see [`Self::record_inbox_changes_locked`]) to the shell.
    pub(crate) fn push_inbox_unseen(&self, unseen: u32) {
        self.events
            .shell
            .update(|view| view.unseen_changes = unseen);
    }

    /// Adds `changes` to `store`, stamped strictly after everything
    /// already recorded or marked seen/notified (see
    /// [`Self::record_inbox_changes`]); how many were added.
    fn add_inbox_changes(&self, store: &mut InboxStore, changes: Vec<InboxChange>) -> usize {
        let details: Vec<ErpInboxChangeDetail> = changes
            .into_iter()
            .map(ErpInboxChangeDetail::from)
            .collect();
        let mut at_ms = self.shared.runtime.clock().now_ms();
        for bound in [
            store.changes.iter().map(|change| change.at_ms).max(),
            Some(store.seen_ms),
            store.notified_ms,
            store.seen_kinds.values().copied().max(),
        ]
        .into_iter()
        .flatten()
        {
            if at_ms <= bound {
                at_ms = bound.saturating_add(1);
            }
        }
        let added = store.add(details, at_ms);
        let mut kinds: BTreeMap<&str, usize> = BTreeMap::new();
        for change in store.changes.iter().take(added) {
            *kinds.entry(kind_name(change.kind())).or_default() += 1;
        }
        for (kind, n) in kinds {
            info!(kind, n, "changes recorded");
        }
        added
    }

    /// Seeds the persistent demo account's inbox from its bundle:
    /// the bundle's notices as new, and its printed summary percent
    /// as an attendance change from unprinted — nothing invented
    /// beyond what the bundle itself carries. Only into an empty
    /// inbox, so a demo re-entry keeps the student's seen/clear
    /// state; sign-out teardown deletes the namespace, so the next
    /// demo sign-in seeds fresh. The seeded entries are already
    /// past the notification watermark: sample data must not post
    /// notifications, but the badge still shows them as new.
    pub(crate) fn seed_demo_inbox(
        &self,
        notices: Option<&NoticesData>,
        attendance: Option<&AttendanceData>,
    ) {
        let mut details: Vec<ErpInboxChangeDetail> = Vec::new();
        if let Some(notices) = notices {
            for notice in &notices.notices {
                let title = notice.title.trim();
                if !title.is_empty() {
                    details.push(ErpInboxChangeDetail::NewNotice {
                        notice_id: notice.id.clone(),
                        title: title.to_string(),
                        date: notice.date.clone(),
                    });
                }
            }
        }
        if let Some(attendance) = attendance
            && let Some(percent) = attendance.summary.percent
            && percent.is_finite()
            && (0.0..=100.0).contains(&percent)
        {
            details.push(ErpInboxChangeDetail::AttendanceSummaryPercentChanged {
                old_percent: None,
                new_percent: Some(percent),
            });
        }
        if details.is_empty() {
            return;
        }
        // The bundle's own fetch stamp dates the seed, so the demo
        // inbox groups under the sample data's day, not install day.
        let fetched_at_unix = notices
            .map(|notices| notices.fetched_at_unix)
            .or_else(|| attendance.map(|attendance| attendance.fetched_at_unix))
            .unwrap_or(0);
        let at_ms = i64::try_from(fetched_at_unix)
            .unwrap_or(0)
            .saturating_mul(1000);
        self.update_inbox_in(Some(CacheNamespace::Demo), |store| {
            if !store.changes.is_empty() {
                return;
            }
            let added = store.add(details, at_ms);
            if added > 0 {
                store.notified_ms = Some(store.notified_ms.map_or(at_ms, |prev| prev.max(at_ms)));
                info!(added, "demo inbox seeded");
            }
        });
    }

    /// The inbox file's size, for the app's storage cap.
    pub(crate) fn changes_bytes(&self) -> u64 {
        match self.erp_namespace() {
            Some(namespace) => self.erp_cache().inbox_bytes(namespace),
            None => 0,
        }
    }

    /// Drops the oldest changes until the file is at most
    /// `max_bytes`.
    pub(crate) fn trim_changes(&self, max_bytes: u64) {
        self.update_inbox(|store| {
            let before = store.changes.len();
            store.trim(max_bytes);
            info!(
                dropped = before - store.changes.len(),
                kept = store.changes.len(),
                "changes trimmed"
            );
        });
    }

    /// Puts the inbox's unseen count in the shell (at open, on
    /// demo preview entry/exit, after a forget).
    pub(crate) fn push_unseen(&self) {
        let unseen = self.inbox_store().unseen_count();
        self.events
            .shell
            .update(|view| view.unseen_changes = unseen);
    }

    /// This identity's inbox store; empty when signed out, in demo
    /// preview, or unreadable (corrupt = empty, as for envelopes).
    fn inbox_store(&self) -> InboxStore {
        let Some(namespace) = self.erp_namespace() else {
            return InboxStore::default();
        };
        let Ok(epoch) = self.erp_gate_epoch(namespace) else {
            return InboxStore::default();
        };
        let _lock = self
            .shared
            .locks
            .erp_cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if self.erp_epoch_still(namespace, epoch).is_err() {
            return InboxStore::default();
        }
        self.read_inbox_store(namespace)
    }

    /// The store on disk in `namespace`; the caller holds the
    /// `erp_cache` lock and has passed the identity gate.
    fn read_inbox_store(&self, namespace: CacheNamespace) -> InboxStore {
        match self.erp_cache().read_inbox(namespace) {
            Ok(Some(bytes)) => {
                let store: InboxStore = serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                    warn!(%error, "change inbox unreadable; starting empty");
                    InboxStore::default()
                });
                if store.owner != self.erp_owner_stamp() {
                    // Another student's inbox (or an unstamped
                    // orphan): empty for this student, and the
                    // next update rewrites it stamped for them.
                    return InboxStore::default();
                }
                store
            }
            Ok(None) => InboxStore::default(),
            Err(error) => {
                warn!(%error, "change inbox not read");
                InboxStore::default()
            }
        }
    }

    /// [`Self::update_inbox_in`] for this identity's namespace.
    fn update_inbox(&self, change: impl FnOnce(&mut InboxStore)) {
        self.update_inbox_in(None, change);
    }

    /// Read-modify-write of the inbox under the `erp_cache` lock,
    /// identity-gated with the epoch re-checked under the lock (a
    /// sign-out landing while waiting must not resurrect the
    /// departed student's inbox). `namespace: None` means this
    /// identity's own. Pushes the new unseen count to the shell;
    /// an epoch refusal pushes nothing (the transition that moved
    /// the epoch owns the count now).
    fn update_inbox_in(
        &self,
        namespace: Option<CacheNamespace>,
        change: impl FnOnce(&mut InboxStore),
    ) {
        let Some(namespace) = namespace.or_else(|| self.erp_namespace()) else {
            // Signed out / demo preview: no inbox, count is 0.
            self.events.shell.update(|view| view.unseen_changes = 0);
            return;
        };
        let Ok(epoch) = self.erp_gate_epoch(namespace) else {
            return;
        };
        let unseen = {
            let _lock = self
                .shared
                .locks
                .erp_cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if self.erp_epoch_still(namespace, epoch).is_err() {
                return;
            }
            self.update_inbox_locked(namespace, change)
        };
        self.push_inbox_unseen(unseen);
    }

    /// The read-modify-write itself; the caller holds the
    /// `erp_cache` lock and has passed the identity gate and epoch
    /// check, so the owner stamp written is that identity's.
    /// Returns the unseen count to push once the lock is dropped.
    fn update_inbox_locked(
        &self,
        namespace: CacheNamespace,
        change: impl FnOnce(&mut InboxStore),
    ) -> u32 {
        let current = self.read_inbox_store(namespace);
        let mut next = current.clone();
        next.owner = self.erp_owner_stamp();
        change(&mut next);
        if next == current {
            // Still pushed by the caller: the shell count may be
            // stale (e.g. the file was cleared externally and this
            // update found an already-empty store).
            current.unseen_count()
        } else {
            match serde_json::to_string(&next)
                .map_err(|error| error.to_string())
                .and_then(|json| {
                    self.erp_cache()
                        .write_inbox(namespace, &json)
                        .map_err(|error| error.to_string())
                }) {
                Ok(()) => next.unseen_count(),
                Err(error) => {
                    warn!(%error, "change inbox not saved");
                    current.unseen_count()
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
