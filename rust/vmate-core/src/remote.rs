//! What reaches our servers: the server's URL and its one Convex client, the session cookies
//! sent to it, the routes to VTOP (Direct, Proxy), cookie consent, the account proof, Connected
//! apps and their session requests, mail forwarding and the Server page. Also VITian-AP, the college app's server, as
//! a backup for VTOP ([`vitian`]).
//!
//! Local-only by default (RED-TEAM-2 P0-2): without the `remote-server` Cargo
//! feature the real modules below are not compiled at all and [`stub`]'s inert
//! stand-ins answer instead — no server URL is read, no credential, cookie or
//! regno is sent anywhere, and every server feature stays off. The real
//! modules stay frozen on disk pending Kunal's D1 delete-vs-freeze decision.

#[cfg(feature = "remote-server")]
pub(crate) mod access;
#[cfg(feature = "remote-server")]
pub(crate) mod account_proof;
#[cfg(feature = "remote-server")]
pub(crate) mod backend;
#[cfg(feature = "remote-server")]
pub(crate) mod config;
#[cfg(feature = "remote-server")]
pub(crate) mod consent;
#[cfg(feature = "remote-server")]
pub(crate) mod edge;
#[cfg(feature = "remote-server")]
pub(crate) mod forwarding;
#[cfg(feature = "remote-server")]
pub(crate) mod handover;
#[cfg(feature = "remote-server")]
pub(crate) mod keys;
#[cfg(feature = "remote-server")]
pub(crate) mod plugins;
#[cfg(feature = "remote-server")]
pub(crate) mod regno;
#[cfg(feature = "remote-server")]
pub(crate) mod route;
#[cfg(feature = "remote-server")]
pub(crate) mod server;
#[cfg(feature = "remote-server")]
pub(crate) mod vitian;

#[cfg(not(feature = "remote-server"))]
mod stub;
#[cfg(not(feature = "remote-server"))]
#[expect(
    unused_imports,
    reason = "stub handover/plugins mirror the frozen remote modules; no local-only caller"
)]
pub(crate) use stub::{
    access, account_proof, backend, config, consent, edge, forwarding, handover, keys, plugins,
    regno, route, server, vitian,
};
