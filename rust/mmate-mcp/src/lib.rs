//! MITAOE Mate MCP server (docs/PLAN.md section 4e, E25).
//!
//! Local stdio JSON-RPC, 14 read-only tools over a [`core::CoreData`]
//! trait, a deny-by-default consent gate, freshness stamps and a
//! session-expired / parser-drift / cache-unavailable / stale error
//! taxonomy. Two cores implement the trait:
//!
//! - [`cache_core::CacheCore`] — the real data path: read-only over
//!   the `erp_bridge` envelope files the app already synced
//!   (`<data_dir>/erp-pages/real/…`), decoded against the `erp-proto`
//!   page registry and freshness-stamped from each envelope, and
//!   owner-verified against the app's current-term record: another
//!   student's or an unstamped envelope, or a missing/unstamped
//!   owner manifest, is never served. An
//!   absent/corrupt/wrong-schema cache is a structured
//!   `cache_unavailable` error, never mock data, an empty list or
//!   zeroed numbers.
//! - [`core::MockCore`] — invented, labelled demo data for protocol
//!   development, served only behind the binary's explicit `--demo`
//!   flag (or by pointing the cache core at the demo namespace,
//!   which is disclosed the same way).
//!
//! What this crate deliberately is not:
//! - **No payment tool, ever** (section 4d). `fees_readonly` is display
//!   data only; there is no pay action, link or gateway anywhere.
//! - **No write tools yet.** `apply_od` / `submit_grievance` are a later
//!   phase, off by default, separate consent scope (section 4e / 9P).
//! - **No network, no credentials, no hosting.** A tool call reads
//!   local cache files on the student's own machine; nothing logs in,
//!   fetches or replays a session. Any hosted remote is decision gate
//!   D3, undecided and not built — flag-only.
//!
//! The binary refuses tool calls unless the student either runs it
//! with `--demo` (demo consent over invented data) or points it at a
//! cache directory and grants named clients read consent with
//! `--allow-client`. A mock/demo core is disclosed as demo mode in
//! the `initialize` instructions, before any tool call, as well as in
//! every response. Mock payload shapes mirror the `erp-proto` parser
//! types field for field (see `core` module docs), and the cache core
//! emits those same shapes from the real typed payloads.
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod cache_core;
pub mod consent;
pub mod core;
pub mod error;
pub mod server;
pub mod tools;

pub use cache_core::{CacheCore, CacheNamespace};
pub use consent::{ConsentGate, Scope};
pub use core::{CoreData, Freshness, MockCore, Snapshot};
/// The current-term identity [`CacheCore::new`] takes, re-exported
/// from `erp-proto` so embedders need no direct dependency for it.
/// Session + semester labels only — never a credential.
pub use erp_proto::term::TermKey;
pub use error::CoreError;
pub use server::Server;
