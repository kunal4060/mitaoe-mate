package mitaoemate.features.developer

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bug
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Share2
import com.composables.icons.lucide.SquareActivity
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import mitaoemate.data.offMain
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.CacheScope
import mitaoemate.core.ConfigPreviewKind
import mitaoemate.core.Core
import mitaoemate.core.CustomRow
import mitaoemate.core.DevAction
import mitaoemate.core.DevOutcome
import mitaoemate.core.SettingAction
import mitaoemate.core.SettingChange
import mitaoemate.core.SettingRow
import mitaoemate.core.SwitchKey
import mitaoemate.core.tunables
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.Platform
import mitaoemate.ui.AppTheme
import mitaoemate.ui.DEVELOPER
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.LocalNav
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.SettingsGroup
import mitaoemate.ui.Tile
import mitaoemate.ui.ToastTone
import mitaoemate.ui.groups
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast

class DeveloperHost(
    val rows: List<SettingRow>,
    val onSwitch: (SwitchKey, Boolean) -> Unit,
    val onSyncNow: () -> Unit,
    val onTestNotification: suspend () -> Unit,
    val onPreviewLiveUpdates: suspend () -> Unit,
    val onPreviewUpdate: (UpdatePreviewKind) -> Unit,
    val onPreviewConfig: (ConfigPreviewKind) -> Unit = {},
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun DeveloperScreen(host: DeveloperHost) {
    val nav = LocalNav.current
    val dumpState = rememberStateDumpAction()
    val scope = rememberCoroutineScope()
    var previewUpdate by remember { mutableStateOf(false) }
    val haptics = rememberHaptics()
    val rows = host.rows
    val onSwitch = host.onSwitch

    fun <T : Any> act(name: String, done: (T) -> Pair<String, String>?, work: suspend (Core, String) -> T) = scope.launch {
        dev(name, work)?.let { result -> done(result)?.let { (title, text) -> showToast(title, text) } }
            ?: showToast("Action failed", "See flow $name in the Inspector.", tone = ToastTone.Error)
    }

    fun turnOff() {
        Settings.set(SettingChange.DeveloperEnabled(false))
        haptics.toggle(false)
        nav.pop()
    }

    val onAction: (SettingAction) -> Unit = { action ->
        when (action) {
            SettingAction.STATE_DUMP -> {
                dumpState()
                showToast("State dumped", "files/state.json")
            }
            // No credential entry anywhere while ERP login is hard-disabled (P0-1).
            SettingAction.SET_ACCOUNT -> showToast("ERP login is disabled", "This build is demo-only; credentials cannot be set.", tone = ToastTone.Error)
            SettingAction.COPY_COOKIES -> scope.launch {
                val json = dev("dev.copy_cookies") { c, f -> (c.devAction(f, DevAction.CookieEditorJson) as? DevOutcome.Text)?.value.orEmpty() }
                when {
                    json == null -> showToast("Action failed", "See flow dev.copy_cookies in the Inspector.", tone = ToastTone.Error)
                    json.isEmpty() -> showToast("No saved cookies", "Refresh a page once and try again.")
                    else -> {
                        if (Platform.actions.copyText("ERP cookies", json)) showToast("Copied", "Cookie-Editor JSON is on the clipboard.")
                    }
                }
            }
            SettingAction.CLEAR_SESSION -> scope.launch {
                dev("dev.clear_session") { c, f -> c.devAction(f, DevAction.ClearSession) }?.let {
                    // Clears lightweight ERP cookies and WebView cookies only if WebView was opened.
                    offMain("ui.dev", "web view cookies") { clearWebViewCookies() }
                    showToast("Session cleared", "The next fetch signs in again.")
                } ?: showToast("Action failed", "See flow dev.clear_session in the Inspector.", tone = ToastTone.Error)
            }
            SettingAction.SYNC_NOW -> {
                host.onSyncNow()
                showToast("Background sync started", "Go to the home screen; a notification shows if anything changed.")
            }
            SettingAction.TEST_NOTIFICATION -> scope.launch { offMain("ui.dev", "test notification") { host.onTestNotification() } }
            SettingAction.PREVIEW_LIVE_UPDATES -> scope.launch { offMain("ui.dev", "live preview") { host.onPreviewLiveUpdates() } }
            SettingAction.PREVIEW_UPDATE -> previewUpdate = true
            SettingAction.RESET_TIMES -> scope.launch {
                withContext(Dispatchers.IO) {
                    tunables().forEach { Settings.apply(SettingChange.Tunable(it.key, null)) }
                }
                Log.info("ui.dev", "tunables reset")
                showToast("Defaults restored", "Timeout and session settings apply on next launch.")
            }
            SettingAction.CLEAR_SEMESTER -> scope.launch { clearCache(CacheScope.SEMESTER, "This semester's pages fetch again.") }
            SettingAction.CLEAR_ALL -> scope.launch { clearCache(CacheScope.ALL, "Pages fetch again when they open.") }
            SettingAction.RESET_SEMESTER -> scope.launch {
                dev("dev.reset_semester") { c, f -> c.devAction(f, DevAction.ResetSemester).also { SemesterChoice.readCache(f) } }?.let {
                    showToast("Semester reset", "Choose the semester to show.")
                } ?: showToast("Action failed", "See flow dev.reset_semester in the Inspector.", tone = ToastTone.Error)
            }
            SettingAction.DROP_HISTORY ->
                act("dev.drop_history", { n -> "History trimmed" to "Dropped the latest entry from $n courses." }) { c, f ->
                    (c.devAction(f, DevAction.DropLatestHistory) as? DevOutcome.Count)?.value ?: 0u
                }
            SettingAction.CLEAR_ATTENDANCE ->
                act("dev.clear_attendance", { cleared -> if (cleared) "Attendance cleared" to "Refresh to bring it back." else "No attendance saved" to "Nothing to clear." }) { c, f ->
                    (c.devAction(f, DevAction.ClearAttendance) as? DevOutcome.Flag)?.value == true
                }
            SettingAction.SIMULATE_CHANGES ->
                act("dev.simulate_changes", { n -> "Rolled back $n pages" to "Refresh all (More) or a background run now records them in Changes." }) { c, f ->
                    (c.devAction(f, DevAction.SimulateChanges) as? DevOutcome.Count)?.value ?: 0u
                }
        }
    }
    val custom: @Composable (CustomRow) -> Unit = { id ->
        when (id) {
            CustomRow.DEVELOPER_OPTIONS -> {
                val warning = AppTheme.tones.warning
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge).background(warning.subtle)
                        .clickable { turnOff() }.testTag("dev.enabled").padding(horizontal = 16.dp, vertical = 14.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(40.dp).background(warning.base, AppTheme.shapes.tile), Alignment.Center) {
                        Icon(Lucide.Bug, null, Modifier.size(20.dp), tint = warning.subtle)
                    }
                    Text("Developer options", Modifier.weight(1f), style = MaterialTheme.typography.titleMediumEmphasized, color = warning.onSubtle)
                    ItemSwitch(true, { if (!it) turnOff() })
                }
            }
            CustomRow.DEVELOPER_TILES -> Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                Tile("Inspector", "dev.inspector", Lucide.SquareActivity, MaterialShapes.Cookie9Sided.toShape(), "Flows with their Kotlin and Rust lines", true, Modifier.weight(1f), onClick = { nav.push(Route.Screen(INSPECTOR)) })
                Tile("Share logs", "dev.share_logs", Lucide.Share2, CircleShape, "The log file, through the share sheet", false, Modifier.weight(1f), onClick = { scope.launch { shareLogs() } })
            }
            else -> Unit
        }
    }

    val groups = remember(rows) { rows.groups() }
    Page("Developer", DEVELOPER) { padding ->
        LazyColumn(contentPadding = padding) {
            items(groups) { SettingsGroup(it, custom, onSwitch, onAction) }
        }
    }

    if (previewUpdate) UpdatePreviewDialog(host.onPreviewUpdate, host.onPreviewConfig) { previewUpdate = false }
}

/** Clears cached pages: running fetches stop (they'd save again) and open pages read nothing, so they fetch. */
private suspend fun clearCache(scope: CacheScope, done: String) {
    AppScope.launch { attempt { coreFlow("fetch.cancel") { core, f -> core.cancelFetches(f) } } }
    dev("dev.clear_cache") { c, f -> c.devAction(f, DevAction.ClearCache(scope)).also { Log.info("ui.dev", "cache cleared", f, mapOf("scope" to scope.name)) } }
        ?.let { showToast("Cache cleared", done) }
        ?: showToast("Action failed", "See flow dev.clear_cache in the Inspector.", tone = ToastTone.Error)
}

private suspend fun <T : Any> dev(name: String, work: suspend (Core, String) -> T): T? = attempt {
    flow(name) { f -> withContext(Dispatchers.IO) { work(AppCore.await(), f) } }
}.getOrElse { e ->
    Log.warn("ui.dev", "$name failed: ${e::class.simpleName}")
    null
}

