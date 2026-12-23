package mitaoemate.features.settings

import mitaoemate.data.AppStore
import mitaoemate.data.username
import mitaoemate.data.rejected
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BellOff
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.CircleUser
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.CloudOff
import com.composables.icons.lucide.FolderDown
import com.composables.icons.lucide.KeyRound
import com.composables.icons.lucide.LogOut
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Radio
import com.composables.icons.lucide.Sparkles
import com.composables.icons.lucide.TriangleAlert
import com.composables.icons.lucide.Unplug
import com.composables.icons.lucide.Wrench
import kotlinx.coroutines.launch
import mitaoemate.core.Core
import mitaoemate.core.RowItem
import mitaoemate.core.SettingAction
import mitaoemate.core.SettingConfirm
import mitaoemate.core.CustomRow
import mitaoemate.core.SettingRow
import mitaoemate.core.SettingsHost
import mitaoemate.core.SettingsPage
import mitaoemate.core.SwitchKey
import mitaoemate.core.settingsRows
import mitaoemate.data.AppScope
import mitaoemate.data.Downloads
import mitaoemate.data.SemesterChoice
import mitaoemate.data.Settings
import mitaoemate.data.coreFlow
import mitaoemate.data.orNull
import mitaoemate.data.signOut
import mitaoemate.observability.logAction
import mitaoemate.platform.Platform
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.Chevron
import mitaoemate.ui.DEVELOPER
import mitaoemate.ui.DownloadFolderDialog
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.SETTINGS
import mitaoemate.ui.SettingsGroup
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.groupKey
import mitaoemate.ui.groups
import mitaoemate.ui.rememberOnResume
import mitaoemate.ui.shortSemesterName

/** Last cached profile summary per user so Settings renders its header on frame 1 without popping in. */
private var lastSettingsProfile: Pair<String?, Triple<String, String?, String>>? = null

@Composable
fun SettingsScreen() {
    val nav = LocalNav.current
    val currentUser = LocalUser.current
    // Keyed on the account itself (like the profile below): the old accountVersion key was
    // never incremented anywhere, so this never re-read after an account change.
    // key(currentUser): produceState keeps its old value when only its keys
    // change, so an account switch flashed the previous account's identity
    // and profile until the reload landed. The Result wrapper separates a
    // failed read (keep the frame-1 identity) from a successful signed-out /
    // no-profile answer (clear it): orNull alone conflated the two, and the
    // header kept claiming "Signed in" with a stale name/photo/registration
    // after sign-out or a cleared profile.
    val user by key(currentUser) {
        produceState(currentUser, currentUser) {
            orNull { Result.success(coreFlow("settings.user", Core::signedInUser)) }
                ?.let { value = it.getOrNull() }
        }
    }
    val initialProfile = remember(currentUser) { lastSettingsProfile?.takeIf { it.first == currentUser }?.second }
    val profile by key(currentUser) {
        produceState(initialProfile, currentUser) {
            val loaded = orNull { Result.success(coreFlow("settings.profile", Core::cachedProfile)) }
            if (loaded != null) {
                // Clean bridge record: identity + PRN only, no photo
                // bytes/string — the header keeps its initials/picked
                // photo, never an ERP photo from this record.
                val triple = loaded.getOrNull()
                    ?.let { p -> p.name.ifBlank { null }?.let { Triple(it, null, p.prn ?: "") } }
                if (triple != null) {
                    lastSettingsProfile = currentUser to triple
                    value = triple
                } else {
                    if (lastSettingsProfile?.first == currentUser) lastSettingsProfile = null
                    value = null
                }
            }
        }
    }
    val env = LocalSettingsEnv.current
    val caps = Platform.actions.capabilities
    val openLiveUpdates = rememberOpenLiveUpdatesSettings()
    val dndAccess by rememberOnResume(true) { env.classModeGranted() }
    val promotable by rememberOnResume(true) { env.liveUpdatesPromotable() }
    val s = Settings.current
    val needs = buildList {
        if (!isDemoAccount(currentUser) && AppStore.view.account.rejected) add(Need("Your account", "ERP rejected the saved password", "account") { nav.push(Route.Screen(ACCOUNT)) })
        if (caps.classMode && env.classModeSupported() && s.classMode && !dndAccess) add(Need("Allow Do Not Disturb access", "Allow MITAOE Mate so it can silence your phone during classes", "class_mode") { env.allowClassMode() })
        if (caps.liveUpdates && env.liveUpdatesSupported() && s.liveUpdates && !promotable) add(Need("Allow Live updates", "Allow Live updates in Android settings so they appear on your lock screen and status bar", "live_updates") { openLiveUpdates() })
    }
    val rows = rememberSettingsRows(SettingsPage.MAIN)
    val groups = remember(rows) { rows.groups().keyedGroups() }
    val onSwitch = rememberSwitchEffects()

    Page("Settings", SETTINGS) { padding ->
        LazyColumn(contentPadding = padding) {
            item { ProfileHeader(user, profile?.first, profile?.second, profile?.third) }
            if (needs.isNotEmpty()) item { NeedsYou(needs) }
            item {
                // Shared demo judgement (AccountIdentity.kt): standing alone
                // missed DEMO2026 named before its standing flipped, and a
                // stale Demo standing labelled a real account demo.
                val demo = isDemoAccount(currentUser)
                val rejected = !demo && AppStore.view.account.rejected
                ListGroup(null) {
                    GroupItem(
                        "Your account",
                        "settings.account",
                        Lucide.CircleUser,
                        when {
                            demo -> "Demo account · sample data only"
                            rejected -> "ERP rejected the saved password"
                            else -> "ERP login, account and sign-out"
                        },
                        onClick = { nav.push(Route.Screen(ACCOUNT)) },
                        trailing = { Chevron() },
                        tone = if (rejected) AppTheme.tones.warning else null,
                    )
                }
            }
            items(groups, key = { it.first }) { SettingsGroup(it.second, { id -> SettingsCustomRow(id) }, onSwitch) }
        }
    }

}

/**
 * Groups paired with their LazyColumn key. groupKey() alone can repeat if
 * Rust ever emits two sections with the same head and first row, and a
 * duplicate LazyColumn key crashes composition; later duplicates get an
 * occurrence suffix instead.
 */
private fun List<List<SettingRow>>.keyedGroups(): List<Pair<String, List<SettingRow>>> {
    val seen = mutableMapOf<String, Int>()
    return map { group ->
        val base = group.groupKey()
        val occurrence = seen.getOrDefault(base, 0)
        seen[base] = occurrence + 1
        (if (occurrence == 0) base else "$base#$occurrence") to group
    }
}

@Composable
fun SettingsPageScreen(page: SettingsPage) {
    // Defence in depth: Route.parse already refuses restored DEVELOPER/MAIN keys,
    // and neither is ever a nested page — MAIN is the hub itself and the shell
    // routes Screen("developer") to the gated DeveloperScreen. A direct push of
    // either must not render here in any build: the developer rows' actions would
    // dead-end on SettingsGroup's default handler, and their switches persist
    // (inspect-traffic is honoured from the next launch).
    if (page == SettingsPage.DEVELOPER || page == SettingsPage.MAIN) {
        Page("Settings", "settings.${page.name.lowercase()}") {}
        return
    }
    val title = rememberSettingsRows(SettingsPage.MAIN).firstNotNullOfOrNull { (it as? SettingRow.Page)?.takeIf { row -> row.page == page }?.item?.label }
    val rows = rememberSettingsRows(page)
    val groups = remember(rows) { rows.groups().keyedGroups() }
    val onSwitch = rememberSwitchEffects()
    Page(title ?: "Settings", "settings.${page.name.lowercase()}") { padding ->
        LazyColumn(contentPadding = padding) {
            items(groups, key = { it.first }) { SettingsGroup(it.second, { id -> SettingsCustomRow(id) }, onSwitch) }
        }
    }
}

/**
 * Every [CustomRow] Rust can emit draws something here. Rows MITAOE Mate has no
 * implementation for (OTP autofill, server/backup, connection) and rows this device
 * cannot do (capability off, e.g. background/calendar/download-folder on iOS) say so
 * explicitly instead of falling through to a blank slot in the group.
 */
@Composable
private fun SettingsCustomRow(id: CustomRow) {
    val nav = LocalNav.current
    val env = LocalSettingsEnv.current
    val caps = Platform.actions.capabilities
    when (id) {
        CustomRow.SEMESTER -> SemesterSetting()
        // The card itself is the honest unavailable row (captcha-only ERP sign-in);
        // it must show even where background work is unsupported, not vanish.
        CustomRow.BACKGROUND_SYNC -> BackgroundSyncSetting()
        CustomRow.OTP_AUTOFILL -> UnavailableSettingRow(
            "OTP autofill",
            "settings.otp_autofill",
            Lucide.KeyRound,
            "Not available in MITAOE Mate: no OTP is read or filled in automatically. If ERP asks for a code, enter it yourself.",
        )
        CustomRow.BACKUP_BACKUP -> UnavailableSettingRow(
            "Backup",
            "settings.backup",
            Lucide.CloudOff,
            "Not available: MITAOE Mate has no server backup. Your saved data stays on this phone.",
        )
        CustomRow.CONNECTION -> UnavailableSettingRow(
            "Connection",
            "settings.connection",
            Lucide.Unplug,
            "Not available: there is no proxy or connection setting in MITAOE Mate.",
        )
        CustomRow.SERVER -> UnavailableSettingRow(
            "Server",
            "settings.server",
            Lucide.CloudOff,
            "Not available: MITAOE Mate has no server account or backup, and nothing is synced to a MITAOE Mate server.",
        )
        CustomRow.SERVER_DEVICE -> UnavailableSettingRow(
            "This device",
            "settings.server_device",
            Lucide.CloudOff,
            "Not registered with any MITAOE Mate server: there isn't one.",
        )
        CustomRow.ATTENDANCE_GUIDE -> GroupItem(
            "How the numbers work",
            "settings.attendance_guide",
            Lucide.BookOpen,
            "What each number means and when it can be off",
            onClick = { nav.push(Route.Detail("attendance", "guide", "How the numbers work")) },
            trailing = { Chevron() },
        )
        CustomRow.ALLOW_LIVE_UPDATES -> if (caps.liveUpdates) AllowLiveUpdates() else UnavailableSettingRow(
            "Allow Live updates",
            "settings.live_updates.allow",
            Lucide.Radio,
            "Not available on this device.",
        )
        CustomRow.LIVE_UPDATE_KINDS -> if (caps.liveUpdates) LiveUpdateKinds() else UnavailableSettingRow(
            "Live update kinds",
            "settings.live_updates.kinds",
            Lucide.Radio,
            "Not available on this device.",
        )
        CustomRow.CLASS_MODE -> if (caps.classMode) env.extraCustomRow(id) else ListGroup(null) {
            UnavailableSettingRow(
                "Silent in class",
                "settings.class_mode",
                Lucide.BellOff,
                "Not available on this device.",
            )
        }
        CustomRow.ASSISTANT -> if (caps.assistant) env.extraCustomRow(id) else ListGroup(null) {
            UnavailableSettingRow(
                "Assistant",
                "settings.assistant",
                Lucide.Sparkles,
                "Not available on this device.",
            )
        }
        CustomRow.CALENDAR -> if (caps.calendarSync) env.extraCustomRow(id) else ListGroup("Calendar") {
            UnavailableSettingRow(
                "Add to my calendar",
                "settings.calendar_sync",
                Lucide.CalendarCheck,
                "Not available on this device: MITAOE Mate can't add your classes to this phone's calendar here.",
            )
        }
        CustomRow.APPEARANCE -> AppearanceGroup()
        CustomRow.DOWNLOAD_FOLDER -> if (caps.downloadFolderPicker) {
            var open by remember { mutableStateOf(false) }
            GroupItem("Download folder", "settings.download_folder", Lucide.FolderDown, Downloads.label(), onClick = { open = true }, trailing = { Chevron() })
            if (open) DownloadFolderDialog({ open = false })
        } else UnavailableSettingRow(
            "Download folder",
            "settings.download_folder",
            Lucide.FolderDown,
            "Choosing a folder isn't available on this device. Downloads are saved to ${Downloads.label()}.",
        )
        // Rust emits these only on the Developer page, which Settings never
        // renders; if one ever lands here, name the real entry only when it is
        // actually unlocked in this build — otherwise the row would advertise
        // the hidden entry in a release/locked build that cannot open it.
        CustomRow.DEVELOPER_OPTIONS, CustomRow.DEVELOPER_TILES -> UnavailableSettingRow(
            // Not even the title names the hidden entry while it is locked or
            // this is a release build; only an unlocked debug build may.
            if (isDebugBuild() && Settings.current.developerEnabled) "Developer" else "Not available",
            "settings.developer",
            Lucide.Wrench,
            if (isDebugBuild() && Settings.current.developerEnabled) {
                "Developer options live under Settings \u2192 Advanced \u2192 Developer."
            } else {
                "Not available in this build."
            },
        )
        CustomRow.SIGN_OUT -> SignOutButton()
    }
}

/** A row Rust asked for that this build/device cannot do: named, explained, never blank. */
@Composable
internal fun UnavailableSettingRow(title: String, tag: String, icon: ImageVector, text: String) {
    GroupItem(
        title,
        tag,
        icon,
        below = {
            Text(
                text,
                Modifier.padding(top = 2.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        },
    )
}

private class Need(val title: String, val text: String, val tag: String, val onClick: () -> Unit)

@Composable
private fun NeedsYou(needs: List<Need>) {
    val warning = AppTheme.tones.warning
    Column(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).clip(MaterialTheme.shapes.extraLarge).background(warning.subtle)
            .padding(top = 14.dp, bottom = 6.dp).testTag("settings.needs_you"),
    ) {
        Text("Needs attention · ${needs.size}", Modifier.padding(horizontal = 18.dp), style = MaterialTheme.typography.labelLarge, color = warning.base)
        needs.forEach { need ->
            Row(
                Modifier.fillMaxWidth().clickable(onClickLabel = need.title, role = Role.Button, onClick = need.onClick).testTag("settings.needs_you.${need.tag}").padding(horizontal = 18.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(Lucide.TriangleAlert, null, Modifier.size(20.dp), tint = warning.base)
                Column(Modifier.weight(1f)) {
                    Text(need.title, style = MaterialTheme.typography.titleSmall, color = warning.onSubtle)
                    Text(need.text, style = MaterialTheme.typography.bodyMedium, color = warning.onSubtle)
                }
                Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.size(20.dp), tint = warning.onSubtle)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SignOutButton() {
    val scope = rememberCoroutineScope()
    val accountUser = AppStore.view.account.username.orEmpty()
    val user = LocalUser.current.orEmpty()
    val demo = isDemoAccount(user)
    // The confirm is a snapshot of the account it was opened for, as on
    // AccountScreen: an unkeyed Boolean survived an account switch under
    // this screen (demo-preview exit, sign-out/sign-in) and would sign the
    // restored/next account out with the previous account's copy. It only
    // shows while the snapshot still matches — except while its own
    // sign-out is in flight, when the identity flip that sign-out causes
    // must keep the locked dialog up instead of closing it mid-flight.
    var confirmFor by remember { mutableStateOf<Triple<String, String, Boolean>?>(null) }
    var signingOut by remember { mutableStateOf(false) }
    LaunchedEffect(accountUser, user, demo) {
        if (!signingOut && confirmFor != Triple(accountUser, user, demo)) confirmFor = null
    }
    Button(
        { if (!signingOut) confirmFor = Triple(accountUser, user, demo) },
        Modifier.fillMaxWidth().padding(start = 18.dp, top = 26.dp, end = 18.dp, bottom = 12.dp).height(58.dp).testTag("settings.sign_out"),
        variant = ButtonVariant.Danger,
        prefix = Lucide.LogOut.autoMirrored(),
    ) {
        Text(if (signingOut) "Signing out…" else "Sign out", style = MaterialTheme.typography.titleSmallEmphasized)
    }
    val confirmSnapshot = confirmFor
    if (confirmSnapshot != null && (signingOut || confirmSnapshot == Triple(accountUser, user, demo))) {
        AppDialog(
            { if (!signingOut) confirmFor = null },
            "Sign out?",
            if (signingOut) "Signing out…" else "Sign out",
            {
                if (!signingOut) {
                    signingOut = true
                    // Drop the cached name/photo/registration with the
                    // account: keyed by user it never showed for another
                    // account, but it also never left process memory after
                    // sign-out.
                    lastSettingsProfile = null
                    scope.launch {
                        try {
                            signOut().join()
                        } finally {
                            // Still here (demo-preview exit restored the real
                            // account, or this screen outlived sign-out):
                            // unlock for a retry. On success the shell has
                            // already moved to the login screen.
                            signingOut = false
                            confirmFor = null
                        }
                    }
                }
            },
            icon = Lucide.LogOut.autoMirrored(),
            danger = true,
            confirmEnabled = !signingOut,
            dismissEnabled = !signingOut,
            confirmTag = "settings.sign_out.confirm",
        ) { Text(if (confirmSnapshot.third) "The demo account and its offline sample data will be removed from this phone." else "Your saved login and offline data will be removed from this phone. To use a different ERP account, sign in with it on the login screen after signing out.") }
    }
}

@Composable
fun rememberSettingsRows(page: SettingsPage): List<SettingRow> {
    val env = LocalSettingsEnv.current
    val caps = Platform.actions.capabilities
    val debuggable = isDebugBuild()
    val dndAccess by rememberOnResume(true) { caps.classMode && env.classModeSupported() && env.classModeGranted() }
    val livePromoted by rememberOnResume(true) { caps.liveUpdates && env.liveUpdatesPromotable() }
    val semesters = SemesterChoice.semesters
    // host.demo (Rust rows + erpCopy below) judges the same identities as
    // the account row and sign-out: the saved account username inside
    // isDemoAccount plus LocalUser as the extra identity, any real one
    // winning — otherwise the rows could say demo/sample while the rest
    // of Settings says signed in (or the reverse) mid sign-in/out.
    val host = SettingsHost(
        demo = isDemoAccount(LocalUser.current),
        rejected = AppStore.view.account.rejected,
        liveUpdates = caps.liveUpdates && env.liveUpdatesSupported(),
        classMode = caps.classMode && env.classModeSupported(),
        assistant = caps.assistant && isAssistantSupported(),
        httpEngine = caps.httpEngineToggle,
        debuggable = debuggable,
        otpReady = false,
        otpWarning = null,
        dndAccess = dndAccess,
        livePromoted = livePromoted,
        semester = semesters?.items?.firstOrNull { it.id == semesters.selected }?.let(::shortSemesterName),
        backupAvailable = false, // No server backup exists in MITAOE Mate.
        connectedApps = false,
        proxy = false,
    )
    val settings = Settings.current
    // Both halves, as Rust's developer_unlocked: debuggable alone must not
    // surface the entry in a locked debug build either.
    val developerUnlocked = debuggable && settings.developerEnabled
    return remember(page, settings, host) {
        settingsRows(page, settings, host)
            // The account row is drawn by SettingsScreen itself (always reachable, demo
            // included); the Rust link is omitted in demo and carries legacy copy otherwise.
            .filterNot { it is SettingRow.Link && it.to == ACCOUNT }
            // Developer tools are debuggable-only and hidden until unlocked; Rust
            // now gates the entry on both, and this stays as defence in depth so a
            // stale/regressed row can never surface it in a release or locked build.
            .filterNot { !developerUnlocked && it is SettingRow.Link && it.to == DEVELOPER }
            // No credential entry in Settings: ERP sign-in (manual captcha)
            // lives on the login screen only, never a settings row.
            .filterNot { it is SettingRow.Action && it.action == SettingAction.SET_ACCOUNT }
            .map { it.erpCopy(host.demo, developerUnlocked) }
    }
}

@Composable
fun rememberSwitchEffects(): (SwitchKey, Boolean) -> Unit {
    val env = LocalSettingsEnv.current
    // AppScope, not the screen scope: SettingsGroup awaits the settings write before
    // calling this, so the refresh below reads the post-toggle value — and leaving
    // Settings while that write was queued must not cancel the refresh that cancels
    // (turning Live updates off) or re-posts it.
    val ask = rememberNotificationPermissionRequester { granted ->
        AppScope.logAction("settings.notifications", "ui.settings", "notification permission", mapOf("granted" to "$granted"))
        AppScope.launch { env.refreshLiveUpdates("live.settings") }
    }
    return { key, on ->
        when (key) {
            SwitchKey.CALCULATED_INSIGHTS, SwitchKey.SHOW_SKIP_ADVICE -> AppScope.launch { env.onInsightsChanged() }
            SwitchKey.LIVE_UPDATES -> if (on) ask() else AppScope.launch { env.refreshLiveUpdates("live.settings") }
            else -> Unit
        }
    }
}

@Composable
fun SettingsRows(
    page: SettingsPage,
    // Default to the full custom-row renderer: a no-op default silently blanks
    // any Custom/Block row a caller forgot to handle (the guide row below did).
    custom: @Composable (CustomRow) -> Unit = { SettingsCustomRow(it) },
) {
    val onSwitch = rememberSwitchEffects()
    rememberSettingsRows(page).groups().forEach { SettingsGroup(it, custom, onSwitch) }
}

@Composable
fun InsightsSetting() {
    // Onboarding: drop the attendance-guide row instead of drawing it — its tap
    // pushes a detail route the onboarding phase never renders, so it would
    // surface unexpectedly after Done. Filtering (not a blank custom slot)
    // also avoids the empty segment/gap the no-op renderer left in the group.
    val onSwitch = rememberSwitchEffects()
    rememberSettingsRows(SettingsPage.INSIGHTS)
        .filterNot { it is SettingRow.Custom && it.id == CustomRow.ATTENDANCE_GUIDE }
        .groups()
        .forEach { SettingsGroup(it, { id -> SettingsCustomRow(id) }, onSwitch) }
}

/**
 * The Rust settings rows still carry legacy ERP / MITAOE copy (their source is outside
 * this feature). Rewrite it at the render boundary so no screen in Settings or Developer
 * (which receives these rows) ever shows it; delete this once the rows themselves are
 * renamed. Demo rows also say "demo/sample" where the legacy text implied real ERP data.
 */
// Case-insensitive with word boundaries: the exact-case replaces let
// "backup"/"vit-ap"/"BACKUP" legacy copy through untouched, while a plain
// substring replace would corrupt any word merely containing the letters.
private val legacyErpPossessive = Regex("(?i)\\bERP's\\b")
private val legacyErp = Regex("(?i)\\bERP\\b")
private val legacyMitaoe = Regex("(?i)\\bMITAOE\\b")
private val legacyBackups = Regex("(?i)\\bBackups\\b")
private val legacyBackup = Regex("(?i)\\bBackup\\b")

private fun String.erpCopy(): String = replace(legacyErpPossessive, "ERP's")
    .replace(legacyErp, "ERP")
    .replace(legacyMitaoe, "MITAOE")
    .replace(legacyBackups, "MITAOE Mates")
    .replace(legacyBackup, "MITAOE Mate")

private fun RowItem.erpCopy(demo: Boolean, developerUnlocked: Boolean): RowItem {
    val detail = when {
        demo && tag == "settings.calculated_insights" -> "Totals, GPAs, projections, and calculators derived from demo sample data"
        demo && tag == "settings.activity" -> "Demo activity saved on this phone"
        // Defence in depth (Rust gates the summary too): while locked or in
        // release the entry is suppressed above, so never let a summary name it.
        // "Server" and the proxy part name rows this app renders as explicitly
        // unavailable (no server, no proxy setting), so the hub summary must
        // not advertise them as features either, unlocked or not.
        tag == "settings.group.advanced" ->
            detail.split(" · ").filterNot {
                it == "Server" || it == "How the app reaches ERP" || (!developerUnlocked && it == "Developer")
            }.joinToString(" · ").erpCopy()
        // Tunables for features MITAOE Mate does not have (no OTP is read or
        // filled, no connected app can ask this phone to sign in): the legacy
        // notes claim a Gmail/server OTP check and a connected-app prompt.
        tag == "dev.otp_poll_s" ->
            "Not used in MITAOE Mate: no OTP is read or filled in automatically"
        tag == "dev.session_answer_s" ->
            "Not used in MITAOE Mate: no connected app can ask this phone to sign in"
        // Background checking is forced off (ERP captcha; see BackgroundSyncSetting), so
        // "turn on Check for changes first" would send the student to a switch that can
        // never turn on. Say why it is unavailable instead; the row is forced disabled
        // in SettingRow.erpCopy below, whatever a legacy stored setting claims.
        tag == "dev.sync_now" -> if (demo) {
            "Not available in the demo: no ERP check runs in the background"
        } else {
            "Not available: ERP sign-in needs a captcha only you can solve"
        }
        else -> detail.erpCopy()
    }
    return RowItem(tag, icon, label.erpCopy(), detail, tone)
}

private fun SettingConfirm.erpCopy(): SettingConfirm =
    SettingConfirm(title.erpCopy(), body.erpCopy(), accept.erpCopy(), icon, danger, waitS)

private fun SettingRow.erpCopy(demo: Boolean, developerUnlocked: Boolean): SettingRow = when (this) {
    // The Developer page's Server section footer claims authenticated server
    // requests renewed with an on-phone key; there is no server (its rows
    // below already say so), so the footer must not claim one either.
    is SettingRow.Section -> SettingRow.Section(
        title?.erpCopy(),
        if (title == "Server" && footer?.startsWith("Requests are authenticated") == true) {
            "MITAOE Mate has no server: nothing is synced to one, and no server credential exists on this phone."
        } else {
            footer?.erpCopy()
        },
        note?.erpCopy(),
    )
    is SettingRow.Block, is SettingRow.Custom -> this
    is SettingRow.Switch -> SettingRow.Switch(item.erpCopy(demo, developerUnlocked), key, on, enabled, confirm?.erpCopy())
    is SettingRow.Link -> SettingRow.Link(item.erpCopy(demo, developerUnlocked), to)
    is SettingRow.Page -> SettingRow.Page(item.erpCopy(demo, developerUnlocked), page)
    // Sync now can never run while background checking is forced off; never render it
    // enabled (a legacy stored background_sync=true must not resurrect it).
    is SettingRow.Action -> SettingRow.Action(item.erpCopy(demo, developerUnlocked), action, enabled && action != SettingAction.SYNC_NOW, helper, confirm?.erpCopy())
    is SettingRow.Number -> SettingRow.Number(
        item.erpCopy(demo, developerUnlocked), key, value, shown.erpCopy(), defaultShown?.erpCopy(),
        // The edit dialog's note repeats the row detail (see RowItem.erpCopy):
        // for the not-used tunables keep only its "Default …; min to max" tail.
        if (item.tag == "dev.otp_poll_s" || item.tag == "dev.session_answer_s") {
            val detail = item.erpCopy(demo, developerUnlocked).detail
            note.substringAfter(". Default ", "").takeIf { it.isNotEmpty() }
                ?.let { "$detail. Default $it" } ?: detail
        } else {
            note.erpCopy()
        },
        min, max,
    )
}
