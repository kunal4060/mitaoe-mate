//! Account ids, as the engine and the edge
//! (`backend/convex/lib/engineApi.ts`) both make them.

/// Account ids are upper-cased registration numbers. ASCII only:
/// Unicode upper-casing maps distinct inputs onto one id (`ß` and `ss`
/// both become `SS`) and Unicode trimming disagrees with the edge's
/// JavaScript `trim` (U+FEFF, U+0085), so a vault sealed under one
/// spelling could be bound to another account. Registration numbers
/// are ASCII; anything else passes through unchanged, never colliding.
/// The edge's TypeScript copy must do the same.
pub fn account_id(registration_number: &str) -> String {
    registration_number.trim_ascii().to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_trimmed_and_upper_cased() {
        // Shared with the edge's `tokens.test.ts`.
        let vectors: serde_json::Value =
            serde_json::from_str(include_str!("../vectors/tokens.json")).unwrap();
        for v in vectors["accountIds"].as_array().unwrap() {
            assert_eq!(
                account_id(v["registrationNumber"].as_str().unwrap()),
                v["id"]
            );
        }
    }

    #[test]
    fn non_ascii_never_collides_with_ascii() {
        // Unicode upper-casing would merge these pairs into one id.
        assert_ne!(account_id("ß"), account_id("ss"));
        assert_ne!(account_id("ﬀ"), account_id("ff"));
        // Only ASCII whitespace is trimmed, as on the edge after its
        // matching change: a BOM-prefixed id stays a different id.
        assert_eq!(account_id("\u{feff}23abc4567"), "\u{feff}23ABC4567");
        assert_eq!(account_id("\t23abc4567\r\n"), "23ABC4567");
    }
}
