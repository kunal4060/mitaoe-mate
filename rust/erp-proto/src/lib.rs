//! MITAOE MasterSoft ERP without I/O: typed page data, the [`pagespec`]
//! registry, and pure parsers, modelled on MITAOE Mate's `page-proto`.
//!
//! The app (Kotlin transport) and any future engine each bring their own
//! HTTP stack; this crate only describes requests, parses responses, and
//! names the cache file each page lands in. Cache-first: the UI renders the
//! cached JSON for a page immediately, then a background fetch through the
//! authenticated session replaces it (see `docs/ERP-DATA-LAYER.md`).
//!
//! **Recon done (21 Dec 2026), request mechanics pending.** The ERP's
//! structure is verified: menu (Academic / Examination / Administration,
//! no library/mess/transport), dashboard widgets, Student Complete Detail
//! tabs, and the columns in [`types`]. URLs carry session-encrypted path
//! segments, so navigation is by visible label → per-session href
//! discovery (see [`pagespec`]), never by fixed/guessed URL. Parsers still
//! parse only the MOCK fixtures under `fixtures/` (verified columns,
//! invented values) until redacted real captures land, and every request
//! builder returns [`error::ErpError::ReconPending`] until its request
//! mechanics are captured. Still unverified: SGPA/result schema (Result
//! and Marks Details were empty), assignments detail behind the count,
//! session lifetime, captcha-on-relogin, and lockout behaviour.
//!
//! Nothing here logs. Passwords, cookies, session tokens and discovered
//! encrypted hrefs never appear in a `Debug` output (see [`http::Request`]).
//!
//! Safety design-in-code (RED-TEAM-2 P0-4/5/6), ahead of any real login:
//! [`auth`] is the failure taxonomy plus single-attempt gate (captcha /
//! lockout / expired / wrong-password never collapse into a credential
//! replay), [`term`] is term identity (session + semester) with
//! archive-not-delete rollover, and [`cache_guard`] decides whether a
//! fetch outcome may replace the cache (empty/drift never overwrites
//! good data). Attendance OD maths in [`types`] is rule-explicit:
//! unknown OD rule means no planner verdict.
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

pub mod auth;
pub mod cache_guard;
/// Auto-captcha solver: trait + policy + template-classifier pipeline.
/// Activated by Kunal 22 Dec 2026 (08:20 IST) and wired into
/// [`login_flow`], but not yet calibrated — no labelled ERP captcha
/// sample exists, so the shipped solver declines and manual entry is
/// the fallback for every challenge until measured accuracy meets
/// the enable bar (see `docs/CAPTCHA-AUTO-SOLVE-PREP.md`).
pub mod captcha_solver;
pub mod error;
pub mod http;
/// Phase F login flow, captcha leg: solver runs first on each
/// challenge, manual fallback always, submission only through
/// [`auth::AttemptGate`] on the student's tap.
pub mod login_flow;
pub mod pagespec;
pub mod parsers;
pub mod term;
pub mod types;

pub use error::{ErpError, ErpResult};

/// The ERP hostname (MasterSoft instance for MITAOE).
pub const ERP_HOST: &str = "mitaoe.mastersofterp.in";

/// The ERP origin, without a trailing slash. Paths under it are
/// session-encrypted and discovered per session by menu label (see
/// [`pagespec`]); request builders must never invent or persist them.
pub const ERP_ORIGIN: &str = "https://mitaoe.mastersofterp.in";
