//! The signed-in student's own ERP profile photo, for the profile
//! screen (Kunal, 23 Dec 2026: after login the app shows the
//! student's ERP photo with the rest of their data).
//!
//! Shape: base64, because that is the seam the Kotlin avatar path
//! already speaks (`AvatarMenu(erpPhoto = …)` /
//! `rememberApplyErpPhoto()` in design, under `AvatarPhoto`'s
//! size/decode caps and owner/demo commit guards). The photo is
//! bound to the username it was fetched for, so the UI can refuse
//! it after an account switch instead of showing one student's
//! photo on another's profile. The src it came from never crosses
//! this boundary (it may be session-shaped; see
//! `erp_client::ErpClient::fetch_profile_photo`), and `Debug`
//! shows lengths only, never the image.
//!
//! Cache/sign-out: applying the photo lands it in the existing
//! account-owned avatar file (`avatar-<millis>.webp|.png` under
//! filesDir/Documents, `settings.avatar_path`, owner-checked at
//! commit in design's `AvatarPhoto`). Sign-out / another student
//! signing in already deletes that file and clears the path
//! (`forget_student` in mmate-core, plus the platform avatar
//! sweep), so no second cache namespace is invented here.
//!
//! Core seam (landed): `mmate_core::Core::fetch_profile_photo`
//! owns the session, holds the profile page HTML in memory and
//! calls `erp_client::ErpClient::fetch_profile_photo` fail-soft;
//! this module only gates identity, converts bytes and re-checks
//! ownership before answering.

use erp_client::ProfilePhoto;
use mmate_domain::policy::problem::CoreError;

use crate::Core;

/// The demo account's username (mmate-core/src/demo.rs). The demo
/// account never has an ERP photo: its profile is labelled demo
/// data with the initials placeholder.
const DEMO_USERNAME: &str = "DEMO2026";

/// Encoded cap, mirroring design's `AvatarPhoto.MAX_SOURCE_BYTES`:
/// a real ID photo is far smaller, and anything bigger is refused
/// before base64 inflates it across the boundary. (erp-client
/// already caps the download while streaming; this is the
/// boundary re-check.)
const MAX_PHOTO_BYTES: usize = 16 * 1024 * 1024;

/// One student's ERP profile photo, bound to their username.
/// `base64` is the raster bytes base64-encoded for the Kotlin
/// avatar seam; `content_type` is the magic-byte-sniffed type,
/// never the server's claim. Never log either field.
#[derive(Clone, PartialEq, Eq)]
#[boltffi::data]
pub struct ErpProfilePhoto {
    pub username: String,
    pub base64: String,
    pub content_type: Option<String>,
}

impl std::fmt::Debug for ErpProfilePhoto {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Username and image stay out: lengths only.
        f.debug_struct("ErpProfilePhoto")
            .field("username_len", &self.username.chars().count())
            .field("base64_len", &self.base64.len())
            .field("content_type", &self.content_type)
            .finish()
    }
}

/// Whether `username` may have an ERP photo at all: a real,
/// non-blank, non-demo identity. Signed-out (`None` upstream) and
/// demo never fetch, never apply, never display.
fn photo_identity(username: &str) -> Option<&str> {
    let username = username.trim();
    if username.is_empty() || username.eq_ignore_ascii_case(DEMO_USERNAME) {
        None
    } else {
        Some(username)
    }
}

/// Whether a fetched photo may be shown/applied for the account
/// now signed in: same student (case-insensitive, as account
/// identity is compared everywhere else), real account, not demo.
/// Anything else — signed out, demo, another student — refuses,
/// so a slow fetch landing after an account switch can never put
/// the previous student's photo on the next profile.
pub(crate) fn photo_belongs_to(
    photo_username: &str,
    current_username: Option<&str>,
    demo: bool,
) -> bool {
    if demo {
        return false;
    }
    match (photo_identity(photo_username), current_username) {
        (Some(photo), Some(current)) => {
            photo_identity(current).is_some_and(|current| photo.eq_ignore_ascii_case(current))
        }
        _ => false,
    }
}

/// Magic-byte sniff for the raster formats an ID photo can be,
/// mirroring erp-client's: SVG is script-bearing and never an
/// avatar, and an HTML error page must not reach avatar storage
/// even if a future core path hands one over.
fn raster_content_type(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice()) {
        Some("image/webp")
    } else {
        None
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding, for the Kotlin avatar seam.
/// Hand-rolled: this crate has no base64 dependency and the
/// alphabet/padding rules are pinned by the tests below.
fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk.first().copied().unwrap_or(0));
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        let pick = |shift: u32| {
            char::from(
                BASE64
                    .get(((n >> shift) & 0x3F) as usize)
                    .copied()
                    .unwrap_or(b'A'),
            )
        };
        out.push(pick(18));
        out.push(pick(12));
        out.push(if chunk.len() > 1 { pick(6) } else { '=' });
        out.push(if chunk.len() > 2 { pick(0) } else { '=' });
    }
    out
}

/// erp-client photo bytes → the FFI record for `username`, or
/// `None` (placeholder) for a demo/blank identity, empty or
/// oversized bytes, or non-raster bytes. The sniffed type wins
/// over whatever the server claimed.
pub(crate) fn photo_for_account(username: &str, photo: ProfilePhoto) -> Option<ErpProfilePhoto> {
    let username = photo_identity(username)?;
    if photo.bytes.is_empty() || photo.bytes.len() > MAX_PHOTO_BYTES {
        return None;
    }
    let content_type = raster_content_type(&photo.bytes)?;
    Some(ErpProfilePhoto {
        username: username.to_string(),
        base64: base64_encode(&photo.bytes),
        content_type: Some(content_type.to_string()),
    })
}

#[boltffi::export]
impl Core {
    /// The signed-in student's own ERP profile photo, or `None`
    /// for the initials placeholder: signed out, demo account, no
    /// photo candidate on the ERP profile page, or any fail-soft
    /// fetch refusal (photo is decoration, never a sync failure —
    /// see `erp_client::ErpClient::fetch_profile_photo`).
    pub async fn fetch_profile_photo(
        &self,
        flow: String,
    ) -> Result<Option<ErpProfilePhoto>, CoreError> {
        // Identity gate first: signed-out and demo accounts never
        // fetch a photo. `signed_in_user` also answers `None`
        // during demo preview, so a preview over a saved student
        // cannot pull their photo into the demo profile either.
        let Some(username) = self.0.signed_in_user(flow.clone()) else {
            return Ok(None);
        };
        if photo_identity(&username).is_none() {
            return Ok(None);
        }
        let Some(photo) = self.0.fetch_profile_photo(flow.clone()).await? else {
            return Ok(None);
        };
        // The account may have switched while ERP answered: the
        // photo is answered only for the student it was fetched
        // for, still signed in now.
        let current = self.0.signed_in_user(flow);
        if !photo_belongs_to(&username, current.as_deref(), false) {
            return Ok(None);
        }
        Ok(photo_for_account(&username, photo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic fixture only: JPEG magic + filler, no real photo.
    fn synthetic_jpeg() -> ProfilePhoto {
        ProfilePhoto {
            bytes: vec![0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3],
            content_type: Some("image/png".to_string()),
        }
    }

    #[test]
    fn real_student_photo_crosses_bound_to_username() {
        let photo = photo_for_account(" student1 ", synthetic_jpeg()).expect("photo");
        assert_eq!(photo.username, "student1");
        // Sniffed type wins over the server's claim.
        assert_eq!(photo.content_type.as_deref(), Some("image/jpeg"));
        assert_eq!(
            photo.base64,
            base64_encode(&[0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3])
        );
        // Debug carries no image and no username.
        let shown = format!("{photo:?}");
        assert!(!shown.contains("student1"), "{shown}");
        assert!(!shown.contains(&photo.base64), "{shown}");
    }

    #[test]
    fn demo_blank_and_non_raster_are_placeholder() {
        assert!(photo_for_account("DEMO2026", synthetic_jpeg()).is_none());
        assert!(photo_for_account(" demo2026 ", synthetic_jpeg()).is_none());
        assert!(photo_for_account("", synthetic_jpeg()).is_none());
        assert!(photo_for_account("  ", synthetic_jpeg()).is_none());
        // HTML error page / SVG never becomes an avatar.
        for bytes in [b"<html>nope</html>".to_vec(), b"<svg onload=x>".to_vec()] {
            assert!(
                photo_for_account(
                    "student1",
                    ProfilePhoto {
                        bytes,
                        content_type: Some("image/jpeg".to_string()),
                    },
                )
                .is_none()
            );
        }
        assert!(
            photo_for_account(
                "student1",
                ProfilePhoto {
                    bytes: Vec::new(),
                    content_type: None,
                },
            )
            .is_none()
        );
    }

    #[test]
    fn oversized_photo_is_refused_before_encoding() {
        let mut bytes = vec![0xFF, 0xD8, 0xFF];
        bytes.resize(MAX_PHOTO_BYTES + 1, 0);
        assert!(
            photo_for_account(
                "student1",
                ProfilePhoto {
                    bytes,
                    content_type: None,
                },
            )
            .is_none()
        );
    }

    #[test]
    fn photo_only_belongs_to_the_same_real_account() {
        assert!(photo_belongs_to("student1", Some("student1"), false));
        assert!(photo_belongs_to("Student1", Some(" student1 "), false));
        // Another student, signed out, and demo all refuse: a fetch
        // landing after an account switch shows initials, never
        // the previous student's photo.
        assert!(!photo_belongs_to("student1", Some("student2"), false));
        assert!(!photo_belongs_to("student1", None, false));
        assert!(!photo_belongs_to("student1", Some("student1"), true));
        assert!(!photo_belongs_to("DEMO2026", Some("DEMO2026"), false));
        assert!(!photo_belongs_to("student1", Some("DEMO2026"), false));
    }

    #[test]
    fn base64_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"f"), "Zg==");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
        assert_eq!(base64_encode(b"foo"), "Zm9v");
        assert_eq!(base64_encode(b"foob"), "Zm9vYg==");
        assert_eq!(base64_encode(b"fooba"), "Zm9vYmE=");
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
    }
}
