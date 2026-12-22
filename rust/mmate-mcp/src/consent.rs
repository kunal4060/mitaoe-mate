//! Consent gate (PLAN.md section 4e).
//!
//! No client reads anything until the student grants that client a scope.
//! Consent is per-client and revocable (one student per server process:
//! the client name from `initialize` is a self-asserted label for the
//! student's own local client, not authentication — which is why the
//! server binds it at first initialize and refuses re-initialize); read
//! and (future)
//! write scopes are separate. The gate is an in-memory allowlist: the
//! student grants read consent by naming clients on the binary's
//! command line (`--allow-client`, the launch act on their own
//! machine is the grant), revocation is restarting without the name
//! (or [`ConsentGate::revoke`] for embedders), and any hosted variant
//! is gate D3. There is deliberately no write scope variant yet:
//! write tools do not exist, and a payment scope will never exist
//! (section 4d).

use std::collections::HashSet;

use crate::error::CoreError;

/// Characters that must never reach an audit entry, error message or log
/// line: C0/C1 controls (log forging), line/paragraph separators
/// (U+2028/U+2029 are not `char::is_control`, yet they break log lines
/// exactly like `\n`), and invisible format characters — bidi marks,
/// zero-width joiners/spaces, word joiner and invisible operators,
/// soft hyphen, Arabic letter mark, Hangul/Khmer fillers, braille
/// blank, Mongolian free-variation selectors, deprecated format
/// characters (U+206A..=U+206F), and the whole tag/variation-selector
/// plane (U+E0000..=U+E0FFF) — any of which lets
/// two distinct client/tool names render identically (visual spoofing
/// of the audit log) or one name render as another.
pub(crate) fn is_unsafe_display_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{00ad}'
                | '\u{034f}'
                | '\u{061c}'
                | '\u{115f}'..='\u{1160}'
                | '\u{17b4}'..='\u{17b5}'
                | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}'
                | '\u{2028}'..='\u{2029}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{206f}'
                | '\u{2800}'
                | '\u{3164}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{feff}'
                | '\u{ffa0}'
                | '\u{fff0}'..='\u{fffb}'
                | '\u{13430}'..='\u{1343f}'
                | '\u{1bca0}'..='\u{1bca3}'
                | '\u{1d173}'..='\u{1d182}'
                | '\u{e0000}'..='\u{e0fff}'
        )
}

/// The one canonical form of a client id, shared by `initialize`
/// binding and grant/revoke/check. These used to normalise differently
/// (the server stripped controls and capped at 128 chars, the gate only
/// trimmed), so consent granted under a long or control-bearing name
/// silently never matched the bound id. Bounded because the id is
/// cloned into every audit entry. Distinct names sharing a 128-char
/// canonical prefix collide — acceptable only because the name is a
/// self-asserted label, not authentication (see module docs).
pub(crate) fn canonical_client_id(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| !is_unsafe_display_char(*c))
        .take(128)
        .collect();
    cleaned.trim().to_string()
}

/// Bounded, display-safe echo of a client-controlled label (method,
/// tool or argument name) for error messages and audit entries.
/// Unsafe characters are replaced with `�`, not stripped: stripping
/// made `pay\u{202e}fees` audit as the distinct name `payfees` (and an
/// all-unsafe name audit as empty, like a missing one), hiding the
/// spoof attempt the log exists to show. An ellipsis marks actual
/// truncation, so a cut label cannot pass for an exact 64-char one.
pub(crate) fn bounded_display_label(raw: &str) -> String {
    let mut chars = raw
        .chars()
        .map(|c| if is_unsafe_display_char(c) { '�' } else { c });
    let mut out: String = chars.by_ref().take(64).collect();
    if chars.next().is_some() {
        out.push('…');
    }
    out
}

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
        // Grant/revoke/check all canonicalise exactly as `initialize`
        // binds, and an empty canonical id can never be granted (it
        // would match an anonymous client).
        let client_id = canonical_client_id(&client_id.into());
        if !client_id.is_empty() {
            self.granted.insert((client_id, scope));
        }
    }

    pub fn revoke(&mut self, client_id: &str, scope: Scope) {
        self.granted
            .remove(&(canonical_client_id(client_id), scope));
        // As with `revoke_all`: in demo allow-all mode a per-client
        // revocation that leaves allow-all on is a no-op, so revoking
        // ends demo mode. Demo consent is mock-only either way.
        self.demo_allow_all = false;
    }

    pub fn revoke_all(&mut self, client_id: &str) {
        let client_id = canonical_client_id(client_id);
        self.granted.retain(|(id, _)| id != &client_id);
        // Revoking must also end demo allow-all, or the revocation is a
        // no-op for every client.
        self.demo_allow_all = false;
    }

    /// Ends demo allow-all mode (mock core only).
    pub fn disable_demo_allow_all(&mut self) {
        self.demo_allow_all = false;
    }

    pub fn check(&self, client_id: &str, scope: Scope) -> Result<(), CoreError> {
        let client_id = canonical_client_id(client_id);
        // An empty id matches nothing, not even demo allow-all.
        if !client_id.is_empty()
            && (self.demo_allow_all || self.granted.contains(&(client_id.clone(), scope)))
        {
            Ok(())
        } else {
            Err(CoreError::ConsentRequired { client_id })
        }
    }
}
