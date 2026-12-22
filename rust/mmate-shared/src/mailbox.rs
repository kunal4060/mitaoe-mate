//! Which student a forwarding mailbox belongs to.

use sha2::{Digest, Sha256};

/// Which student a mailbox belongs to, without naming them: keyed by the
/// engine's vault key, so only the engine can compute it.
pub fn owner_hash(vault_key: &[u8; 32], registration_number: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"mitaoemate mail-otp owner v1\0");
    hasher.update(vault_key);
    hasher.update(b"\0");
    // The one normalisation (`account_id`), not a copy that can drift:
    // a hash computed over a differently-folded id would orphan the
    // mailbox it was stored for.
    hasher.update(crate::account::account_id(registration_number).as_bytes());
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_hash_ignores_case_and_spaces() {
        let key = [7u8; 32];
        assert_eq!(
            owner_hash(&key, " 23abc4567 "),
            owner_hash(&key, "23ABC4567")
        );
        assert_ne!(
            owner_hash(&key, "23ABC4567"),
            owner_hash(&[8u8; 32], "23ABC4567")
        );
    }

    /// Pinned to the MITAOE domain string above (renamed from the Mitaoe
    /// Mate original 21 Dec 2026, before any MITAOE mailbox existed):
    /// stored hashes must keep matching this, never the legacy domain.
    #[test]
    fn known_answer() {
        assert_eq!(
            owner_hash(&[7u8; 32], "23ABC4567"),
            "a9d31f7c73163ce2ba8b1761713b36ca206ed34ba12ecdd8bf98b3beb973628c"
        );
    }
}
