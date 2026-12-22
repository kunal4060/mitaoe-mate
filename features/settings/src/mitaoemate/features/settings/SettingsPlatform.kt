package mitaoemate.features.settings

import androidx.compose.material3.ColorScheme
import androidx.compose.runtime.Composable

/**
 * Asks for notification permission; [onResult] always fires exactly once with
 * whether notifications may post (on Android before 13 there is no runtime
 * permission, so that is true without a prompt — [api33Only] must never
 * suppress the callback a caller waits on to refresh).
 */
@Composable
internal expect fun rememberNotificationPermissionRequester(
    api33Only: Boolean = false,
    onResult: (Boolean) -> Unit,
): () -> Unit

internal expect fun appIconChoices(): List<AppIcon>

@Composable
internal expect fun rememberCurrentAppIcon(): AppIcon?

@Composable
/** Applies a launcher icon; false when the platform refused/failed, so the UI can revert instead of toasting success. */
internal expect fun rememberAppIconApplier(splashStyle: (AppIcon) -> Int): suspend (AppIcon) -> Boolean

@Composable
internal expect fun AppIconForeground(lightBadge: Boolean, foregroundRes: Int, foregroundLightRes: Int)

@Composable
internal expect fun rememberOpenLiveUpdatesSettings(): () -> Unit

@Composable
internal expect fun isDebugBuild(): Boolean

internal expect fun isAssistantSupported(): Boolean

@Composable
internal expect fun rememberDynamicColorScheme(dark: Boolean): ColorScheme?
