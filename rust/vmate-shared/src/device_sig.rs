//! Signed requests from a phone to the edge. Each install keeps an Ed25519
//! seed (32 bytes, base64url without padding) and sends, with every request:
//! `x-vm-device` (its id), `x-vm-time` (unix seconds) and `x-vm-sig`, the
//! signature over [`message`]. The edge checks it with WebCrypto in its
//! TypeScript copy (`backend/convex/lib/signed.ts`, `crypto.ts`), against `vectors/device_sig.json`.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

pub const DEVICE: &str = "x-vm-device";
pub const TIME: &str = "x-vm-time";
pub const SIG: &str = "x-vm-sig";

/// A new seed drawn from a caller-supplied random byte source, base64url.
/// For deterministic simulation and tests; production callers use [`generate_seed`].
pub fn generate_seed_with_rng(mut fill: impl FnMut(&mut [u8])) -> String {
    let mut seed = [0u8; 32];
    fill(&mut seed);
    URL_SAFE_NO_PAD.encode(seed)
}

/// A new seed, base64url. It stays on the phone.
// No key is better than a weak one: without the OS random source this
// aborts. Making it fallible changes the callers in vmate-core and vtop-engine.
#[allow(
    clippy::expect_used,
    reason = "no key is better than a weak one: abort without the OS random source"
)]
pub fn generate_seed() -> String {
    generate_seed_with_rng(|buf| getrandom::fill(buf).expect("the OS random source"))
}

// Keys and signatures are trimmed ASCII-only throughout: Unicode
// trimming would also strip U+00A0/U+FEFF, giving one key or signature
// several spellings a string-keyed dedup/replay check could miss.
fn signing_key(seed: &str) -> Option<SigningKey> {
    let bytes = URL_SAFE_NO_PAD.decode(seed.trim_ascii()).ok()?;
    Some(SigningKey::from_bytes(&<[u8; 32]>::try_from(bytes).ok()?))
}

/// The seed's public key (base64url), registered with the edge.
pub fn public_key(seed: &str) -> Option<String> {
    Some(URL_SAFE_NO_PAD.encode(signing_key(seed)?.verifying_key().as_bytes()))
}

/// The device id of `public` (a base64url key): `hex(sha256(key bytes))[..32]`, as the server
/// derives it, so it needs no lookup.
pub fn device_id(public: &str) -> Option<String> {
    // Only a real 32-byte key has an id: hashing a truncated or oversized
    // blob would mint an id no registered key can ever sign for. The same
    // holds for a blob that is not a curve point, a small-order point
    // (`verify_strict` refuses it for every message), or a non-canonical
    // encoding (`y >= p`, a second spelling of a point whose signatures
    // hash the canonical bytes): none can ever verify, so none gets an
    // id a registration could be bound to. The edge's TypeScript copy
    // must refuse the same keys.
    let key = URL_SAFE_NO_PAD.decode(public.trim_ascii()).ok()?;
    let key = <[u8; 32]>::try_from(key).ok()?;
    if !canonical_y(&key) {
        return None;
    }
    match VerifyingKey::from_bytes(&key) {
        Ok(key) if !key.is_weak() => {}
        _ => return None,
    }
    let mut id = hex::encode(Sha256::digest(key));
    id.truncate(32);
    Some(id)
}

/// What is signed: `vm1\n{METHOD}\n{path with query}\n{time}\n{hex sha256(body)}`.
/// The framing is only unambiguous when `method` and `path` carry no
/// CR/LF: `("A\nB", "C")` and `("A", "B\nC")` would sign the same
/// bytes. [`sign`] and [`verify`] refuse such fields.
pub fn message(method: &str, path: &str, time: i64, body: &[u8]) -> Vec<u8> {
    format!(
        "vm1\n{}\n{path}\n{time}\n{}",
        method.to_ascii_uppercase(),
        hex::encode(Sha256::digest(body))
    )
    .into_bytes()
}

/// Canonical `y < p = 2^255 - 19`, ignoring the x sign bit: as in
/// `mail_seal`'s check, `y >= p` exactly when the masked top byte is
/// 0x7f and the low bytes reach p's (`ed ff..ff`).
fn canonical_y(key: &[u8; 32]) -> bool {
    let top = key.get(31).copied().unwrap_or_default() & 0x7f;
    top < 0x7f
        || !(key.first().is_some_and(|byte| *byte >= 0xed)
            && key
                .get(1..31)
                .is_some_and(|bytes| bytes.iter().all(|byte| *byte == 0xff)))
}

fn framable(method: &str, path: &str) -> bool {
    !method.contains(['\r', '\n']) && !path.contains(['\r', '\n'])
}

/// `x-vm-sig` for a request; None for a malformed seed, or a method/path
/// carrying CR/LF (see [`message`]).
pub fn sign(seed: &str, method: &str, path: &str, time: i64, body: &[u8]) -> Option<String> {
    if !framable(method, path) {
        return None;
    }
    let key = signing_key(seed)?;
    Some(URL_SAFE_NO_PAD.encode(key.sign(&message(method, path, time, body)).to_bytes()))
}

/// Whether `sig` is `public`'s signature of the request.
pub fn verify(public: &str, sig: &str, method: &str, path: &str, time: i64, body: &[u8]) -> bool {
    if !framable(method, path) {
        return false;
    }
    // Canonical encodings only, for the key and for the signature's
    // `R`: decompression reduces `y mod p`, so a non-canonical
    // spelling is the same point under different bytes, and a custom
    // signer could mint a second accepted spelling of a key/signature
    // a string-keyed dedup or replay check would miss. Signatures
    // from `sign`/WebCrypto are canonical and unaffected.
    let key = URL_SAFE_NO_PAD
        .decode(public.trim_ascii())
        .ok()
        .and_then(|b| <[u8; 32]>::try_from(b).ok())
        .filter(canonical_y)
        .and_then(|b| VerifyingKey::from_bytes(&b).ok());
    let sig = URL_SAFE_NO_PAD
        .decode(sig.trim_ascii())
        .ok()
        .and_then(|b| <[u8; 64]>::try_from(b).ok())
        .filter(|b| b.first_chunk::<32>().is_some_and(canonical_y))
        .map(|b| Signature::from_bytes(&b));
    match (key, sig) {
        // Strict, not the cofactored `verify`: a small-order public key
        // (e.g. the identity) satisfies the plain equation for a forged
        // `R = [S]B` under any message, and a small-order `R` is likewise
        // malleable. Signatures from `sign`/WebCrypto are canonical and
        // unaffected.
        (Some(key), Some(sig)) => key
            .verify_strict(&message(method, path, time, body), &sig)
            .is_ok(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A request signed with a fixed seed, shared with the edge's
    /// `auth.test.ts`.
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Vector {
        seed: String,
        public: String,
        method: String,
        path: String,
        time: i64,
        body: String,
        message: String,
        sig: String,
        empty_body_sha256: String,
    }

    fn vector() -> Vector {
        serde_json::from_str(include_str!("../vectors/device_sig.json")).unwrap()
    }

    #[test]
    fn signs_and_verifies() {
        let seed = generate_seed();
        let public = public_key(&seed).unwrap();
        let sig = sign(
            &seed,
            "post",
            "/v1/mail-otp/inbox?x=1",
            1_800_000_000,
            b"{}",
        )
        .unwrap();
        assert!(verify(
            &public,
            &sig,
            "POST",
            "/v1/mail-otp/inbox?x=1",
            1_800_000_000,
            b"{}"
        ));
        assert!(!verify(
            &public,
            &sig,
            "POST",
            "/v1/mail-otp/inbox?x=1",
            1_800_000_000,
            b"{ }"
        ));
        assert!(!verify(
            &public,
            &sig,
            "POST",
            "/v1/mail-otp/inbox",
            1_800_000_000,
            b"{}"
        ));
        assert!(!verify(
            &public,
            &sig,
            "POST",
            "/v1/mail-otp/inbox?x=1",
            1_800_000_001,
            b"{}"
        ));
    }

    #[test]
    fn empty_body_hash() {
        let m = String::from_utf8(message("get", "/v1/events", 1, b"")).unwrap();
        assert!(m.ends_with(&vector().empty_body_sha256));
    }

    #[test]
    fn vector_matches_the_edge() {
        let v = vector();
        let sig = sign(&v.seed, &v.method, &v.path, v.time, v.body.as_bytes()).unwrap();
        assert_eq!(public_key(&v.seed).unwrap(), v.public);
        assert_eq!(sig, v.sig);
    }

    /// Known answers pinned before the dalek 3 / sha2 0.11 bump: RFC 8032 §7.1
    /// test 1, and the edge's vector checked by `verify` and as bytes.
    #[test]
    fn known_answers() {
        let rfc_seed = URL_SAFE_NO_PAD.encode(
            hex::decode("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
                .unwrap(),
        );
        let rfc = signing_key(&rfc_seed).unwrap();
        assert_eq!(
            hex::encode(rfc.verifying_key().as_bytes()),
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
        );
        assert_eq!(
            hex::encode(rfc.sign(b"").to_bytes()),
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
        );
        let v = vector();
        assert_eq!(
            message(&v.method.to_lowercase(), &v.path, v.time, v.body.as_bytes()),
            v.message.as_bytes()
        );
        let body = v.body.as_bytes();
        assert!(verify(&v.public, &v.sig, &v.method, &v.path, v.time, body));
        assert!(!verify(
            &v.public,
            &v.sig,
            &v.method,
            &v.path,
            v.time + 1,
            body
        ));
        assert_eq!(URL_SAFE_NO_PAD.decode(generate_seed()).unwrap().len(), 32);
    }

    /// The edge's `deviceIdFor`: sha256 of the raw key, not of its base64url text.
    #[test]
    fn device_id_hashes_the_key_bytes() {
        let key = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
        let public = URL_SAFE_NO_PAD.encode(hex::decode(key).unwrap());
        let id = device_id(&public).unwrap();
        assert_eq!(
            id,
            &hex::encode(Sha256::digest(hex::decode(key).unwrap()))[..32]
        );
        assert_eq!(device_id("not base64!"), None);
        // Anything but exactly 32 key bytes has no id.
        assert_eq!(device_id(""), None);
        assert_eq!(device_id(&URL_SAFE_NO_PAD.encode([0u8; 31])), None);
        assert_eq!(device_id(&URL_SAFE_NO_PAD.encode([0u8; 33])), None);
        // 32 bytes that can never verify get no id either: the identity
        // and all-zero small-order points, a non-canonical `y = p + 2`
        // spelling, and a `y` with no curve point at all is refused by
        // the same path (decompression fails inside `device_id`).
        let mut identity = [0u8; 32];
        identity[0] = 1;
        assert_eq!(device_id(&URL_SAFE_NO_PAD.encode(identity)), None);
        assert_eq!(device_id(&URL_SAFE_NO_PAD.encode([0u8; 32])), None);
        let mut non_canonical = [0xffu8; 32];
        non_canonical[0] = 0xef; // y = p + 2
        non_canonical[31] = 0x7f;
        assert_eq!(device_id(&URL_SAFE_NO_PAD.encode(non_canonical)), None);
        assert!(!canonical_y(&non_canonical));
        // `verify` refuses the non-canonical spelling too, and a
        // signature whose `R` carries it.
        let v = vector();
        assert!(!verify(
            &URL_SAFE_NO_PAD.encode(non_canonical),
            &v.sig,
            &v.method,
            &v.path,
            v.time,
            v.body.as_bytes()
        ));
        let mut bad_r = [0u8; 64];
        bad_r[..32].copy_from_slice(&non_canonical);
        assert!(!verify(
            &v.public,
            &URL_SAFE_NO_PAD.encode(bad_r),
            &v.method,
            &v.path,
            v.time,
            v.body.as_bytes()
        ));
    }

    #[test]
    fn cr_lf_in_method_or_path_is_not_signed_or_verified() {
        // ("A\nB", "C") and ("A", "B\nC") frame to the same message;
        // neither spelling may be signed or accepted.
        assert_eq!(message("A\nB", "C", 1, b""), message("A", "B\nC", 1, b""));
        let seed = generate_seed();
        let public = public_key(&seed).unwrap();
        assert_eq!(sign(&seed, "A\nB", "C", 1, b""), None);
        assert_eq!(sign(&seed, "A", "B\nC", 1, b""), None);
        assert_eq!(sign(&seed, "POST", "/x\r", 1, b""), None);
        let sig = sign(&seed, "POST", "/x", 1, b"").unwrap();
        assert!(!verify(&public, &sig, "POST\n/x", "", 1, b""));
        assert!(!verify(&public, &sig, "POST", "/x\n", 1, b""));
    }

    /// The identity public key with `R = [S]B` (`S = 1`, `R` the basepoint)
    /// satisfies the plain verification equation for every message; strict
    /// verification must still refuse it.
    #[test]
    fn small_order_public_key_cannot_forge() {
        let mut identity = [0u8; 32];
        identity[0] = 1;
        let mut sig = vec![0x66u8; 64];
        sig[0] = 0x58; // R = basepoint, compressed
        sig[32] = 1; // S = 1, little-endian
        for byte in sig.iter_mut().skip(33) {
            *byte = 0;
        }
        assert!(!verify(
            &URL_SAFE_NO_PAD.encode(identity),
            &URL_SAFE_NO_PAD.encode(sig),
            "POST",
            "/v1/devices/register",
            1_800_000_000,
            b"{}"
        ));
    }

    #[test]
    fn unicode_wrapped_spellings_are_not_accepted() {
        let v = vector();
        assert_eq!(public_key(&format!("\u{a0}{}", v.seed)), None);
        assert_eq!(device_id(&format!("\u{feff}{}", v.public)), None);
        assert!(!verify(
            &v.public,
            &format!("\u{a0}{}", v.sig),
            &v.method,
            &v.path,
            v.time,
            v.body.as_bytes()
        ));
        // ASCII padding around a stored value still works.
        assert_eq!(public_key(&format!(" {} ", v.seed)).unwrap(), v.public);
    }

    #[test]
    fn generate_seed_with_rng_is_deterministic() {
        let fill = |mut state: u64| {
            move |buf: &mut [u8]| {
                for byte in buf.iter_mut() {
                    state = state
                        .wrapping_mul(6_364_136_223_846_793_005)
                        .wrapping_add(1);
                    *byte = (state >> 56) as u8;
                }
            }
        };
        let a = generate_seed_with_rng(fill(42));
        let b = generate_seed_with_rng(fill(42));
        let c = generate_seed_with_rng(fill(43));
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(public_key(&a), public_key(&b));
        assert_ne!(public_key(&a), public_key(&c));
        assert_eq!(URL_SAFE_NO_PAD.decode(&a).unwrap().len(), 32);
    }
}
