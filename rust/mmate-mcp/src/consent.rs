//! Consent gate stub (PLAN.md section 4e).
//!
//! No client reads anything until the student grants that client a scope.
//! Consent is per-client and revocable (one student per server process:
//! the client name from `initialize` is a self-asserted label for the
//! student's own local client, not authentication — which is why the
//! server binds it at first initialize and refuses re-initialize); read
//! and (future)
//! write scopes are separate. This stub is an in-memory allowlist only —
//! persistence, the grant UX and revocation plumbing belong to the real
//! core wiring, and any hosted variant is gate D3. There is deliberately
//! no write scope variant yet: write tools do not exist in this skeleton,
//! and a payment scope will never exist (section 4d).

use std::collections::HashSet;

use crate::error::CoreError;

/// The only scope that exists today.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scope {
    Read,
}

/// In-memory consent allowlist. Deny-by-default: a fresh gate refuses
/// every client until [`ConsentGate::grant`] is called.
#[derive(Debug, Default)]
pub struct ConsentGate {
    granted: HashSet<(String, Scope)>,
    /// Demo mode grants read to any client id. Only for the mock core;
    /// never enable alongside a real core.
    demo_allow_all: bool,
}

impl ConsentGate {
    pub fn deny_all() -> Self {
        Self::default()
    }

    /// Mock/demo only: every client may read the invented demo data.
    pub fn demo_allow_all() -> Self {
        Self {
            granted: HashSet::new(),
            demo_allow_all: true,
        }
    }

    pub fn grant(&mut self, client_id: impl Into<String>, scope: Scope) {
        self.granted.insert((client_id.into(), scope));
    }

    pub fn revoke(&mut self, client_id: &str, scope: Scope) {
        self.granted.remove(&(client_id.to_string(), scope));
    }

    pub fn revoke_all(&mut self, client_id: &str) {
        self.granted.retain(|(id, _)| id != client_id);
        // Revoking must also end demo allow-all, or the revocation is a
        // no-op for every client.
        self.demo_allow_all = false;
    }

    /// Ends demo allow-all mode (mock core only).
    pub fn disable_demo_allow_all(&mut self) {
        self.demo_allow_all = false;
    }

    pub fn check(&self, client_id: &str, scope: Scope) -> Result<(), CoreError> {
        if self.demo_allow_all || self.granted.contains(&(client_id.to_string(), scope)) {
            Ok(())
        } else {
            Err(CoreError::ConsentRequired {
                client_id: client_id.to_string(),
            })
        }
    }
}
