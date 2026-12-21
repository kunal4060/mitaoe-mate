package mitaoemate.features.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import mitaoemate.core.CustomRow
import mitaoemate.ui.Feature

/**
 * Platform services and cross-feature hooks the composition root supplies to
 * `features/settings`, so settings never depends on `app/` or a sibling feature.
 * Everything here is on-device: MITAOE Mate has no server to configure.
 */
class SettingsEnv(
    val classModeSupported: () -> Boolean,
    val classModeGranted: () -> Boolean,
    val allowClassMode: () -> Unit,
    val liveUpdatesSupported: () -> Boolean,
    val liveUpdatesPromotable: () -> Boolean,
    val refreshLiveUpdates: suspend (String) -> Unit,
    val applySync: () -> Unit,
    val refreshWidgets: suspend () -> Unit,
    val onInsightsChanged: suspend () -> Unit,
    val extraCustomRow: @Composable (CustomRow) -> Unit,
    val navTabs: () -> List<String>,
    val tabChoices: List<Feature>,
    val featureById: (String) -> Feature?,
    val featureAvailable: (Feature) -> Boolean,
    val launcherForeground: Int = 0,
    val launcherForegroundLight: Int = 0,
    val splashStyle: (AppIcon) -> Int = { 0 },
)

val LocalSettingsEnv = staticCompositionLocalOf<SettingsEnv> { error("no SettingsEnv") }
