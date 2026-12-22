//! MITAOE Mate MCP server skeleton (docs/PLAN.md section 4e, E25).
//!
//! Local stdio JSON-RPC, 14 read-only tools over a [`core::CoreData`]
//! trait, a deny-by-default consent gate, freshness stamps and a
//! session-expired / parser-drift / stale error taxonomy.
//!
//! What this crate deliberately is not:
//! - **No payment tool, ever** (section 4d). `fees_readonly` is display
//!   data only; there is no pay action, link or gateway anywhere.
//! - **No write tools yet.** `apply_od` / `submit_grievance` are a later
//!   phase, off by default, separate consent scope (section 4e / 9P).
//! - **No network, no credentials, no hosting.** The only core shipped
//!   here is [`core::MockCore`] with invented, labelled demo data. The
//!   real core wires in after its parsers are verified against the ERP;
//!   any hosted remote is decision gate D3, undecided.
//!
//! The binary refuses tool calls unless run with `--demo`, which grants
//! demo consent to read the mock data; a mock core is disclosed as
//! demo mode in the `initialize` instructions, before any tool call,
//! as well as in every response. Mock payload shapes mirror the
//! `erp-proto` parser types field for field (see `core` module docs). Without it the consent gate
//! denies everything — the safe default for a skeleton with no real
//! core behind it.
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]

pub mod consent;
pub mod core;
pub mod error;
pub mod server;
pub mod tools;

pub use consent::{ConsentGate, Scope};
pub use core::{CoreData, Freshness, MockCore, Snapshot};
pub use error::CoreError;
pub use server::Server;
