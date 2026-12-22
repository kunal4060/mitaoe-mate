//! Local ERP account standing, saved account metadata, sign-in outcomes and semester state.

use erp_analytics::records::Semesters;

use crate::policy::page_state::PageActivity;
use crate::policy::problem::Problem;

/// Who is signed in and where their account stands.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum AccountStatus {
    #[default]
    SignedOut,
    SignedIn {
        username: String,
        standing: Standing,
    },
}

/// Where a signed-in account stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum Standing {
    Good,
    /// The demo account: features requiring a live ERP session or server are hidden.
    Demo,
    /// ERP rejected the saved password.
    PasswordRejected {
        by: RejectedBy,
    },
}

/// Whose sign-in ERP turned down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum RejectedBy {
    Phone,
    Server,
}

/// Saved account metadata (never holds the password).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub struct SavedAccount {
    pub username: String,
    pub registration_number: Option<String>,
}

/// Outcome of an interactive ERP sign-in.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum SignIn {
    Done,
    /// ERP mailed the security OTP at `issued_at` (unix seconds).
    NeedsOtp {
        message: String,
        issued_at: u64,
    },
}

/// The semester list and refresh state shown by the picker and Settings.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "ffi", boltffi::data)]
pub enum SemesterState {
    #[default]
    None,
    Loading,
    Failed {
        problem: Problem,
    },
    Ready {
        semesters: Semesters,
        activity: PageActivity,
    },
}
