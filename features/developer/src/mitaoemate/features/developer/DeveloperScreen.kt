package mitaoemate.features.developer

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bug
import com.composables.icons.lucide.CloudOff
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
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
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
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.SettingsGroup
import mitaoemate.ui.Tile
import mitaoemate.ui.ToastTone
import mitaoemate.ui.keyedGroups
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

@Composable
fun DeveloperScreen(host: DeveloperHost) {
    // Debug-only (see DeveloperGate, which also clears the persisted unlock
    // and Inspect traffic in release so no entry dead-ends or re-arms).
    DeveloperGate("Developer", DEVELOPER) { DeveloperScreenContent(host) }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DeveloperScreenContent(host: DeveloperHost) {
    val nav = LocalNav.current
    val dumpState = rememberStateDumpAction()
    val scope = rememberCoroutineScope()
    val debugBuild = isDebugBuild()
    var previewUpdate by remember { mutableStateOf(false) }
    var turningOff by remember { mutableStateOf(false) }
    val haptics = rememberHaptics()
    val rows = host.rows
    val demo = developerDemo(AppStore.view.account.username, AppStore.view.account.demo, LocalUser.current)
    val onSwitch = host.onSwitch

    fun <T : Any> act(name: String, done: (T) -> Pair<String, String>?, work: suspend (Core, String) -> T) = scope.launch {
        dev(name, work)?.let { result -> done(result)?.let { (title, text) -> showToast(title, text) } }
            ?: showToast("Action failed", "See flow $name in the Inspector.", tone = ToastTone.Error)
    }

    fun turnOff() {
        if (turningOff) return
        turningOff = true
        // Inspect traffic (system proxy + user CAs from the next launch) must not
        // outlive the unlock that exposed its switch, nor silently re-arm on the
        // next unlock: turning Developer options off turns it off too. The boot
        // gate also requires developerEnabled, for a flag persisted before this.
        // Await both writes before leaving: Settings.set is fire-and-forget, so
        // a failed store popped back to Settings with Developer (and Inspect
        // traffic) still on and no sign anything went wrong. AppScope, so
        // leaving mid-write cannot cancel it; pop only if this screen is still
        // on top, so a manual back during the write doesn't pop another screen.
        AppScope.launch {
            val inspectOff = Settings.apply(SettingChange.Switch(SwitchKey.INSPECT_TRAFFIC, false))
            val developerOff = Settings.apply(SettingChange.DeveloperEnabled(false))
            if (inspectOff && developerOff) {
                haptics.toggle(false)
                if (nav.top.key == DEVELOPER) nav.pop()
            } else {
                turningOff = false
                showToast("Couldn't turn Developer options off", "Settings couldn't be saved. Try again.", tone = ToastTone.Error)
            }
        }
    }

    val onAction: (SettingAction) -> Unit = { action ->
        when (action) {
            // The platform action owns its feedback: Android writes
            // files/state.json, iOS shares cache/share/state.json — one
            // common toast named the Android path on iOS, before the
            // async write/share had even landed.
            SettingAction.STATE_DUMP -> dumpState()
            // No credential entry anywhere while ERP login is hard-disabled (P0-1).
            SettingAction.SET_ACCOUNT -> showToast("ERP login is disabled", "This build is demo-only; credentials cannot be set.", tone = ToastTone.Error)
            SettingAction.COPY_COOKIES -> scope.launch {
                // A wrong-typed outcome is a failure, not "no cookies": the
                // orEmpty/0u/false fallbacks below masked a protocol break
                // as a successful empty result. error() lands in dev()'s
                // attempt and reads as the action failing.
                val json = dev("dev.copy_cookies") { c, f -> (c.devAction(f, DevAction.CookieEditorJson) as? DevOutcome.Text)?.value ?: error("unexpected dev outcome") }
                when {
                    json == null -> showToast("Action failed", "See flow dev.copy_cookies in the Inspector.", tone = ToastTone.Error)
                    json.isEmpty() -> showToast("No saved cookies", if (demo) "The demo has no ERP session, so there are no cookies to copy." else "Refresh a page once and try again.")
                    else -> {
                        // A refused copy must not read as a dead tap (or leave a stale
                        // clipboard to be pasted as the cookies): say so, echo nothing.
                        if (Platform.actions.copyText("ERP cookies", json)) showToast("Copied", "Cookie-Editor JSON is on the clipboard.")
                        else showToast("Couldn't copy", "The cookies weren't copied.", tone = ToastTone.Error)
                    }
                }
            }
            SettingAction.CLEAR_SESSION -> scope.launch {
                dev("dev.clear_session") { c, f -> c.devAction(f, DevAction.ClearSession) }?.let {
                    // Clears lightweight ERP cookies and WebView cookies only if WebView was opened.
                    // offMain gives null on failure: claiming "cleared" then would
                    // leave WebView cookies alive behind a success toast.
                    val webViewCleared = offMain("ui.dev", "web view cookies") { clearWebViewCookies() } != null
                    if (webViewCleared) showToast("Session cleared", if (demo) "The demo has no ERP session; nothing was signed in." else "The next fetch signs in again.")
                    else showToast("Session partly cleared", "Saved cookies are gone, but WebView cookies couldn't be cleared.", tone = ToastTone.Error)
                } ?: showToast("Action failed", "See flow dev.clear_session in the Inspector.", tone = ToastTone.Error)
            }
            SettingAction.SYNC_NOW -> {
                host.onSyncNow()
                showToast(if (demo) "Demo check started" else "Background sync started", if (demo) "The demo is offline sample data; no ERP check runs." else "Go to the home screen; a notification shows if anything changed.")
            }
            // offMain's null is a failure the host never reported: ignoring it
            // made a refused test notification / preview read as a dead tap.
            SettingAction.TEST_NOTIFICATION -> scope.launch {
                if (offMain("ui.dev", "test notification") { host.onTestNotification() } == null) {
                    showToast("Action failed", "The test notification couldn't be sent.", tone = ToastTone.Error)
                }
            }
            SettingAction.PREVIEW_LIVE_UPDATES -> scope.launch {
                if (offMain("ui.dev", "live preview") { host.onPreviewLiveUpdates() } == null) {
                    showToast("Action failed", "The live-updates preview couldn't start.", tone = ToastTone.Error)
                }
            }
            SettingAction.PREVIEW_UPDATE -> previewUpdate = true
            SettingAction.RESET_TIMES -> scope.launch {
                // Caught and checked: an uncaught throw here crashed the
                // screen's scope, and apply()'s false (store never loaded /
                // write rejected) still toasted "Defaults restored".
                val reset = attempt {
                    withContext(Dispatchers.IO) {
                        tunables().map { Settings.apply(SettingChange.Tunable(it.key, null)) }.all { it }
                    }
                }.getOrDefault(false)
                if (reset) {
                    Log.info("ui.dev", "tunables reset")
                    showToast("Defaults restored", "Timeout and session settings apply on next launch.")
                } else {
                    // The applies run one by one, so a failure midway leaves the
                    // earlier ones reset: "were not reset" claimed none landed.
                    showToast("Action failed", "Timeout and session settings couldn't all be reset.", tone = ToastTone.Error)
                }
            }
            SettingAction.CLEAR_SEMESTER -> scope.launch { clearCache(CacheScope.SEMESTER, if (demo) "Demo pages reload from the sample data." else "This semester's pages fetch again.") }
            SettingAction.CLEAR_ALL -> scope.launch { clearCache(CacheScope.ALL, if (demo) "Demo pages reload from the sample data." else "Pages fetch again when they open.") }
            SettingAction.RESET_SEMESTER -> scope.launch {
                dev("dev.reset_semester") { c, f -> c.devAction(f, DevAction.ResetSemester).also { SemesterChoice.readCache(f) } }?.let {
                    showToast("Semester reset", "Choose the semester to show.")
                } ?: showToast("Action failed", "See flow dev.reset_semester in the Inspector.", tone = ToastTone.Error)
            }
            SettingAction.DROP_HISTORY ->
                act("dev.drop_history", { n -> if (n == 0u) "Nothing to trim" to "No course had a history entry to drop." else "History trimmed" to "Dropped the latest entry from $n courses." }) { c, f ->
                    (c.devAction(f, DevAction.DropLatestHistory) as? DevOutcome.Count)?.value ?: error("unexpected dev outcome")
                }
            SettingAction.CLEAR_ATTENDANCE ->
                act("dev.clear_attendance", { cleared -> if (cleared) "Attendance cleared" to "Refresh to bring it back." else "No attendance saved" to "Nothing to clear." }) { c, f ->
                    (c.devAction(f, DevAction.ClearAttendance) as? DevOutcome.Flag)?.value ?: error("unexpected dev outcome")
                }
            SettingAction.SIMULATE_CHANGES ->
                act("dev.simulate_changes", { n -> if (n == 0u) "Nothing to roll back" to "No saved pages to simulate changes on." else "Rolled back $n pages" to "Refresh all (More) or a background run now records them in Changes." }) { c, f ->
                    (c.devAction(f, DevAction.SimulateChanges) as? DevOutcome.Count)?.value ?: error("unexpected dev outcome")
                }
        }
    }
    val custom: @Composable (CustomRow) -> Unit = { id ->
        when (id) {
            CustomRow.DEVELOPER_OPTIONS -> {
                val warning = AppTheme.tones.warning
                Row(
                    Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge).background(warning.subtle)
                        .clickable(onClickLabel = "Turn off developer options", role = Role.Button) { turnOff() }.testTag("dev.enabled").padding(horizontal = 16.dp, vertical = 14.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Box(Modifier.size(40.dp).background(warning.base, AppTheme.shapes.tile), Alignment.Center) {
                        Icon(Lucide.Bug, null, Modifier.size(20.dp), tint = warning.subtle)
                    }
                    Text("Developer options", Modifier.weight(1f), style = MaterialTheme.typography.titleMediumEmphasized, color = warning.onSubtle)
                    ItemSwitch(true, { if (!it) turnOff() }, label = "Developer options")
                }
            }
            CustomRow.DEVELOPER_TILES -> Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
                Tile("Inspector", "dev.inspector", Lucide.SquareActivity, MaterialShapes.Cookie9Sided.toShape(), "Flows with their Kotlin and Rust lines", true, Modifier.weight(1f), onClick = { nav.push(Route.Screen(INSPECTOR)) })
                Tile("Share logs", "dev.share_logs", Lucide.Share2, CircleShape, "The log file, through the share sheet", false, Modifier.weight(1f), onClick = { scope.launch { shareLogs(debugBuild) } })
            }
            // Rust still emits the legacy server rows; MITAOE Mate has no server, so
            // say that instead of leaving blank slots under the Server heading.
            CustomRow.SERVER -> GroupItem(
                "Server",
                "dev.server",
                Lucide.CloudOff,
                below = {
                    Text(
                        "Not available: MITAOE Mate has no server account or backup, and nothing is synced to a MITAOE Mate server.",
                        Modifier.padding(top = 2.dp),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                },
            )
            CustomRow.SERVER_DEVICE -> GroupItem(
                "This device",
                "dev.server_device",
                Lucide.CloudOff,
                below = {
                    Text(
                        "Not registered with any MITAOE Mate server: there isn't one.",
                        Modifier.padding(top = 2.dp),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                },
            )
            // Any future Rust custom row this screen doesn't draw yet: explicit, not blank.
            else -> GroupItem(
                "Not available",
                "dev.custom.${id.name.lowercase()}",
                Lucide.CloudOff,
                "This row isn't available in MITAOE Mate.",
            )
        }
    }

    // keyedGroups, not groupKey alone: two developer sections with the
    // same head and first row would duplicate the LazyColumn key and
    // crash, exactly as Settings' groups could.
    val groups = remember(rows) { rows.groups().keyedGroups() }
    Page("Developer", DEVELOPER) { padding ->
        if (rows.isEmpty()) {
            // Locked debug build (direct/restored route): Rust emits no rows
            // until the 7-tap unlock, so this was a blank dead-end page.
            Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) {
                EmptyView(
                    Lucide.Bug,
                    "Not available",
                    Modifier.testTag("dev.locked"),
                    message = "Developer options are hidden until unlocked.",
                )
            }
        } else {
            LazyColumn(contentPadding = padding) {
                items(groups, key = { it.first }) { SettingsGroup(it.second, custom, onSwitch, onAction) }
            }
        }
    }

    if (previewUpdate) UpdatePreviewDialog(host.onPreviewUpdate, host.onPreviewConfig) { previewUpdate = false }
}

/**
 * The demo judgement behind this screen's toast wordings (no action is gated on
 * it — toast-only, as before): guarded multi-identity over the account
 * [username] and the shell's [localUser] slice, standing only when nobody is
 * named. A padded or differently-cased DEMO2026 in either slice is still the
 * demo account even before its standing flips, but any real identity in
 * either slice wins over a stale standing (and over DEMO2026 in the other
 * slice), and a blank identity is nobody named, not a real account.
 */
internal fun developerDemo(username: String?, standingDemo: Boolean, localUser: String? = null): Boolean {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    return identities.none { !it.equals("DEMO2026", ignoreCase = true) } &&
        (standingDemo || identities.any { it.equals("DEMO2026", ignoreCase = true) })
}

/** Clears cached pages: running fetches stop (they'd save again) and open pages read nothing, so they fetch. */
private suspend fun clearCache(scope: CacheScope, done: String) {
    // Awaited, not launched beside the clear: the two raced, and a cancel
    // landing after the clear left the fetch it meant to stop free to
    // save its pages straight back into the cleared cache.
    // A failed cancel is not a stopped fetch: clearing anyway and toasting
    // plain success hid that a running fetch may save its pages straight back.
    val stopped = attempt { coreFlow("fetch.cancel") { core, f -> core.cancelFetches(f) } }.isSuccess
    dev("dev.clear_cache") { c, f -> c.devAction(f, DevAction.ClearCache(scope)).also { Log.info("ui.dev", "cache cleared", f, mapOf("scope" to scope.name)) } }
        ?.let {
            if (stopped) showToast("Cache cleared", done)
            else showToast("Cache cleared", "A running fetch couldn't be stopped and may save pages again.", tone = ToastTone.Error)
        }
        ?: showToast("Action failed", "See flow dev.clear_cache in the Inspector.", tone = ToastTone.Error)
}

private suspend fun <T : Any> dev(name: String, work: suspend (Core, String) -> T): T? = attempt {
    flow(name) { f -> withContext(Dispatchers.IO) { work(AppCore.await(), f) } }
}.getOrElse { e ->
    Log.warn("ui.dev", "$name failed: ${e::class.simpleName}")
    null
}

