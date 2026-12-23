package mitaoemate.features.profile

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import kotlin.coroutines.cancellation.CancellationException
import mitaoemate.core.ErpProfilePhoto
import mitaoemate.data.coreFlow

/**
 * The signed-in student's own ERP profile photo (base64), fetched
 * through the FFI export `Core.fetchProfilePhoto`
 * (rust/mmate-ffi/src/profile_photo.rs) for the avatar seam in
 * design (`AvatarMenu(erpPhoto = …)` / `rememberApplyErpPhoto()`).
 *
 * Account binding is the whole point: the FFI record carries the
 * username it was fetched for, the fetched state is keyed by the
 * current username (an account switch drops the previous
 * student's photo before any new fetch lands), and
 * [erpPhotoApplies] re-checks identity at use. Demo and signed-out
 * accounts never fetch — the demo profile stays labelled demo
 * data with the initials placeholder, and a real photo can never
 * be pulled into it. Absent photo / failed fetch is the
 * placeholder too: the photo is decoration, never an error state.
 *
 * Applying the photo caches it in the existing account-owned
 * avatar file (design's `AvatarPhoto`: minted name under
 * filesDir/Documents, owner-checked commit); sign-out and
 * account switch already delete that file and clear the stored
 * path in Rust, so nothing here keeps a second copy. The base64
 * itself lives only in this composition state — never logged,
 * never persisted by this feature.
 */

/** Demo identity, as [profileDataSource] judges it. */
private fun isDemoIdentity(username: String?): Boolean =
    username?.trim().equals("DEMO2026", ignoreCase = true)

/**
 * Whether a fetched photo may be shown/applied for the account
 * now signed in: same student (trimmed, case-insensitive, as
 * account identity is compared elsewhere), real account, not
 * demo. Another student, signed-out and demo all refuse, so a
 * slow fetch landing after an account switch can never put the
 * previous student's photo on the next profile. Mirrors
 * `photo_belongs_to` in rust/mmate-ffi/src/profile_photo.rs.
 */
internal fun erpPhotoApplies(photoUsername: String?, currentUsername: String?, demo: Boolean): Boolean {
    if (demo || isDemoIdentity(photoUsername) || isDemoIdentity(currentUsername)) return false
    val photo = photoUsername?.trim().orEmpty()
    val current = currentUsername?.trim().orEmpty()
    return photo.isNotEmpty() && current.isNotEmpty() && photo.equals(current, ignoreCase = true)
}

/**
 * Auto-apply only into an empty avatar slot: a photo the student
 * picked themselves is never overwritten by the ERP one (the
 * menu still offers "Use ERP photo" explicitly). Once applied,
 * the avatar file is the cache — later visits show it without
 * re-applying.
 */
internal fun erpPhotoAutoApplies(
    photoUsername: String?,
    currentUsername: String?,
    demo: Boolean,
    hasAvatar: Boolean,
): Boolean = !hasAvatar && erpPhotoApplies(photoUsername, currentUsername, demo)

/** A fetched ERP photo still bound to the username it came for. */
internal data class BoundErpPhoto(val username: String, val base64: String)

/**
 * Fetch the current account's ERP photo, or null for the
 * initials placeholder. Keyed by [username]: switching accounts
 * resets the state synchronously, so the previous student's
 * photo is never even offered to the new profile while its own
 * fetch runs. The username binding travels with the base64 so
 * the apply site re-checks it ([erpPhotoAutoApplies]) instead of
 * trusting that this fetch was for whoever is signed in now.
 */
@Composable
internal fun rememberErpPhoto(username: String?, demo: Boolean): BoundErpPhoto? {
    var fetched by remember(username) { mutableStateOf<ErpProfilePhoto?>(null) }
    LaunchedEffect(username, demo) {
        fetched = null
        if (demo || username.isNullOrBlank() || isDemoIdentity(username)) return@LaunchedEffect
        fetched = try {
            coreFlow("profile.photo") { core, flow -> core.fetchProfilePhoto(flow) }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Throwable) {
            // Fail-soft decoration: placeholder, never an error
            // state and never the exception text (it could carry
            // ERP wording) in UI or logs.
            null
        }
    }
    return fetched
        ?.takeIf { erpPhotoApplies(it.username, username, demo) && it.base64.isNotBlank() }
        ?.let { BoundErpPhoto(it.username, it.base64) }
}
