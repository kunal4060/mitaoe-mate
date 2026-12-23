package mitaoemate.ui

import androidx.compose.runtime.*
import androidx.compose.ui.graphics.*
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import mitaoemate.core.AppPhase
import mitaoemate.core.SettingChange
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.demo
import mitaoemate.data.offMain
import mitaoemate.data.username
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.deleteFileIfExists
import mitaoemate.platform.fileExists
import mitaoemate.platform.filesDirPath
import mitaoemate.platform.withPlatformLock

// The demo account's username (mmate-core/src/demo.rs), as AccountScreen names it.
private const val DEMO_USERNAME = "DEMO2026"

object AvatarPhoto {
    internal const val SIZE = 256

    /**
     * Largest side ever decoded for a [SIZE]px avatar. Every decode path bounds to this
     * (downsampled, or rejected where the platform can't downsample), so a decompression
     * bomb — a tiny file claiming e.g. 30000x30000 — allocates at most ~1024x1024x4B
     * instead of gigabytes and an OOM kill.
     */
    internal const val MAX_DECODE_SIDE = 1024

    /** Encoded cap for the ERP photo and the saved avatar file; a real ID photo is far smaller. */
    internal const val MAX_SOURCE_BYTES = 16 * 1024 * 1024

    /** Base64 inflates by 4/3, plus slack for line wrapping; checked before decoding ERP's photo. */
    internal const val MAX_SOURCE_BASE64_CHARS = MAX_SOURCE_BYTES / 3 * 4 + MAX_SOURCE_BYTES / 16

    /** Power-of-two sample size bringing the largest side within [MAX_DECODE_SIDE] (BitmapFactory). */
    internal fun decodeSampleSize(width: Int, height: Int): Int {
        var sample = 1
        // Ceiling division: BitmapFactory rounds the decoded side up, so a
        // floor check let 2049px decode at sample 2 to 1025px, past the cap.
        val longest = maxOf(width, height).toLong()
        while ((longest + sample - 1) / sample > MAX_DECODE_SIDE) sample *= 2
        return sample
    }

    /**
     * Exact decode target (ImageDecoder), or null to decode as-is: the short side aims at
     * 2x [SIZE] for crop quality, but the long side is also capped, so an extreme-aspect
     * image (e.g. 100000x256) can't slip past a short-side-only scale.
     */
    internal fun decodeTargetSize(width: Int, height: Int): Pair<Int, Int>? {
        val factor = maxOf(maxOf(width, height).toDouble() / MAX_DECODE_SIDE, minOf(width, height).toDouble() / (SIZE * 2))
        if (factor <= 1.0) return null
        return maxOf(1, (width / factor).toInt()) to maxOf(1, (height / factor).toInt())
    }

    /**
     * Exactly a name the platform savers mint: `avatar-<millis>.webp` (Android) or
     * `avatar-<millis>.png` (iOS). Mirrors Rust's `is_avatar_name` in settings_rows.rs;
     * keep the two in step.
     */
    internal fun isAvatarName(name: String): Boolean {
        val rest = name.removePrefix("avatar-")
        if (rest == name) return false
        val millis = when {
            rest.endsWith(".webp") -> rest.removeSuffix(".webp")
            rest.endsWith(".png") -> rest.removeSuffix(".png")
            else -> return false
        }
        // 19 digits max, as in Rust: a longer run is not a minted name, and
        // accepting it here would let commitPath delete the previous photo
        // for a name Rust's set validation then drops.
        return millis.isNotEmpty() && millis.length <= 19 && millis.all { it in '0'..'9' }
    }

    /**
     * The confined avatar name inside a stored `avatarPath`, or null to drop it.
     * The stored form is the bare name under filesDir/Documents; a legacy/restored
     * absolute path reduces to its basename, and anything aimed elsewhere (e.g.
     * `files/settings.json`, which backup round-trips verbatim and a tampered value
     * could point at) yields null — so no read or delete ever follows the stored
     * string as a path. Rust confines at load/set too; this re-checks at use.
     */
    internal fun confinedName(path: String?): String? =
        path?.substringAfterLast('/')?.takeIf(::isAvatarName)

    /** [name] resolved under filesDir/Documents — the only place an avatar may live. */
    private fun avatarFile(name: String): String? = filesDirPath()?.let { "$it/$name" }

    private fun deleteAvatar(path: String?) {
        confinedName(path)?.let(::avatarFile)?.let { deleteFileIfExists(it) }
    }

    private val cacheLock = PlatformLock()
    private var cachedPath: String? = null
    // The owner the cached bitmap was decoded for: the name alone is not
    // identity — a reused minted name (restore, clock rollback) under a
    // different student must not serve the previous student's bitmap.
    private var cachedOwner: Owner? = null
    private var cachedBitmap: ImageBitmap? = null

    // Bumped by every clearCache: a decode that started before a remove/replace (or the
    // background memory trim) must not repopulate the cache when it lands afterwards —
    // peek would then resurrect the removed photo, or undo the trim.
    private var cacheGeneration = 0L

    internal fun peek(path: String): ImageBitmap? = withPlatformLock(cacheLock) {
        // Keyed by the confined name, not the stored string: a legacy absolute
        // path and the bare name are the same file, and keying by the raw
        // string missed the cache (and the gone-file clear below) whenever
        // the stored form changed between the two.
        if (cachedPath != null && cachedPath == confinedName(path) && cachedOwner == owner()) cachedBitmap else null
    }

    internal suspend fun load(path: String): ImageBitmap? {
        // Read only the confined file under filesDir/Documents, never the stored
        // string as a path.
        val name = confinedName(path) ?: return null
        val file = avatarFile(name) ?: return null
        // Captured before the decode: a bitmap decoded for this owner is
        // cached under them, so an account switch mid-decode cannot make
        // peek serve it to the next student under a reused name.
        val loadOwner = owner()
        // If the file is gone (sign-out deleted it, a restore dropped it)
        // the cached bitmap is a previous student's photo and must not be
        // served for a reused name.
        if (!withContext(Dispatchers.IO) { fileExists(file) }) {
            withPlatformLock(cacheLock) {
                if (cachedPath == name) {
                    cacheGeneration++
                    cachedPath = null
                    cachedOwner = null
                    cachedBitmap = null
                }
            }
            return null
        }
        peek(name)?.let { return it }
        val generation = withPlatformLock(cacheLock) { cacheGeneration }
        val decoded = withContext(Dispatchers.IO) { decodeImageFile(file) }
        // The account moved on mid-decode (sign-out, another student): this
        // bitmap is the previous owner's — neither serve nor cache it, or a
        // cache clear that already ran (path now null) is undone behind it.
        if (!loadOwner.sameAccount(owner())) return null
        // Cache only a real bitmap from the current generation: caching a null decode
        // (file momentarily missing) pinned initials until the path changed.
        if (decoded != null) {
            withPlatformLock(cacheLock) {
                if (cacheGeneration == generation) {
                    cachedPath = name
                    cachedOwner = loadOwner
                    cachedBitmap = decoded
                }
            }
        } else {
            // The file vanished or corrupted between the exists check and the
            // decode: a bitmap a concurrent load cached for this name in the
            // meantime is the deleted photo, and peek would keep serving it
            // until the next load's exists check happened to clear it.
            withPlatformLock(cacheLock) {
                if (cacheGeneration == generation && cachedPath == name) {
                    cacheGeneration++
                    cachedPath = null
                    cachedOwner = null
                    cachedBitmap = null
                }
            }
        }
        return decoded
    }

    fun clearCache() = withPlatformLock(cacheLock) {
        cacheGeneration++
        cachedPath = null
        cachedOwner = null
        cachedBitmap = null
    }

    /**
     * Which avatar change is current. Every new change (pick, ERP photo, remove)
     * bumps it, so a slow decode that finishes after the user removed the photo
     * — or picked a different one — is stale at commit time and must not
     * resurrect the removed photo or overwrite the newer pick.
     */
    private val generationLock = PlatformLock()
    private var generation = 0L

    /**
     * Who an avatar change belongs to, from one shell snapshot: the signed-in
     * account (both identity slices — the account username and the phase user
     * the shell provides as LocalUser) plus the student settings are kept for.
     * They differ exactly in demo preview, where the account is the demo user
     * but settings (and the avatar file) are still the saved student's.
     */
    private data class Owner(
        val username: String?,
        val localUser: String?,
        val demo: Boolean,
        val student: String?,
    ) {
        /** Demo preview over someone else's (or no) saved settings: not the avatar's owner. */
        val demoPreview: Boolean get() = demoPreviewFor(demo, username, localUser, student)

        fun sameAccount(other: Owner): Boolean =
            username != null && username.equals(other.username, ignoreCase = true) && demo == other.demo &&
                // The LocalUser slice must name the same identity too: it can
                // flip to DEMO2026 (preview entered) or back to the real
                // student while the account username and standing still lag,
                // and a change begun on one side of that flip must not land
                // on the other. Blank and missing both name nobody.
                sameIdentity(localUser, other.localUser) &&
                // The settings owner must be the same student too: a change
                // begun in demo preview (settings = the saved student) that
                // lands after the preview became the demo account's own
                // settings — or any student swap under one username — would
                // otherwise write one student's photo into another's settings.
                (student == null && other.student == null ||
                    student != null && student.equals(other.student, ignoreCase = true))
    }

    private var changeOwner: Owner? = null

    // The flow value, not the Compose view: a commit landing after Rust's
    // sign-out forget but before the main thread applies that view must
    // already see the signed-out account, or it resurrects the photo. The
    // phase user read here is the very slice the shell provides as
    // LocalUser (App.kt provides session.user), taken from the flow so the
    // commit-time guard sees it before composition applies it.
    private fun owner(): Owner {
        val view = AppStore.flow.value
        return Owner(view.account.username, phaseUser(view.phase), view.account.demo, view.settings.student)
    }

    /**
     * Serializes [commitPath] against [remove] and other commits. The token check
     * alone was not enough: a commit could pass the token check, then a remove bump
     * the generation and queue its `AvatarPath(null)` on the settings writer,
     * then the commit queue its name behind it — resurrecting the removed photo
     * (or an older pick over a newer one). Under this lock the check and the
     * write are one step: a remove that arrives mid-commit waits and its null
     * lands last; a commit queued behind a remove sees the bumped generation
     * and drops.
     */
    private val commitLock = Mutex()

    /** Trimmed identity equality, blank counting as nobody named. */
    private fun sameIdentity(a: String?, b: String?): Boolean {
        val left = a?.trim()?.takeIf { it.isNotEmpty() }
        val right = b?.trim()?.takeIf { it.isNotEmpty() }
        return left == null && right == null || left != null && left.equals(right, ignoreCase = true)
    }

    /**
     * Demo preview by guarded multi-identity (the canonical AccountIdentity
     * rule, as in SemesterSheet): the account username and the LocalUser
     * slice both judge who is signed in — DEMO2026 (trimmed, any case) named
     * in either is the demo account even before its standing flips to Demo,
     * so a preview entered over a real student's saved settings refuses
     * avatar changes from the first named slice, not only once the standing
     * catches up. Any real identity in either slice wins, so a real account
     * is never refused on a stale Demo standing or DEMO2026 lingering in the
     * other slice. Standing decides only when nobody is named (null/blank
     * in both). The demo account's own settings (the trimmed settings owner
     * is DEMO2026) are not a preview; a real student's — or nobody's — are,
     * which keeps the steady-state preview (Demo standing, demo identity,
     * real settings owner) refused exactly as before.
     */
    internal fun demoPreviewFor(
        demoStanding: Boolean,
        username: String?,
        localUser: String?,
        student: String?,
    ): Boolean {
        val identities = listOf(username, localUser)
            .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
        val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
            (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
        val ownSettings = student?.trim()?.equals(DEMO_USERNAME, ignoreCase = true) == true
        return demoAccount && !ownSettings
    }

    /** Demo preview over the saved student's settings: changes are refused. */
    internal fun isDemoPreview(): Boolean = owner().demoPreview

    /** Starts an avatar change and returns its token for [commitPath]. */
    internal fun beginChange(): Long = withPlatformLock(generationLock) {
        changeOwner = owner()
        ++generation
    }

    /**
     * The owner [token]'s change may still land for, or null when it is
     * superseded — or the account moved on while it decoded (sign-out,
     * another student, demo preview entered): the decode is NonCancellable,
     * so without the owner check a slow pick landed after the forget and
     * put the previous student's photo on the next account.
     */
    private fun currentOwner(token: Long): Owner? = withPlatformLock(generationLock) {
        val started = changeOwner
        owner().takeIf { generation == token && started != null && started.sameAccount(it) }
    }

    /**
     * Removes the avatar: the stored path is cleared first and the file deleted
     * only once that write has landed, so a failed write keeps a working photo
     * instead of a dangling path, and a process death mid-remove cannot leave
     * settings pointing at a deleted file. Bumping the generation first also
     * cancels any in-flight pick.
     */
    suspend fun remove() {
        // Demo preview keeps the saved student's settings and avatar file:
        // removing here would delete their photo, not the demo account's.
        // Refused before the generation bump, so it cannot cancel a real
        // pick still decoding underneath the preview either.
        if (owner().demoPreview) error("demo preview")
        val token = beginChange()
        // NonCancellable once tapped: leaving the screen while queued on
        // [commitLock] or on the settings writer must not silently keep the
        // photo the student just removed (the generation bump already
        // cancelled any in-flight pick either way).
        withContext(NonCancellable) {
            commitLock.withLock {
                // The account moved on while this queued: the forget already
                // cleared that student's photo, and the path now current is
                // the next student's — not this remove's to delete.
                val now = currentOwner(token) ?: return@withLock
                if (now.demoPreview) return@withLock
                // Read inside the lock: a commit that landed first is the
                // file to delete, not the one current at tap time.
                val previous = Settings.current.avatarPath
                if (previous == null) {
                    clearCache()
                    return@withLock
                }
                if (!Settings.apply(SettingChange.AvatarPath(null))) error("couldn't remove photo")
                clearCache()
                offMain("ui", "avatar delete") { deleteAvatar(previous) }
            }
        }
    }

    /**
     * Stores a just-saved avatar by its bare [name] (the platform savers mint
     * `avatar-<millis>.webp|.png` under filesDir/Documents) and deletes the previous
     * confined file. A non-name is refused outright, matching Rust's set validation.
     * The previous file is deleted only after the new path is durably stored:
     * deleting first (the old order) lost the old photo whenever the settings
     * write then failed or the process died, and orphaned the new file. A stale
     * [token] (a newer change superseded this one while it decoded) deletes the
     * just-minted file and cancels instead of committing.
     */
    internal suspend fun commitPath(name: String, token: Long) {
        if (!isAvatarName(name)) error("not an avatar name")
        // NonCancellable, as in [remove]: once the decode landed, leaving the
        // screen must not strand the commit half-applied. A superseded token
        // still cancels below — that CancellationException is the signal,
        // not the caller's.
        withContext(NonCancellable) {
            commitLock.withLock {
                val now = currentOwner(token)
                if (now == null) {
                    offMain("ui", "avatar delete") { deleteAvatar(name) }
                    throw CancellationException("avatar change superseded")
                }
                // Picked inside demo preview: committing would overwrite
                // (and delete) the saved student's real avatar underneath.
                if (now.demoPreview) {
                    offMain("ui", "avatar delete") { deleteAvatar(name) }
                    error("demo preview")
                }
                val previous = Settings.current.avatarPath
                // Clear before publishing, not after: apply() pushes the new
                // path to composition, and a load landing in between could
                // peek a stale bitmap cached under a reused name (the old
                // file deleted on sign-out, the name re-minted) and pin it
                // in produceState past the later clear.
                clearCache()
                if (!Settings.apply(SettingChange.AvatarPath(name))) {
                    offMain("ui", "avatar delete") { deleteAvatar(name) }
                    error("couldn't save photo")
                }
                previous?.takeIf { confinedName(it) != name }?.let { offMain("ui", "avatar delete") { deleteAvatar(it) } }
            }
        }
    }
}

/**
 * The user a phase names — the slice the shell provides as LocalUser
 * (`session.user` in App.kt); null while booting, failed or signed out.
 */
private fun phaseUser(phase: AppPhase): String? = when (phase) {
    AppPhase.Booting, is AppPhase.BootFailed, AppPhase.SignedOut -> null
    is AppPhase.LoadingAccount -> phase.user
    is AppPhase.InviteGate -> phase.user
    is AppPhase.PickingSemester -> phase.user
    is AppPhase.Onboarding -> phase.user
    is AppPhase.Ready -> phase.user
}

@Composable
fun rememberAvatarBitmap(): State<ImageBitmap?> {
    val view = AppStore.view
    val path = view.settings.avatarPath
    // Owner plus path, not path alone: an account switch that lands on the
    // same minted name (restore, clock rollback) changes neither the path
    // string nor a path-keyed producer, so the previous student's bitmap
    // stayed on the new account indefinitely. The LocalUser slice rides
    // along: it can flip identity while username, standing, settings owner
    // and path all still read the same.
    val key = listOf(view.account.username, view.account.demo, view.settings.student, phaseUser(view.phase)) to path
    // No path, no cached photo: sign-out deletes the file and clears the
    // path in Rust, but nothing cleared this cache, so the previous
    // student's bitmap stayed in memory (and could be peeked for a reused
    // name) until a trim or a new pick.
    LaunchedEffect(path) { if (path == null) AvatarPhoto.clearCache() }
    // produceState keeps its previous value while the producer for a new key
    // runs, so a bare produceState<ImageBitmap?> shows the previous account's
    // photo on the new account until the load lands. Tagging the result with
    // the owner+path it belongs to and only surfacing a match shows initials
    // instead of someone else's photo.
    val loaded = produceState<Pair<Pair<List<Any?>, String?>, ImageBitmap?>?>(null, key) {
        value = key to path?.let { AvatarPhoto.load(it) }
    }
    return remember(key, loaded) {
        derivedStateOf {
            // No peek fallback here: serving it before load()'s existence
            // and owner checks showed the previous student's cached bitmap
            // when a restored/re-minted path reused a deleted file's name.
            // load() peeks itself, after proving the file is still there;
            // initials show until then.
            loaded.value?.takeIf { it.first == key }?.second
        }
    }
}

internal expect fun decodeImageFile(path: String): ImageBitmap?

/**
 * Opens the system's photo picker; [onPick] gets what saves the photo, or null
 * when none was picked. The saver takes the [AvatarPhoto.beginChange] token so
 * a superseded pick cannot commit.
 */
@Composable
internal expect fun rememberAvatarPicker(onPick: (saveAvatar: (suspend (Long) -> Unit)?) -> Unit): () -> Unit

/** Saves ERP's photo (base64) as the avatar, under a [AvatarPhoto.beginChange] token. */
@Composable
internal expect fun rememberSaveErpAvatar(): suspend (String, Long) -> Unit

/**
 * Public wrapper over the internal ERP-photo seam for features outside design:
 * auto-applies ERP's photo (base64) as the avatar into an empty slot only,
 * beginning a fresh [AvatarPhoto.beginChange] token per call so a superseded
 * apply cannot commit over a newer pick/remove. A photo already set — picked
 * or previously applied — is never overwritten here; replacing it is the
 * avatar menu's explicit "Use ERP photo", which takes the internal seam.
 * All size/decode caps and owner/demo checks stay in the internal
 * save/commit path. The returned lambda is stable across recompositions
 * (callers key effects on it), always delegating to the latest platform saver.
 */
@Composable
fun rememberApplyErpPhoto(): suspend (String) -> Unit {
    val saveErpAvatar = rememberSaveErpAvatar()
    val currentSave by rememberUpdatedState(saveErpAvatar)
    val apply: suspend (String) -> Unit = remember {
        { base64 ->
            // Refused before beginChange, as in remove(): a demo-preview
            // apply must not bump the generation and cancel a real pick
            // still decoding underneath the preview, only to be refused
            // at commit anyway.
            if (AvatarPhoto.isDemoPreview()) error("demo preview")
            // Empty slot only, judged on the flow value (the caller's
            // hasAvatar reads the Compose view, which can lag a pick that
            // just landed), and likewise before beginChange so refusing
            // cannot cancel a pick still decoding into the empty slot —
            // that pick's token then supersedes this apply at commit if
            // the slot was empty here but the pick lands first.
            if (AppStore.flow.value.settings.avatarPath != null) error("avatar already set")
            currentSave(base64, AvatarPhoto.beginChange())
        }
    }
    return apply
}
