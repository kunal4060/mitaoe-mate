package mitaoemate.features.settings

import android.Manifest
import android.app.Activity
import android.content.ComponentName
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Build
import android.provider.Settings as AndroidSettings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.StyleRes
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.dp
import mitaoemate.data.offMain
import mitaoemate.ui.startSafely

@Composable
internal actual fun rememberNotificationPermissionRequester(
    api33Only: Boolean,
    onResult: (Boolean) -> Unit,
): () -> Unit {
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission(), onResult)
    // The direct callback below must be the latest one, like the launcher's:
    // a captured first onResult would refresh through a stale env.
    val currentOnResult by rememberUpdatedState(onResult)
    return remember(launcher, api33Only) {
        {
            // Before API 33 POST_NOTIFICATIONS does not exist: launching the
            // request reports denied for a permission notifications never
            // needed, and api33Only skipped the callback entirely, stranding
            // callers waiting on it to refresh. Notifications post by
            // default there, so answer true without a prompt.
            if (Build.VERSION.SDK_INT >= 33) {
                launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
            } else {
                currentOnResult(true)
            }
        }
    }
}

internal actual fun appIconChoices(): List<AppIcon> = AppIcon.entries

private fun AppIcon.component(context: Context) = ComponentName(context, "mitaoemate.Icon$name")

private fun AppIcon.enabledSetting(context: Context): Int =
    context.packageManager.getComponentEnabledSetting(component(context))

// Yellow is the manifest-default alias (android:enabled="true"), so DEFAULT
// means launcher-visible for it and hidden for every other icon. Treating
// DEFAULT as disabled for all let applyAppIcon verify success while a failed
// Yellow disable left two launcher icons behind.
private fun AppIcon.effectivelyEnabled(context: Context): Boolean {
    val state = enabledSetting(context)
    return state == PackageManager.COMPONENT_ENABLED_STATE_ENABLED ||
        (state == PackageManager.COMPONENT_ENABLED_STATE_DEFAULT && this == AppIcon.Yellow)
}

suspend fun currentAppIcon(context: Context): AppIcon = offMain("ui.settings", "icon read") {
    // An explicitly enabled icon wins over the manifest-default Yellow: a
    // process death mid-apply can leave both visible, and the explicit one
    // is the icon the student last chose.
    AppIcon.entries.firstOrNull {
        it.enabledSetting(context) == PackageManager.COMPONENT_ENABLED_STATE_ENABLED
    } ?: AppIcon.entries.firstOrNull { it.effectivelyEnabled(context) }
} ?: AppIcon.Yellow

suspend fun applyAppIcon(context: Context, icon: AppIcon, splashStyle: (AppIcon) -> Int): Boolean {
    val applied = offMain("ui.settings", "icon set") {
        val pm = context.packageManager
        // The new one first, so the app always has a launcher entry. If this
        // throws, nothing else has changed and the old icon stays the only one.
        pm.setComponentEnabledSetting(icon.component(context), PackageManager.COMPONENT_ENABLED_STATE_ENABLED, PackageManager.DONT_KILL_APP)
        // Disable the rest one by one: a single failure must not stop the
        // remaining disables and leave several launcher icons behind.
        (AppIcon.entries - icon).forEach {
            runCatching {
                pm.setComponentEnabledSetting(it.component(context), PackageManager.COMPONENT_ENABLED_STATE_DISABLED, PackageManager.DONT_KILL_APP)
            }
        }
        // Report only the verified end state, not "no exception": the caller
        // reverts its selection and toasts on false.
        AppIcon.entries.all { it.effectivelyEnabled(context) == (it == icon) }
    } ?: return false
    if (!applied) return false
    generateSequence(context) { (it as? ContextWrapper)?.baseContext }
        .filterIsInstance<Activity>()
        .firstOrNull()
        // The icon already applied and verified above; a splash-style lookup
        // throwing here must not turn that success into a crash/false.
        ?.let { runCatching { syncAppIconSplash(it, splashStyle(icon)) } }
    return true
}

/**
 * Puts [splash] behind the splash badge from the next start on (Android keeps it).
 * API 33+; older phones keep the yellow.
 */
fun syncAppIconSplash(activity: Activity, @StyleRes splash: Int) {
    if (Build.VERSION.SDK_INT >= 33) runCatching { activity.splashScreen.setSplashScreenTheme(splash) }
}

@Composable
internal actual fun rememberCurrentAppIcon(): AppIcon? {
    val context = LocalContext.current
    var icon by remember { mutableStateOf<AppIcon?>(null) }
    LaunchedEffect(context) { icon = currentAppIcon(context) }
    return icon
}

@Composable
internal actual fun rememberAppIconApplier(splashStyle: (AppIcon) -> Int): suspend (AppIcon) -> Boolean {
    val context = LocalContext.current
    return remember(context, splashStyle) { { icon -> applyAppIcon(context, icon, splashStyle) } }
}

@Composable
internal actual fun AppIconForeground(lightBadge: Boolean, foregroundRes: Int, foregroundLightRes: Int) {
    val res = if (lightBadge) foregroundLightRes else foregroundRes
    if (res != 0) {
        Image(painterResource(res), null, Modifier.requiredSize(72.dp))
    }
}

fun openLiveUpdatesSettings(context: Context) {
    context.startSafely(
        Intent(AndroidSettings.ACTION_APP_NOTIFICATION_PROMOTION_SETTINGS)
            .putExtra(AndroidSettings.EXTRA_APP_PACKAGE, context.packageName),
        "ui.settings",
    )
}

@Composable
internal actual fun rememberOpenLiveUpdatesSettings(): () -> Unit {
    val context = LocalContext.current
    return remember(context) { { openLiveUpdatesSettings(context) } }
}

@Composable
internal actual fun isDebugBuild(): Boolean {
    val context = LocalContext.current
    return remember(context) { context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0 }
}

internal actual fun isAssistantSupported(): Boolean = Build.VERSION.SDK_INT >= 36

@Composable
internal actual fun rememberDynamicColorScheme(dark: Boolean): ColorScheme? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return null
    val context = LocalContext.current
    return if (dark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
}
