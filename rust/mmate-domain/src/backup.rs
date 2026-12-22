//! Secondary Backup-AP backup data source state and eligibility rules.

/// Connection status of the student's optional Backup-AP backup link.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum BackupStatus {
    #[default]
    Disconnected,
    AwaitingOtp {
        issued_at: u64,
        message: String,
    },
    Connected {
        linked_at: i64,
    },
    Expired {
        linked_at: i64,
    },
}

/// Shell snapshot of the opt-in Backup-AP backup data source.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct BackupBackup {
    /// Shown in Settings only when `registration_number != username` and not in demo mode.
    pub available: bool,
    /// Opt-in toggle (defaults to `false`).
    pub enabled: bool,
    pub status: BackupStatus,
    /// Unix seconds of the last fallback refresh served by Backup.
    pub last_used_at: Option<i64>,
}

impl BackupBackup {
    /// Whether Backup backup is currently eligible and ready to serve fallback reads.
    pub fn is_active(&self) -> bool {
        self.available && self.enabled && matches!(self.status, BackupStatus::Connected { .. })
    }
}

/// Whether the Backup-AP backup setting should be offered for this account.
///
/// Only available to non-demo accounts whose ERP `username` differs from their
/// `registration_number` (case-insensitively after trimming).
pub fn backup_available(username: &str, registration_number: Option<&str>, is_demo: bool) -> bool {
    if is_demo {
        return false;
    }
    let user = username.trim();
    let Some(reg) = registration_number.map(str::trim) else {
        return false;
    };
    !user.is_empty() && !reg.is_empty() && !reg.eq_ignore_ascii_case(user)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_backup_is_unavailable_disabled_and_inactive() {
        let backup = BackupBackup::default();
        assert!(!backup.available);
        assert!(!backup.enabled);
        assert_eq!(backup.status, BackupStatus::Disconnected);
        assert_eq!(backup.last_used_at, None);
        assert!(!backup.is_active());
    }

    #[test]
    fn is_active_requires_available_enabled_and_connected() {
        let base = BackupBackup {
            available: true,
            enabled: true,
            status: BackupStatus::Connected {
                linked_at: 1_700_000_000,
            },
            last_used_at: None,
        };
        assert!(base.is_active());

        assert!(
            !BackupBackup {
                available: false,
                ..base.clone()
            }
            .is_active()
        );
        assert!(
            !BackupBackup {
                enabled: false,
                ..base.clone()
            }
            .is_active()
        );
        assert!(
            !BackupBackup {
                status: BackupStatus::Disconnected,
                ..base.clone()
            }
            .is_active()
        );
        assert!(
            !BackupBackup {
                status: BackupStatus::AwaitingOtp {
                    issued_at: 1_700_000_000,
                    message: "OTP sent".into(),
                },
                ..base.clone()
            }
            .is_active()
        );
        assert!(
            !BackupBackup {
                status: BackupStatus::Expired {
                    linked_at: 1_700_000_000
                },
                ..base
            }
            .is_active()
        );
    }

    #[test]
    fn backup_available_enforces_demo_non_empty_and_distinct_regno() {
        // Distinct username and registration number -> available.
        assert!(backup_available("john.doe", Some("22BCE1234"), false));
        assert!(backup_available("  john.doe  ", Some(" 22BCE1234 "), false));

        // Same as username (including case-insensitive and whitespace-padded) -> unavailable.
        assert!(!backup_available("22BCE1234", Some("22BCE1234"), false));
        assert!(!backup_available("22bce1234", Some("22BCE1234"), false));
        assert!(!backup_available(
            "  22bce1234 ",
            Some("22BCE1234\t"),
            false
        ));

        // Missing or blank registration number -> unavailable.
        assert!(!backup_available("john.doe", None, false));
        assert!(!backup_available("john.doe", Some(""), false));
        assert!(!backup_available("john.doe", Some("   "), false));

        // Blank username -> unavailable.
        assert!(!backup_available("", Some("22BCE1234"), false));
        assert!(!backup_available("   ", Some("22BCE1234"), false));

        // Demo account -> always unavailable even when username != regno.
        assert!(!backup_available("DEMO2026", Some("22BCE1234"), true));
    }
}
