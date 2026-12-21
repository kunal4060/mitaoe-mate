package mitaoemate.features.developer

import kotlinx.coroutines.CancellationException
import mitaoemate.observability.Log
import mitaoemate.platform.AtomicFlag
import mitaoemate.platform.Platform
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

/** One export at a time: every export stages to the same `cache/share` file. */
private val sharing = AtomicFlag(false)

/**
 * Share the staged log export, debug builds only. [debugBuild] is the caller's
 * [isDebugBuild] read in composition (the check itself needs a composition on
 * Android), re-checked here so the export does not rely on every caller staying
 * behind [DeveloperGate]: a share tile moved out of the gate still refuses in
 * release instead of putting the log file on a share sheet. Internal, not
 * public: no screen outside this module has any business sharing logs.
 * True when the share sheet was handed the file.
 */
internal suspend fun shareLogs(
    debugBuild: Boolean,
    export: suspend () -> String? = ::exportLogsPath,
    share: (String) -> Boolean = { path -> Platform.actions.shareFile(path, "text/plain", "Share logs") },
): Boolean {
    if (!debugBuild) return false
    // A double tap would otherwise run two exports over the same staged file
    // and stack two share sheets; the second tap is simply dropped.
    if (!sharing.compareAndSet(expected = false, next = true)) return false
    try {
        val path = export() ?: return shareFailed()
        if (!share(path)) {
            Log.error("ui.inspector", "share failed")
            return shareFailed()
        }
        return true
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        // Callers launch this from a tap with no handler: an export/share
        // throw must read as "not shared", not crash the screen. Class only
        // in the log — exception text can carry paths, and this log is the
        // very file a later share hands out.
        Log.error("ui.inspector", "share failed: ${e::class.simpleName}")
        return shareFailed()
    } finally {
        sharing.set(false)
    }
}

internal expect suspend fun exportLogsPath(): String?

/**
 * Every caller launches this from a tap and ignores the Boolean, so a failed
 * export/share with no toast read as a dead tap. Not used for the release
 * refusal or the dropped second tap: the first is unreachable behind the
 * gate, and the second's share sheet is already on its way.
 */
private fun shareFailed(): Boolean {
    showToast("Couldn't share logs", "The log export failed. Try again.", tone = ToastTone.Error)
    return false
}
