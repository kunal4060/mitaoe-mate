package mitaoemate.ui.system

import android.content.Context
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.provider.Settings as AndroidSettings
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner

@Composable
internal actual fun rememberSystemReducedMotion(): Boolean {
    val context = LocalContext.current
    var reduced by remember(context) { mutableStateOf(isReducedMotion(context)) }
    // Re-read on resume: the animator scale is changed in system Settings while
    // this app is backgrounded, and a plain remember(context) kept the stale
    // value until the process died — reduced motion appeared to do nothing.
    // Observe the setting itself too, as iOS observes its toggle: in
    // split-screen both apps stay resumed, so no ON_RESUME ever re-read it.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle, context) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) reduced = isReducedMotion(context)
        }
        lifecycle.addObserver(observer)
        val settingObserver = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) {
                reduced = isReducedMotion(context)
            }
        }
        val uri = AndroidSettings.Global.getUriFor(AndroidSettings.Global.ANIMATOR_DURATION_SCALE)
        val registered = runCatching {
            context.contentResolver.registerContentObserver(uri, false, settingObserver)
        }.isSuccess
        onDispose {
            lifecycle.removeObserver(observer)
            // Unregistering can itself throw if the resolver already dropped
            // the observer; that must not crash composition disposal.
            if (registered) runCatching { context.contentResolver.unregisterContentObserver(settingObserver) }
        }
    }
    return reduced
}

// Not == 0f: a NaN or negative scale (a corrupted/adb-written setting) also
// leaves animations effectively off, and == 0f read both as full motion.
private fun isReducedMotion(context: Context): Boolean = !(animatorScale(context) > 0f)

private fun animatorScale(context: Context): Float = runCatching {
    AndroidSettings.Global.getFloat(context.contentResolver, AndroidSettings.Global.ANIMATOR_DURATION_SCALE, 1f)
}.getOrDefault(1f)
