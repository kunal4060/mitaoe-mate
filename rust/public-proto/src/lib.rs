//! MITAOE public-web data without I/O: typed feeds and pure parsers for
//! the no-login surfaces in PLAN.md §3b/§4b (package Q), modelled on
//! [`erp-proto`](../erp-proto) and MITAOE Mate's `page-proto`.
//!
//! The app (Kotlin transport) and any future engine each bring their own
//! HTTP/PDF stack; this crate only parses already-fetched text and names
//! the source each feed came from. Cache-first: the UI renders the cached
//! JSON for a feed immediately, then a background fetch replaces it.
//!
//! **Sources verified (21 Dec 2026), layouts not captured.** The
//! second-pass public web check verified these surfaces exist; it did
//! not capture page/PDF layouts into this repo. Parsers therefore parse
//! a documented line format (header lines + pipe-separated rows) that a
//! future HTML/PDF-text extraction adapter feeds, and the MOCK fixtures
//! under `fixtures/` (invented values, labelled MOCK) pin the
//! typed-output contract. A body in no recognised shape fails as
//! [`error::PublicError::UnrecognisedLayout`], never a silent empty
//! result.
//!
//! Guards from PLAN.md §3b are baked into the types, not left to the UI:
//! every feed carries a [`common::SourceStamp`]; exam dates are only
//! ever parsed, never hard-coded, and a published timetable supersedes
//! a provisional calendar window; the fee calculator is a read-only
//! estimate (the ERP-printed balance wins); PYQ/notes links require a
//! permission/credit note and are deep-link only; a non-current mess
//! menu is labelled stale, never presented as today's.
//!
//! Nothing here logs, and nothing here can pay, apply, submit or log in:
//! there is deliberately no write or payment type in this crate.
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

pub mod alumni_jobs;
pub mod calendar;
pub mod clubs;
pub mod common;
pub mod contacts;
pub mod error;
pub mod exam_timetable;
pub mod fees;
pub mod mess;
pub mod study_links;

pub use error::{PublicError, PublicResult};
