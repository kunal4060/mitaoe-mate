package mitaoemate.features.developer

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import mitaoemate.data.VtopCookies
import mitaoemate.observability.StateDump
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

@Composable
internal actual fun rememberStateDumpAction(): () -> Unit {
    val context = LocalContext.current
    return remember(context) { { requestStateDump(context) } }
}

private fun requestStateDump(context: Context) {
    // Re-checked here, not only behind DeveloperGate (as shareLogs
    // re-checks): the receiver registers only in debuggable builds, so in
    // release this broadcast went nowhere while the toast below still
    // claimed a dump was requested.
    if (context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return
    // A throwing broadcast (dead context, OEM restriction) crashed
    // the tap handler; report it instead of claiming a request.
    val sent = try {
        context.sendBroadcast(Intent(StateDump.ACTION).setPackage(context.packageName))
        true
    } catch (_: Exception) {
        false
    }
    if (!sent) {
        showToast("State dump failed", "Couldn't request the dump.", tone = ToastTone.Error)
    } else {
        // Requested, not dumped: the receiver writes on its own thread
        // and can still fail, so claiming the file exists here was a lie
        // the moment the write threw (its log line is the confirmation).
        showToast("State dump requested", "Writing files/state.json…")
    }
}

internal actual fun clearWebViewCookies() = VtopCookies.clear()

@Composable
internal actual fun isDebugBuild(): Boolean {
    val context = LocalContext.current
    return remember(context) { context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0 }
}
