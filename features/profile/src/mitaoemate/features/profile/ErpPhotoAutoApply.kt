package mitaoemate.features.profile

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import kotlinx.coroutines.launch
import mitaoemate.core.Profile
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.attempt
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.ui.AvatarPhoto

// The demo account's username (vmate-core/src/demo.rs), as DemoDataLabel's
// account check and AvatarPhoto's owner check name it.
private const val DEMO_USERNAME = "DEMO2026"

/** What one synced profile means for the avatar; see [erpPhotoAutoApplyDecision]. */
internal enum class ErpPhotoAutoApplyDecision {
    /** Hand the ERP photo bytes to the avatar seam. */
    Apply,

    /**
     * No photo arrived with the sync: the initials placeholder stands. This
     * is also the state until the real photo element is confirmed
     * (docs/REAL-STRUCTURE-ASSUMPTIONS.md section 26): sync delivers no
     * bytes, so nothing is fetched, guessed, or shown as the student.
     */
    Placeholder,

    /** Demo account/preview: never write a photo over the saved student's. */
    RefusedDemo,

    /** No signed-in account owns an avatar right now. */
    RefusedSignedOut,

    /**
     * An avatar is already set (picked, or applied by an earlier sync).
     * Auto-apply never overwrites it: with no marker telling an ERP-applied
     * avatar from a picked one, overwriting would fight the student's own
     * choice on every sync. Sign-out teardown clears the path, so the next
     * sign-in's sync applies again.
     */
    AvatarAlreadySet,

    /** This account's photo was already attempted this process; no retry loop. */
    AlreadyAttempted,
}

/**
 * A process-local fingerprint of the ERP photo (base64), or null when sync
 * delivered none. Whitespace is ignored, so a re-wrapped copy of the same
 * photo is the same fingerprint and is not re-applied. The fingerprint is
 * only ever held in memory: the photo itself is never logged, recorded, or
 * persisted by this wiring — the avatar seam owns the one app-private file.
 */
internal fun erpPhotoFingerprint(photo: String?): Long? {
    if (photo.isNullOrBlank()) return null
    // FNV-1a 64 over the non-whitespace characters, length mixed in last.
    var hash = -3750763034362895579L
    var length = 0L
    for (char in photo) {
        if (char.isWhitespace()) continue
        hash = (hash xor char.code.toLong()) * 1099511628211L
        length++
    }
    if (length == 0L) return null
    return (hash xor length) * 1099511628211L
}

/**
 * The auto-apply gate for one synced profile, judged from plain values so
 * the whole matrix is unit-tested without Compose. Order matters: account
 * refusals first (a demo/signed-out state must not even look at the photo),
 * then the placeholder, then the student's existing avatar, then the
 * once-per-process attempt.
 */
internal fun erpPhotoAutoApplyDecision(
    username: String?,
    demo: Boolean,
    fingerprint: Long?,
    hasAvatar: Boolean,
    alreadyAttempted: Boolean,
): ErpPhotoAutoApplyDecision = when {
    username.isNullOrBlank() -> ErpPhotoAutoApplyDecision.RefusedSignedOut
    // The demo username refuses even if the standing flag lags it, matching
    // the account screens' demo check.
    demo || username.equals(DEMO_USERNAME, ignoreCase = true) -> ErpPhotoAutoApplyDecision.RefusedDemo
    fingerprint == null -> ErpPhotoAutoApplyDecision.Placeholder
    hasAvatar -> ErpPhotoAutoApplyDecision.AvatarAlreadySet
    alreadyAttempted -> ErpPhotoAutoApplyDecision.AlreadyAttempted
    else -> ErpPhotoAutoApplyDecision.Apply
}

/**
 * Process-lifetime attempt/teardown state for auto-apply. In memory only:
 * nothing here is written to disk, and sign-out/demo/account-switch forgets
 * the previous student so their attempt can never block — or leak into —
 * the next account. Main-thread only (the composable and the AppScope
 * watcher both run there).
 */
internal class ErpPhotoAutoApplyGate {
    private val attempted = mutableSetOf<Pair<String, Long>>()
    private var observedUsername: String? = null

    fun alreadyAttempted(username: String, fingerprint: Long): Boolean =
        (username.lowercase() to fingerprint) in attempted

    fun markAttempted(username: String, fingerprint: Long) {
        attempted += username.lowercase() to fingerprint
    }

    /** Forgets one student's attempts (their sign-out/switch teardown). */
    fun forget(username: String) {
        attempted.removeAll { it.first == username.lowercase() }
    }

    /**
     * Feeds one account observation; returns true when it tore the previous
     * student down (signed out, demo entered, or a different student signed
     * in), so the caller also drops the cached avatar bitmap. Repeating the
     * same account is not a teardown. The file/path themselves are Rust
     * teardown's job; this only forgets the attempt state that would
     * otherwise stop the next sign-in's sync from applying again.
     */
    fun observeAccount(username: String?, demo: Boolean): Boolean {
        val previous = observedUsername
        val current = username?.takeIf { it.isNotBlank() && !demo && !it.equals(DEMO_USERNAME, ignoreCase = true) }
        observedUsername = current
        if (previous == null || previous.equals(current, ignoreCase = true)) return false
        forget(previous)
        return true
    }
}

private object ErpPhotoAutoApplyState {
    val gate = ErpPhotoAutoApplyGate()
    private var watching = false

    /**
     * Watches the shell account for the life of the process, once started:
     * sign-out usually unmounts the profile screen before any effect there
     * could see the signed-out account, so teardown cannot live in the
     * composition alone. Idempotent; the gate itself decides what counts
     * as a teardown.
     */
    fun ensureWatching() {
        if (watching) return
        watching = true
        AppScope.launch {
            AppStore.flow.collect { view ->
                if (gate.observeAccount(view.account.username, view.account.demo)) {
                    AvatarPhoto.clearCache()
                }
            }
        }
    }
}

/**
 * Auto-applies the student's ERP photo after a profile sync: [synced] is
 * true only once the page is Ready and idle (a fetch landed), never for a
 * cached page still refreshing or a stale one whose refresh failed.
 * [profile]'s photo is the base64 bytes sync delivered live; absent bytes
 * keep the initials placeholder (see [ErpPhotoAutoApplyDecision.Placeholder]).
 *
 * [applyErpPhoto] is the design module's avatar seam — the same save the
 * avatar menu's "Use ERP photo" runs, with its size/decode caps, owner and
 * demo checks, and generation token. It is injected because that seam
 * (`rememberSaveErpAvatar` + `AvatarPhoto.beginChange`) is currently
 * `internal` to design and unreachable from this feature; until design
 * exposes a public wrapper (`suspend (String) -> Unit` over base64), the
 * caller passes null and the placeholder stands, exactly as it does until
 * the real photo element is confirmed. Nothing here downloads a photo or
 * records one: the bytes go straight to the seam, and logs carry no photo,
 * fingerprint, or username.
 */
@Composable
internal fun ErpPhotoAutoApply(
    profile: Profile,
    synced: Boolean,
    applyErpPhoto: (suspend (String) -> Unit)? = null,
) {
    val account = AppStore.view.account
    val username = account.username
    val demo = account.demo
    val photo: String? = profile.photo
    val fingerprint = erpPhotoFingerprint(photo)
    val hasAvatar = Settings.current.avatarPath != null
    LaunchedEffect(username, demo, fingerprint, hasAvatar, synced, applyErpPhoto) {
        ErpPhotoAutoApplyState.ensureWatching()
        val gate = ErpPhotoAutoApplyState.gate
        if (gate.observeAccount(username, demo)) AvatarPhoto.clearCache()
        if (!synced) return@LaunchedEffect
        val decision = erpPhotoAutoApplyDecision(
            username = username,
            demo = demo,
            fingerprint = fingerprint,
            hasAvatar = hasAvatar,
            alreadyAttempted = username != null && fingerprint != null && gate.alreadyAttempted(username, fingerprint),
        )
        if (decision != ErpPhotoAutoApplyDecision.Apply) return@LaunchedEffect
        // Apply implies a signed-in non-demo username and delivered bytes.
        val owner = username ?: return@LaunchedEffect
        val bytes = photo?.takeIf { it.isNotBlank() } ?: return@LaunchedEffect
        if (applyErpPhoto == null) {
            // Armed but unbound (see KDoc): placeholder stands, said once
            // per distinct synced state instead of silently never applying.
            Log.warn("ui.profile", "erp photo synced but avatar seam not exposed; placeholder stands")
            return@LaunchedEffect
        }
        // Marked before the save: a recomposition or a second sync of the
        // same photo must not fire the seam twice, and a failed save is
        // not retried until the photo or account changes.
        gate.markAttempted(owner, fingerprint ?: return@LaunchedEffect)
        attempt {
            flow("profile.photo.auto") { id ->
                applyErpPhoto(bytes)
                Log.info("ui.profile", "photo auto-applied from ERP", id)
            }
        }.onFailure {
            // Background work: no toast, the initials placeholder stands and
            // the menu's manual "Use ERP photo" remains available.
            Log.warn("ui.profile", "erp photo auto-apply failed: ${it::class.simpleName}")
        }
    }
}
