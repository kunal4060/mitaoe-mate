package mitaoemate.ui

import android.content.Context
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
fun Context.startSafely(intent: Intent, src: String): Boolean = runCatching { startActivity(intent) }
    .onFailure {
        Log.warn(src, "open failed: ${it::class.simpleName}", fields = mapOf("action" to intent.action.orEmpty()))
        showToast("Couldn't open that", "This phone has nothing to open it with.", tone = ToastTone.Error)
    }.isSuccess
