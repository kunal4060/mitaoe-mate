//! Backup-AP's app API without I/O: its crypto and headers, the request and response shapes, and
//! mappers into the frozen page types of [`page_proto::types`], so a page saved from Backup reads
//! like the one ERP gave. The API is described in `rust/BACKUP_API_COMPLETE.md`.

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::string_slice,
        clippy::panic
    )
)]

pub mod crypto;
pub mod map;
pub mod wire;

pub use crypto::build_headers;
pub use map::{
    fill_marks_faculty, map_attendance, map_exam_schedule, map_full_attendance, map_marks,
    map_mentor, map_semesters, map_timetable,
};
pub use wire::{AuthRequest, BackupAttendanceMeta, Endpoint, decode};

/// The server, with its trailing slash: paths are appended as they are.
pub const BACKUP_ORIGIN: &str = "https://mobileapp.mitaoe.ac.in/";

/// Where every [`AuthRequest`] is posted.
pub const APP_LOGIN_PATH: &str = "login/backup/appLogin";

/// Where signed-in calls live, unless `submitOtp` names another place.
pub const DEFAULT_URL_PATH: &str = "api/backup/";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BackupError {
    #[error("the Backup session has expired")]
    SessionExpired,
    #[error("Backup is unavailable")]
    ServiceUnavailable,
    #[error("Backup answered HTTP {0}")]
    Status(u16),
    /// The server's own words, empty when it gave none (a wrong OTP).
    #[error("Backup refused the request: {0}")]
    Rejected(String),
    #[error("Backup's answer could not be decrypted")]
    Decrypt,
    #[error("Backup's answer could not be read: {0}")]
    Parse(String),
    #[error("too long to encrypt for Backup")]
    TooLong,
    #[error("no random bytes")]
    Random,
}

impl From<serde_json::Error> for BackupError {
    fn from(error: serde_json::Error) -> Self {
        let text = error.to_string();
        // serde quotes the value it tripped on, which may be the student's: only a missing
        // field's name is safe to log.
        Self::Parse(if text.starts_with("missing field") {
            text
        } else {
            format!("line {} column {}", error.line(), error.column())
        })
    }
}
