package mitaoemate.ui

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import mitaoemate.observability.Log

/**
 * Opens [intent], or shows a toast: some phones leave out a settings screen or a share target
 * that AOSP has. These stay on the main thread, as Android wants.
 *
 * (Clipboard/notification-permission helpers used to live here too; they duplicated
 * core's `Platform.actions` and had no callers, so they were removed rather than
 * left to drift from the live implementations.)
 */
fun Context.startSafely(intent: Intent, src: String): Boolean {
    // A non-Activity context (application/service, or a wrapper around one)
    // throws AndroidRuntimeException without NEW_TASK even when a handler
    // exists, and the toast below then falsely blamed the phone for having
    // nothing to open it with. Clone before flagging so a reused intent does
    // not silently gain new-task behaviour for later Activity launches.
    var base: Context = this
    // Bounded: a wrapper cycle (a baseContext chain that loops) would spin
    // here forever on the main thread instead of opening anything.
    var hops = 0
    while (base is ContextWrapper && base !is Activity && hops++ < 32) base = base.baseContext
    val toStart = if (base is Activity) intent else Intent(intent).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    return runCatching { startActivity(toStart) }
        .onFailure {
            Log.warn(src, "open failed: ${it::class.simpleName}", fields = mapOf("action" to intent.action.orEmpty()))
            // Only ActivityNotFound means nothing can open it; a
            // SecurityException (an OEM-guarded settings screen) or a
            // finishing activity must not blame the phone for lacking one.
            val detail = if (it is ActivityNotFoundException) "This phone has nothing to open it with." else "That didn't open. Try again."
            showToast("Couldn't open that", detail, tone = ToastTone.Error)
        }.isSuccess
}
