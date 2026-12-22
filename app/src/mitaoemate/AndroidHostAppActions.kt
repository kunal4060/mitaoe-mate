package mitaoemate

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.ReportDrawnWhen
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import mitaoemate.core.ConfigPreviewKind
import kotlinx.coroutines.launch
import mitaoemate.core.CustomRow
import mitaoemate.core.InstallChannel
import mitaoemate.data.AppScope
import mitaoemate.data.AppStore
import mitaoemate.features.developer.UpdatePreviewKind
import mitaoemate.features.settings.AppIcon
import mitaoemate.features.settings.SettingsEnv
import mitaoemate.observability.Log
import mitaoemate.platform.isSafeExternalUrl
import mitaoemate.platform.isTrustedRemoteConfigUrl
import mitaoemate.platform.isTrustedUpdateUrl

/** Android implementation of [HostAppActions] backed by Play, WorkManager, and Activity APIs. */
class AndroidHostAppActions(private val activity: Activity) : HostAppActions {
    private val appContext = activity.applicationContext

    private val packageInfo by lazy {
        runCatching { appContext.packageManager.getPackageInfo(appContext.packageName, 0) }.getOrNull()
    }

    override val appVersionName: String
        get() = packageInfo?.versionName?.takeIf { it != "unspecified" }.orEmpty()

    override val appVersionCode: Long
        get() = packageInfo?.let { info ->
            if (Build.VERSION.SDK_INT >= 28) info.longVersionCode else @Suppress("DEPRECATION") info.versionCode.toLong()
        } ?: Long.MAX_VALUE

    override val appFontRes: Int
        get() = 0 // system font for now; Google Sans Flex is not freely licensed (see docs/PLAN.md)

    override val updatePill: UpdatePill?
        get() {
            PlayUpdate.pill?.let { return it }
            val config = AppStore.view.clientConfig
            val update = config.update ?: return null
            // Dismissal identity is the whole offer, not latestBuild alone:
            // a null latestBuild keyed as 1uL also suppressed a later real
            // build-1 offer (and any later null-build offer) never dismissed.
            val buildKey = Triple(update.latestBuild, update.latestVersion, update.updateUrl)
            // No pill without somewhere for its button to go.
            if (!update.updateAvailable || update.forceUpdate ||
                !isTrustedUpdateUrl(update.updateUrl, config.installChannel) ||
                remoteUpdateDismissed == buildKey
            ) {
                return null
            }
            return UpdatePill.RemoteAvailable(
                version = update.latestVersion,
                note = update.note,
                url = update.updateUrl,
                isSideload = config.installChannel == InstallChannel.SIDELOAD ||
                    config.installChannel == InstallChannel.DEBUG,
            )
        }

    override val updateBlocked: Boolean
        get() = PlayUpdate.blocked

    override val updateStoreName: String
        get() = when (AppStore.view.clientConfig.installChannel) {
            InstallChannel.PLAY -> "Google Play"
            InstallChannel.SIDELOAD, InstallChannel.DEBUG -> "GitHub Releases"
            // No destination to name (pre-boot placeholder); never claim one.
            InstallChannel.UNAVAILABLE -> ""
        }

    override fun syncNow() {
        BackgroundSync.runNow(activity)
    }

    override fun notifyTest() {
        BackgroundSync.notifyTest(activity)
    }

    override fun previewLiveUpdates() {
        LiveUpdates.preview(activity)
    }

    override fun previewUpdate(kind: UpdatePreviewKind) {
        when (kind) {
            UpdatePreviewKind.AVAILABLE -> PlayUpdate.preview(UpdatePill.Available)
            UpdatePreviewKind.READY -> PlayUpdate.preview(UpdatePill.Ready)
            UpdatePreviewKind.BLOCKED -> PlayUpdate.preview(null, blocked = true)
        }
    }

    override fun previewConfig(kind: ConfigPreviewKind) {
        remoteUpdateDismissed = null
        super.previewConfig(kind)
    }

    override suspend fun nextBackgroundSyncAt(): Long? = BackgroundSync.nextRunAt(activity)

    override fun startUpdate() {
        if (PlayUpdate.pill != null) {
            PlayUpdate.update(activity)
        } else {
            openUpdateUrl(AppStore.view.clientConfig.update?.updateUrl.orEmpty())
        }
    }

    override fun completeUpdate() {
        PlayUpdate.restart()
    }

    override fun dismissUpdate() {
        // Both offers: updatePill prefers Play's, so dismissing only that one
        // let a remote-config pill for the same update appear in its place
        // the moment the student dismissed it.
        if (PlayUpdate.pill != null) PlayUpdate.dismiss()
        // Only when an offer exists: clearing a recorded dismissal because the
        // config momentarily carries none would resurrect that offer later.
        AppStore.view.clientConfig.update?.let { remoteUpdateDismissed = Triple(it.latestBuild, it.latestVersion, it.updateUrl) }
    }

    override fun openUpdateUrl(url: String) {
        // Second gate behind the Rust evaluator's allowlist (client_config.rs), shared
        // with every other platform's opener: this serves remote-config update/APK/
        // notice URLs, so it must never open an arbitrary HTTPS host — including
        // userinfo-disguised ones like https://github.com@evil.example/app.apk, whose
        // real host is evil.example.
        val channel = AppStore.view.clientConfig.installChannel
        val uri = runCatching { Uri.parse(url.trim()) }.getOrNull()
        if (uri == null || !isTrustedRemoteConfigUrl(url, channel) || !isSafeExternalUrl(url)) {
            Log.warn("update", "refused untrusted update url")
            return
        }
        val isPlayUrl = uri.host.equals("play.google.com", ignoreCase = true)
        if (isPlayUrl && AppStore.view.clientConfig.installChannel == InstallChannel.PLAY) {
            PlayUpdate.updateNow(activity)
            return
        }
        runCatching {
            // BROWSABLE, as in the generic opener: only a browser (or a verified
            // app link) may take this, never an arbitrary app claiming the host.
            activity.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE))
        }.onFailure { e ->
            Log.warn("update", "open update url failed: ${e::class.simpleName}")
        }
    }

    override suspend fun openStoreForUpdate() {
        PlayUpdate.updateNow(activity).join()
    }

    override fun makeSettingsEnv(): SettingsEnv = buildSettingsEnv(
        classModeSupported = ClassMode::supported,
        classModeGranted = { ClassMode.granted(appContext) },
        allowClassMode = { ClassMode.allow(activity) },
        liveUpdatesSupported = LiveUpdates::supported,
        liveUpdatesPromotable = { LiveUpdates.promotable(appContext) },
        refreshLiveUpdates = { trigger -> LiveUpdates.refresh(appContext, trigger) },
        applySync = { BackgroundSync.apply(appContext) },
        refreshWidgets = { Widgets.refresh(appContext) },
        onInsightsChanged = {
            // ClassMode first, on AppScope, in parallel: the caller already runs
            // this chain on AppScope, so nothing here is screen-cancellable, but
            // queued behind the sequential widget/live/calendar refreshes below
            // the DND rule could lag a whole chain behind the toggle. Parallel
            // with LiveUpdates is already the onStop pattern, and the
            // schedule/retry alarms are separate PendingIntents for exactly that.
            AppScope.launch { ClassMode.refresh(appContext, "classmode.insights") }
            Widgets.refresh(appContext)
            LiveUpdates.refresh(appContext, "settings.insights")
            CalendarSync.sync(appContext, "calendar.insights")
        },
        extraCustomRow = { id -> HostSettingRow(id) },
        launcherForeground = R.drawable.ic_launcher_foreground,
        launcherForegroundLight = R.drawable.ic_launcher_foreground_light,
        splashStyle = ::splashStyleOf,
    )

    @Composable
    override fun HostBackHandler(enabled: Boolean, onBack: () -> Unit) {
        BackHandler(enabled = enabled, onBack = onBack)
    }

    @Composable
    override fun ReportAppDrawn(ready: () -> Boolean) {
        ReportDrawnWhen(ready)
    }

    @Composable
    override fun HostSettingRow(id: CustomRow) {
        when (id) {
            CustomRow.CLASS_MODE -> ClassModeSetting()
            CustomRow.ASSISTANT -> AssistantSetting()
            CustomRow.CALENDAR -> CalendarSync.Setting()
            else -> Unit
        }
    }

    @Composable
    override fun AppBrandIcon(modifier: Modifier, tint: Color) {
        Icon(painterResource(R.drawable.ic_notification), null, modifier, tint = tint)
    }

    private companion object {
        var remoteUpdateDismissed by mutableStateOf<Triple<ULong?, String?, String>?>(null)
    }
}

internal fun splashStyleOf(icon: AppIcon): Int = when (icon) {
    AppIcon.Yellow -> 0
    AppIcon.Orange -> R.style.Splash_Orange
    AppIcon.Green -> R.style.Splash_Green
    AppIcon.Blue -> R.style.Splash_Blue
    AppIcon.White -> R.style.Splash_White
}
