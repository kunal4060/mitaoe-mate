//! How background sync stands ([`SyncHealth`]): kept in the settings store as
//! `sync_paused` (a [`PauseReason`] id) and `sync_otp_misses`, so the shell shows it with the
//! settings ([`crate::shell::ShellView::sync_health`]).

use std::sync::PoisonError;

use tracing::info;

use crate::{Core, span};
use vmate_domain::policy::settings_rows::SettingChange;
use vmate_domain::policy::sync_health::{PauseReason, SyncHealth};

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

    /// After a run's OTP auto-fill ([`SyncHealth::after_otp`]).
    pub(crate) fn sync_health_after_otp(
        &self,
        flow: String,
        why: Option<PauseReason>,
    ) -> SyncHealth {
        if let Some(why) = &why {
            crate::obs::log_event(
                "info".into(),
                "sync".into(),
                Some(flow.clone()),
                format!("otp not solved: {}", why.id()),
                std::collections::HashMap::new(),
            );
        }
        self.change_sync_health(&flow, |health| health.after_otp(why))
    }
}

impl Core {
    /// How background sync stands now.
    pub fn sync_health(&self) -> SyncHealth {
        self.settings().sync_health
    }

    /// Sets it (sync turned on, or auto-fill not set up).
    pub fn set_sync_health(&self, flow: String, health: SyncHealth) -> SyncHealth {
        self.change_sync_health(&flow, |_| health)
    }

    /// Checks whether background sync is blocked by OTP auto-fill readiness; if so, pauses sync
    /// health with that reason and returns it.
    pub fn pause_sync_if_blocked(&self, flow: String) -> Option<PauseReason> {
        let reason = self.autofill_state(&flow).sync_blocked()?;
        // A rejected password is the more serious pause: fixing auto-fill alone
        // would not resume sync, so its reason must not be overwritten by this one.
        let standing = self.change_sync_health(&flow, |health| match health {
            SyncHealth::Paused {
                reason: PauseReason::PasswordRejected,
            } => health,
            _ => SyncHealth::Paused {
                reason: reason.clone(),
            },
        });
        // Return the pause that actually stands when there is one
        // (PasswordRejected above, or an older pause kept when persisting
        // failed). When none stands because persisting failed, the
        // auto-fill block is still real, so its reason is returned rather
        // than letting the caller sync into the OTP wall.
        match standing {
            SyncHealth::Paused { reason } => Some(reason),
            _ => Some(reason),
        }
    }
}
