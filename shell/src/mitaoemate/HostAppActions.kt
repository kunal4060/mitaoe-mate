package mitaoemate

import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Sparkles
import kotlinx.coroutines.launch
import mitaoemate.core.ConfigPreviewKind
import mitaoemate.core.CustomRow
import mitaoemate.data.AppScope
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.data.AppStore
import mitaoemate.features.developer.UpdatePreviewKind
import mitaoemate.features.settings.AppIcon
import mitaoemate.features.settings.SettingsEnv
import mitaoemate.observability.Log
import mitaoemate.platform.Platform
import mitaoemate.platform.isTrustedRemoteConfigUrl
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast

/** In-app update banner state surfaced by the host store (Google Play on Android) or remote client config. */
sealed interface UpdatePill {
    data object Available : UpdatePill
    data class Downloading(val fraction: Float) : UpdatePill
    data object Ready : UpdatePill
    data class RemoteAvailable(
        val version: String?,
        val note: String?,
        val url: String,
        val isSideload: Boolean,
    ) : UpdatePill
}

/**
 * Platform host services and lifecycle hooks needed by the shared Compose shell (`App`, `Shell`,
 * `Onboarding`, `MoreScreen`, `UpdatesScreen`, `UpdatePill`, `UpdateRequired`).
 *
 * Defaults are safe for non-Android targets (such as iOS) and previews: no Play,
 * WorkManager, or Android Activity APIs, and no claimed store. [openUpdateUrl] still
 * works there — through the same remote-config allowlist Android uses — so an
 * allowlisted notice/ERP link is never a dead button, while a Play/APK destination
 * is refused on a build with no update destination.
 */
interface HostAppActions {
    val appVersionName: String get() = ""
    val appVersionCode: Long get() = Long.MAX_VALUE
    val appFontRes: Int get() = 0

    val updatePill: UpdatePill? get() = null
    val updateBlocked: Boolean get() = false
    /** Store the update button opens; empty when this build has no update destination. */
    val updateStoreName: String get() = ""

    fun syncNow() = Unit
    fun notifyTest() = Unit
    fun previewLiveUpdates() = Unit
    fun previewUpdate(kind: UpdatePreviewKind) = Unit
    fun previewConfig(kind: ConfigPreviewKind) {
        AppScope.launch {
            attempt { coreFlow("dev.config_preview") { core, f -> core.setConfigPreview(f, kind) } }
        }
    }
    suspend fun nextBackgroundSyncAt(): Long? = null

    fun startUpdate() = Unit
    fun completeUpdate() = Unit
    fun dismissUpdate() = Unit
    fun openUpdateUrl(url: String) {
        // The student tapped Update and the sheet/pill that offered it may
        // already be gone: a refusal logged only is a dead tap, so say so.
        if (!isTrustedRemoteConfigUrl(url, AppStore.view.clientConfig.installChannel)) {
            Log.warn("update", "refused untrusted update url")
            showToast("Couldn't open the update", "That update link isn't trusted. Try again later.", tone = ToastTone.Error)
            return
        }
        if (!Platform.actions.openUrl(url.trim())) {
            Log.warn("update", "open update url failed")
            showToast("Couldn't open the update", "No browser could open it. Try again.", tone = ToastTone.Error)
        }
    }
    suspend fun openStoreForUpdate() = Unit

    fun makeSettingsEnv(): SettingsEnv = buildSettingsEnv(
        extraCustomRow = { id -> HostSettingRow(id) },
    )

    @Composable
    fun HostBackHandler(enabled: Boolean = true, onBack: () -> Unit) = Unit

    @Composable
    fun ReportAppDrawn(ready: () -> Boolean) = Unit

    @Composable
    fun HostSettingRow(id: CustomRow) = Unit

    @Composable
    fun AppBrandIcon(modifier: Modifier, tint: Color) {
        Icon(Lucide.Sparkles, null, modifier, tint = tint)
    }
}

val DefaultHostAppActions: HostAppActions = object : HostAppActions {}

val LocalHostAppActions = staticCompositionLocalOf<HostAppActions> { DefaultHostAppActions }

/** Shared [SettingsEnv] builder that wires cross-feature hooks once for every platform host. */
fun buildSettingsEnv(
    classModeSupported: () -> Boolean = { false },
    classModeGranted: () -> Boolean = { false },
    allowClassMode: () -> Unit = {},
    liveUpdatesSupported: () -> Boolean = { false },
    liveUpdatesPromotable: () -> Boolean = { false },
    refreshLiveUpdates: suspend (String) -> Unit = {},
    applySync: () -> Unit = {},
    refreshWidgets: suspend () -> Unit = {},
    onInsightsChanged: suspend () -> Unit = {},
    extraCustomRow: @Composable (CustomRow) -> Unit = {},
    launcherForeground: Int = 0,
    launcherForegroundLight: Int = 0,
    splashStyle: (AppIcon) -> Int = { 0 },
): SettingsEnv = SettingsEnv(
    classModeSupported = classModeSupported,
    classModeGranted = classModeGranted,
    allowClassMode = allowClassMode,
    liveUpdatesSupported = liveUpdatesSupported,
    liveUpdatesPromotable = liveUpdatesPromotable,
    refreshLiveUpdates = refreshLiveUpdates,
    applySync = applySync,
    refreshWidgets = refreshWidgets,
    onInsightsChanged = onInsightsChanged,
    extraCustomRow = extraCustomRow,
    navTabs = { navTabs },
    tabChoices = tabChoices,
    featureById = ::featureById,
    featureAvailable = ::available,
    launcherForeground = launcherForeground,
    launcherForegroundLight = launcherForegroundLight,
    splashStyle = splashStyle,
)
