//! The account-identity prover seam for the frozen remote-server surface.
//!
//! MITAOE Mate has no backend account proof: the MasterSoft ERP offers no
//! page a TLS-transcript proof could be held to, and v1 ships no server to
//! verify one. The legacy Burn-After-Proving prover crate was therefore
//! excised rather than adapted, and this module keeps only the trait surface
//! `account_proof` compiles against, with a prover that always refuses.
//! `check_available` fails before any ticket is requested or socket opened,
//! so the remote flow fails closed and no ERP session material ever leaves
//! the phone for a proof.

use std::sync::Arc;

use futures::future::BoxFuture;

use crate::Core;
use crate::remote::account_proof::{ProofSocket, RelayCounters, SecretString, failed};
use mmate_domain::policy::problem::CoreError;

/// Why an [`IdentityProver`] relay fetch failed.
pub(crate) struct ProveError {
    /// True when the prover itself refused the ERP page (its reason beats the verifier's).
    pub(crate) refused: bool,
    pub(crate) message: String,
    /// An early text message from the verifier before the relay finished (e.g. `challenge_invalid`).
    pub(crate) early_text: Option<String>,
}

/// A locally-verified proof holding its secret material until ERP logout is
/// confirmed, then serializing the reveal that trades the ticket for a JWT.
pub(crate) trait CapturedReveal: Send {
    /// The registration number proven from the ERP page.
    fn regno(&self) -> Option<&str>;

    /// Serializes the reveal message and consumes `self`.
    fn into_reveal_json(self: Box<Self>) -> Result<String, CoreError>;
}

/// A prepared proof ready to fetch over an open WebSocket relay.
pub(crate) trait PreparedProof: Send {
    fn fetch<'a>(
        self: Box<Self>,
        socket: Arc<dyn ProofSocket>,
        counters: &'a RelayCounters,
    ) -> BoxFuture<'a, Result<Box<dyn CapturedReveal>, ProveError>>;
}

/// Account-identity proof plugin. The only implementation is
/// [`DisabledProver`]: MITAOE has no account proof to offer.
pub(crate) trait IdentityProver: Send + Sync {
    /// Fails immediately: account proofs do not exist in this app.
    fn check_available(&self) -> Result<(), CoreError>;

    /// Extracts ERP's session id if its shape can be carried by a prover.
    fn session_id(&self, cookies: &str) -> Option<SecretString>;

    /// Prepares a proof before opening the WebSocket.
    fn prepare(
        &self,
        core: &Core,
        ticket: &str,
        device: &str,
        session_id: SecretString,
    ) -> Result<Box<dyn PreparedProof>, CoreError>;
}

/// The prover for this build: always the unavailable one.
pub(crate) fn identity_prover() -> &'static dyn IdentityProver {
    &DisabledProver
}

/// Refuses every proof, before any ticket, socket or session material moves.
pub(crate) struct DisabledProver;

impl IdentityProver for DisabledProver {
    fn check_available(&self) -> Result<(), CoreError> {
        Err(failed(
            "Account verification is unavailable in this version of the app.",
        ))
    }

    fn session_id(&self, _cookies: &str) -> Option<SecretString> {
        None
    }

    fn prepare(
        &self,
        _core: &Core,
        _ticket: &str,
        _device: &str,
        _session_id: SecretString,
    ) -> Result<Box<dyn PreparedProof>, CoreError> {
        Err(failed(
            "Account verification is unavailable in this version of the app.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_prover_returns_unavailable_error() {
        let prover = DisabledProver;
        let err = prover.check_available().unwrap_err();
        assert_eq!(
            err.to_string(),
            "Account verification is unavailable in this version of the app."
        );
        assert!(prover.session_id("JSESSIONID=abc").is_none());
        // Own directory, not bare temp_dir(): SettingsStore caches
        // process-wide by directory, so temp_dir() shares one store (and
        // <temp>/settings.json) with every parallel test doing the same.
        let dir =
            std::env::temp_dir().join(format!("mmate-core-disabled-prover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let core = Core::for_test(dir);
        let prep_err = prover
            .prepare(&core, "t", "d", SecretString::new("s".into()))
            .err()
            .unwrap();
        assert_eq!(
            prep_err.to_string(),
            "Account verification is unavailable in this version of the app."
        );
    }
}
