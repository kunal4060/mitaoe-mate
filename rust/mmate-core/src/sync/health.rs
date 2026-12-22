//! How background sync stands ([`SyncHealth`]): kept in the settings store as
//! `sync_paused` (a pause-reason id) and `sync_otp_misses`, so the shell shows it with the
//! settings ([`crate::shell::ShellView::sync_health`]).

use std::sync::PoisonError;

use tracing::info;

use crate::{Core, span};
use mmate_domain::policy::settings_rows::SettingChange;
use mmate_domain::policy::sync_health::SyncHealth;

impl Core {
    /// Changes the health with `next` and saves it when it changed; the new one.
    pub(crate) fn change_sync_health(
        &self,
        flow: &str,
        next: impl FnOnce(SyncHealth) -> SyncHealth,
    ) -> SyncHealth {
        // One change at a time, so two runs' misses both count.
        let _changing = self
            .sync
            .health
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let was = self.sync_health();
        let now = next(was.clone());
        if now != was {
            // `set` keeps the old value in memory when persisting fails; report
            // what actually stands, not the value that could not be saved.
            let saved = self
                .settings
                .set(SettingChange::SyncHealth { value: now })
                .sync_health;
            if saved != was {
                span("sync_health", flow).in_scope(|| info!(health = ?saved, "sync health"));
            }
            return saved;
        }
        now
    }
}

impl Core {
    /// How background sync stands now.
    pub fn sync_health(&self) -> SyncHealth {
        self.settings().sync_health
    }

    /// Sets it (sync turned on).
    pub fn set_sync_health(&self, flow: String, health: SyncHealth) -> SyncHealth {
        self.change_sync_health(&flow, |_| health)
    }
}
