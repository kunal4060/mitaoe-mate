//! ERP client core: login, session handling, fetchers and HTML parsers.
//!
//! The parsers, types, inputs and errors live in `page-proto` (no I/O) and are
//! re-exported here at their old paths. `mmate-core` wraps this crate for the
//! app; `erp-engine` and `erp-mcp` use it on the server.
//!
//! Logging goes through the [`log`] facade with the targets `rust.auth` and
//! `rust.network`. Cookies, passwords, OTPs and CSRF tokens are never logged.
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic,
        clippy::string_slice
    )
)]

pub mod client;
pub mod clock;
pub mod config;
pub mod gmail;
pub mod session;
pub mod sync;

#[doc(hidden)]
pub fn solve_captcha(data_url: &str) -> Result<String, String> {
    page_proto::captcha::solve_data_url(data_url)
}
pub use client::PageClient;
pub use clock::{ErpClock, SystemClock, now_unix};
pub use config::ErpConfig;
pub use mmate_shared::mail_seal;
pub use page_proto::{ERP_HOST, ERP_ORIGIN, ERP_OTP_SENDER, ErpError, ErpResult};
pub use page_proto::{
    course_pages, dates, error, http, inputs, login, machine, otp, outing, pages, parser, spec,
    types,
};
pub use session::SessionState;
