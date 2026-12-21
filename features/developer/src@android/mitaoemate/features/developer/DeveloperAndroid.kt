package mitaoemate.features.developer

import android.content.Intent
import android.content.pm.ApplicationInfo
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import mitaoemate.data.VtopCookies
import mitaoemate.observability.StateDump
import mitaoemate.ui.showToast

@Composable
internal actual fun rememberStateDumpAction(): () -> Unit {
    val context = LocalContext.current
    return remember(context) {
        {
            context.sendBroadcast(Intent(StateDump.ACTION).setPackage(context.packageName))
            showToast("State dumped", "files/state.json")
        }
    }
}

internal actual fun clearWebViewCookies() = VtopCookies.clear()

@Composable
internal actual fun isDebugBuild(): Boolean {
    val context = LocalContext.current
    return remember(context) { context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0 }
}
