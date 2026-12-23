//! RSA encryption of login values, mirroring the served page's
//! `encryptData()`.
//!
//! Captured live 23 Dec 2026: the login page carries an RSA-2048
//! public key (modulus as 344 chars of standard base64 over 256
//! bytes, exponent `AQAB` = 65537) and a per-page-load nonce of 32
//! uppercase hex characters in `window.RSA_*` globals.
//! `encryptData(value)` PKCS#1 v1.5 (block type 2) encrypts the
//! plaintext `nonce|value`, hex-encodes the ciphertext, then
//! standard-base64-encodes the decoded ciphertext bytes into a
//! hidden field. Base64 of the raw ciphertext bytes is exactly
//! that last step, so no hex round-trip is needed here.
//!
//! PKCS#1 v1.5 encryption is what the ERP speaks; it is used only
//! to talk to the ERP, never for anything of ours. Validation is
//! strict and fail-closed: anything that is not exactly the
//! captured shape is refused before any encryption happens, and
//! error details are static strings — the key, nonce, value and
//! ciphertext never appear in an error (or anywhere else).

use base64::{Engine as _, engine::general_purpose::STANDARD};
use erp_proto::error::ErpError;
use rsa::{BoxedUint, PublicKey};

/// RSA-2048 modulus size in bytes; also the ciphertext size.
const MODULUS_BYTES: usize = 256;
/// Canonical standard base64 of [`MODULUS_BYTES`] bytes.
const MODULUS_B64_LEN: usize = 344;
/// PKCS#1 v1.5 overhead is 11 bytes (`0x00 0x02 PS 0x00`, PS ≥ 8).
const MAX_PLAINTEXT_BYTES: usize = MODULUS_BYTES - 11;
/// The captured nonce is 32 uppercase hex characters.
const NONCE_HEX_LEN: usize = 32;
/// Exponents are small: at most 4 bytes (65537 is 3). A larger
/// exponent from a drifted or hostile page is a denial-of-service
/// shape, never a login key.
const MAX_EXPONENT_BYTES: usize = 4;

fn invalid(detail: &'static str) -> ErpError {
    ErpError::InvalidArgument(detail.to_string())
}

/// Encrypt one login `value` exactly as the page's `encryptData()`
/// does: PKCS#1 v1.5 over `nonce|value` under the served RSA-2048
/// key, returned as standard base64 of the 256-byte ciphertext
/// (344 chars).
///
/// `mod_b64` / `exp_b64` are the page's base64 modulus/exponent and
/// `nonce` its 32-uppercase-hex nonce. All three are validated
/// strictly (canonical base64; 256-byte odd modulus with no leading
/// zero byte; odd exponent ≥ 3 in at most 4 bytes with no leading
/// zero byte; nonce shape) and the plaintext must fit the
/// 245-byte PKCS#1 v1.5 limit. Padding randomness comes from the
/// OS RNG (the `rsa` crate's `getrandom` feature).
///
/// # Errors
/// [`ErpError::InvalidArgument`] with a static detail for any
/// malformed key, nonce or over-long value;
/// [`ErpError::ConfigurationError`] with a static detail if the
/// validated key still cannot encrypt. No error carries the key,
/// nonce, value or ciphertext.
pub fn encrypt_login_value(
    mod_b64: &str,
    exp_b64: &str,
    nonce: &str,
    value: &str,
) -> Result<String, ErpError> {
    let modulus = decode_modulus(mod_b64)?;
    let exponent = decode_exponent(exp_b64)?;
    validate_nonce(nonce)?;
    // Plaintext is `nonce|value`; check the fit before building it.
    let plaintext_len = NONCE_HEX_LEN
        .checked_add(1)
        .and_then(|len| len.checked_add(value.len()))
        .ok_or_else(|| invalid("login value is too long for RSA-2048 encryption"))?;
    if plaintext_len > MAX_PLAINTEXT_BYTES {
        return Err(invalid("login value is too long for RSA-2048 encryption"));
    }

    let public_key = PublicKey::new(
        BoxedUint::from_be_slice_vartime(&modulus),
        BoxedUint::from_be_slice_vartime(&exponent),
    )
    .map_err(|_| ErpError::ConfigurationError("login RSA key is unusable".to_string()))?;

    let mut plaintext = Vec::with_capacity(plaintext_len);
    plaintext.extend_from_slice(nonce.as_bytes());
    plaintext.push(b'|');
    plaintext.extend_from_slice(value.as_bytes());
    let ciphertext = public_key.pkcs1v15_encrypt(&plaintext);
    // Best effort: the plaintext copy held the credential.
    plaintext.iter_mut().for_each(|byte| *byte = 0);
    std::hint::black_box(&plaintext);
    let ciphertext = ciphertext
        .map_err(|_| ErpError::ConfigurationError("login RSA encryption failed".to_string()))?;
    if ciphertext.len() != MODULUS_BYTES {
        return Err(ErpError::ConfigurationError(
            "login RSA encryption failed".to_string(),
        ));
    }
    Ok(STANDARD.encode(ciphertext))
}

/// Decode and validate the modulus: canonical standard base64 of
/// exactly 256 bytes, first byte non-zero (a full-size modulus,
/// not a smaller key zero-padded), last byte odd.
fn decode_modulus(mod_b64: &str) -> Result<Vec<u8>, ErpError> {
    if mod_b64.len() != MODULUS_B64_LEN {
        return Err(invalid("login RSA modulus has the wrong shape"));
    }
    let modulus = STANDARD
        .decode(mod_b64)
        .map_err(|_| invalid("login RSA modulus is not valid base64"))?;
    // Canonical form only: re-encoding must reproduce the input
    // byte for byte (rejects stray padding bits and friends).
    if modulus.len() != MODULUS_BYTES || STANDARD.encode(&modulus) != mod_b64 {
        return Err(invalid("login RSA modulus has the wrong shape"));
    }
    if modulus.first() == Some(&0) || modulus.last().is_none_or(|byte| byte % 2 == 0) {
        return Err(invalid("login RSA modulus has the wrong shape"));
    }
    Ok(modulus)
}

/// Decode and validate the exponent: canonical standard base64 of
/// 1–4 bytes, no leading zero byte, odd and at least 3 (65537,
/// `AQAB`, is the captured value).
fn decode_exponent(exp_b64: &str) -> Result<Vec<u8>, ErpError> {
    // 1–4 bytes encode to 4 or 8 base64 chars; anything else is
    // refused before decoding allocates.
    if exp_b64.len() != 4 && exp_b64.len() != 8 {
        return Err(invalid("login RSA exponent has the wrong shape"));
    }
    let exponent = STANDARD
        .decode(exp_b64)
        .map_err(|_| invalid("login RSA exponent is not valid base64"))?;
    if exponent.is_empty()
        || exponent.len() > MAX_EXPONENT_BYTES
        || STANDARD.encode(&exponent) != exp_b64
        || exponent.first() == Some(&0)
    {
        return Err(invalid("login RSA exponent has the wrong shape"));
    }
    let value = exponent
        .iter()
        .fold(0u32, |acc, byte| (acc << 8) | u32::from(*byte));
    if value < 3 || value % 2 == 0 {
        return Err(invalid("login RSA exponent has the wrong shape"));
    }
    Ok(exponent)
}

/// The captured nonce shape: exactly 32 uppercase hex characters.
/// Lowercase is drift, not something to normalise silently — the
/// server compares against the nonce it issued.
fn validate_nonce(nonce: &str) -> Result<(), ErpError> {
    if nonce.len() != NONCE_HEX_LEN
        || !nonce
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'A'..=b'F').contains(&byte))
    {
        return Err(invalid("login RSA nonce has the wrong shape"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use rsa::PrivateKey;
    use rsa::traits::PublicKeyParts;

    use super::*;

    const NONCE: &str = "0123456789ABCDEF0123456789ABCDEF";

    /// One generated RSA-2048 keypair (exponent 65537, as captured)
    /// shared by the tests; generation is the slow part.
    fn test_key() -> &'static PrivateKey {
        static KEY: OnceLock<PrivateKey> = OnceLock::new();
        KEY.get_or_init(|| {
            PrivateKey::new(&mut getrandom::SysRng, 2048).expect("generate test keypair")
        })
    }

    /// The page's shape for a key: modulus base64 over exactly 256
    /// bytes (left-padded), exponent base64 over its trimmed bytes.
    fn page_key() -> (String, String) {
        let key = test_key();
        let modulus = key.n().to_be_bytes_trimmed_vartime();
        assert!(modulus.len() <= MODULUS_BYTES);
        let mut padded = vec![0u8; MODULUS_BYTES - modulus.len()];
        padded.extend_from_slice(&modulus);
        (
            STANDARD.encode(padded),
            STANDARD.encode(key.e().to_be_bytes_trimmed_vartime()),
        )
    }

    #[test]
    fn roundtrip_decrypts_to_nonce_pipe_value() {
        let (mod_b64, exp_b64) = page_key();
        assert_eq!(mod_b64.len(), 344);
        assert_eq!(exp_b64, "AQAB");
        let value = "hunter2|with|pipes-and-üñïcode";
        let encrypted = encrypt_login_value(&mod_b64, &exp_b64, NONCE, value).unwrap();
        let ciphertext = STANDARD.decode(&encrypted).unwrap();
        let plaintext = test_key().pkcs1v15_decrypt(&ciphertext).unwrap();
        assert_eq!(plaintext, format!("{NONCE}|{value}").into_bytes());
    }

    #[test]
    fn ciphertext_shape_is_344_char_base64_of_256_bytes() {
        let (mod_b64, exp_b64) = page_key();
        let first = encrypt_login_value(&mod_b64, &exp_b64, NONCE, "value").unwrap();
        let second = encrypt_login_value(&mod_b64, &exp_b64, NONCE, "value").unwrap();
        assert_eq!(first.len(), 344);
        assert!(first.ends_with("=="));
        assert_eq!(STANDARD.decode(&first).unwrap().len(), 256);
        // Random PKCS#1 v1.5 padding: same input, different output.
        assert_ne!(first, second);
    }

    #[test]
    fn plaintext_at_the_245_byte_limit_fits_and_one_more_fails() {
        let (mod_b64, exp_b64) = page_key();
        // 32 nonce + '|' + 212 = 245.
        let at_limit = "v".repeat(212);
        assert!(encrypt_login_value(&mod_b64, &exp_b64, NONCE, &at_limit).is_ok());
        let over_limit = "v".repeat(213);
        assert!(encrypt_login_value(&mod_b64, &exp_b64, NONCE, &over_limit).is_err());
    }

    #[test]
    fn small_odd_exponent_is_accepted() {
        let (mod_b64, _) = page_key();
        // Exponent 3 ("Aw==") encrypts fine under the same modulus.
        assert!(encrypt_login_value(&mod_b64, "Aw==", NONCE, "value").is_ok());
    }

    #[test]
    fn malformed_modulus_is_refused() {
        let (mod_b64, exp_b64) = page_key();
        let modulus = STANDARD.decode(&mod_b64).unwrap();

        let mut even = modulus.clone();
        *even.last_mut().unwrap() &= !1;
        let mut leading_zero = modulus.clone();
        leading_zero[0] = 0;
        leading_zero[1] |= 1;
        let short = STANDARD.encode(&modulus[1..]);
        let cases = [
            "not base64 at all".to_string(),
            String::new(),
            mod_b64.trim_end_matches('=').to_string(), // unpadded
            format!(" {mod_b64}"),                     // whitespace
            short,                                     // 255 bytes
            STANDARD.encode(&even),
            STANDARD.encode(&leading_zero),
        ];
        for case in cases {
            assert!(
                encrypt_login_value(&case, &exp_b64, NONCE, "value").is_err(),
                "modulus case must be refused"
            );
        }
    }

    #[test]
    fn malformed_exponent_is_refused() {
        let (mod_b64, _) = page_key();
        let cases = [
            "",         // empty
            "AQAB ",    // whitespace / wrong length
            "AQAC",     // 65538: even
            "AQ==",     // 1: too small
            "Ag==",     // 2: even and too small
            "AAEAAQ==", // leading zero byte before 65537
            "AQAAAAAB", // 6 bytes: not small
            "AQAB\n",   // trailing newline
            "####",     // not base64
        ];
        for case in cases {
            assert!(
                encrypt_login_value(&mod_b64, case, NONCE, "value").is_err(),
                "exponent case must be refused"
            );
        }
    }

    #[test]
    fn malformed_nonce_is_refused() {
        let (mod_b64, exp_b64) = page_key();
        let cases = [
            "",
            "0123456789abcdef0123456789abcdef",  // lowercase
            "0123456789ABCDEF0123456789ABCDE",   // 31 chars
            "0123456789ABCDEF0123456789ABCDEF0", // 33 chars
            "0123456789ABCDEG0123456789ABCDEF",  // non-hex
            "0123456789ABCDEF 123456789ABCDEF",  // space
        ];
        for case in cases {
            assert!(
                encrypt_login_value(&mod_b64, &exp_b64, case, "value").is_err(),
                "nonce case must be refused"
            );
        }
    }

    #[test]
    fn errors_never_carry_key_nonce_or_value() {
        let (mod_b64, exp_b64) = page_key();
        let secret_value = "SENTINEL-VALUE-".repeat(20); // over the limit
        let err = encrypt_login_value(&mod_b64, &exp_b64, NONCE, &secret_value).unwrap_err();
        let text = err.to_string();
        assert!(!text.contains("SENTINEL"));
        assert!(!text.contains(NONCE));
        assert!(!text.contains(&mod_b64));

        let bad_nonce = "SENTINELNONCESENTINELNONCESENTIN";
        let err = encrypt_login_value(&mod_b64, &exp_b64, bad_nonce, "value").unwrap_err();
        assert!(!err.to_string().contains("SENTINEL"));
    }
}
