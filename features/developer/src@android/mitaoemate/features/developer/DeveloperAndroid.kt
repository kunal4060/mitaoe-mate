package mitaoemate.features.developer

import android.content.Intent
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import mitaoemate.data.VtopCookies
import mitaoemate.observability.StateDump

@Composable
internal actual fun rememberStateDumpAction(): () -> Unit {
    val context = LocalContext.current
    return remember(context) {
        { context.sendBroadcast(Intent(StateDump.ACTION).setPackage(context.packageName)) }
    }
}

internal actual fun clearWebViewCookies() = VtopCookies.clear()
