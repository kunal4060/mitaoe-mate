//! MITAOE MasterSoft ERP without I/O: typed page data, the [`pagespec`]
//! registry, and pure parsers, modelled on Vitap Mate's `vtop-proto`.
//!
//! The app (Kotlin transport) and any future engine each bring their own
//! HTTP stack; this crate only describes requests, parses responses, and
//! names the cache file each page lands in. Cache-first: the UI renders the
//! cached JSON for a page immediately, then a background fetch through the
//! authenticated session replaces it (see `docs/ERP-DATA-LAYER.md`).
//!
//! **Recon pending.** No real ERP page has been observed yet. Parsers parse
//! only the MOCK fixtures under `fixtures/`, and every request builder
//! returns [`error::ErpError::ReconPending`] rather than guessing a URL.
//!
//! Nothing here logs. Passwords, cookies and session tokens never appear in
//! a `Debug` output (see [`http::Request`]).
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

pub mod error;
pub mod http;
pub mod pagespec;
pub mod parsers;
pub mod types;

pub use error::{ErpError, ErpResult};

/// The ERP hostname (MasterSoft/IITMS instance for MITAOE).
pub const ERP_HOST: &str = "mitaoe.mastersofterp.in";

/// The ERP origin, without a trailing slash. Paths under it are unverified
/// until recon; request builders must not invent them.
pub const ERP_ORIGIN: &str = "https://mitaoe.mastersofterp.in";
