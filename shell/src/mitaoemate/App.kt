package mitaoemate

import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.*
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import kotlinx.coroutines.launch
import mitaoemate.core.AppPhase
import mitaoemate.core.ClientNotice
import mitaoemate.core.InstallChannel
import mitaoemate.core.PausedScope
import mitaoemate.data.AppCore
import mitaoemate.data.AppScope
import mitaoemate.data.InspectorOpener
import mitaoemate.data.LocalInspector
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.features.developer.FlowScreen
import mitaoemate.features.login.ChooseSemester
import mitaoemate.features.login.FetchOtpOverlay
import mitaoemate.features.login.OtpAutofillSheet
import mitaoemate.features.login.InviteGateScreen
import mitaoemate.features.login.LoginScreen
import mitaoemate.features.settings.LocalSettingsEnv
import mitaoemate.observability.Log
import mitaoemate.platform.Platform
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.ClientNoticeSheet
import mitaoemate.ui.DownloadFolderPrompt
import mitaoemate.ui.EmptyState
import mitaoemate.ui.INSIGHTS_SETTING
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalOpenInsights
import mitaoemate.ui.LocalOpenNotice
import mitaoemate.ui.LocalOpenOtpAutofill
import mitaoemate.ui.LocalOpenPaused
import mitaoemate.ui.LocalOpenUpdateUrl
import mitaoemate.ui.LocalPage
import mitaoemate.ui.LocalSignIn
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageHost
import mitaoemate.ui.PausedStatusSheet
import mitaoemate.ui.Route
import mitaoemate.ui.ToastHost
import mitaoemate.ui.noticeById
import mitaoemate.ui.tagsAsResourceIds

@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun App() {
    val session = AppStore.view.phase
    val host = LocalHostAppActions.current
    host.ReportAppDrawn { session !is AppPhase.Booting && session !is AppPhase.LoadingAccount }
    val user = session.user
    val signedIn = user != null
    val nav = rememberNav()
    LaunchedEffect(signedIn) {
        if (!signedIn && session !is AppPhase.Booting) nav.goTab(navTabs.first())
    }
    // A problem's "Sign in": signed in (ERP rejected the password, or turned the saved details
    // down), they are fixed on the Account page in place, so the cache stays; signed out, the
    // login screen is already up.
    val signIn: () -> Unit = remember(nav) {
        {
            if (AppStore.view.account.username != null) {
                Log.info("ui.shell", "update password")
                nav.push(Route.Screen(ACCOUNT))
            } else {
                Log.info("ui.shell", "sign in again")
                nav.goTab(navTabs.first())
            }
        }
    }
    val pageHost = remember { PageHost { title, tag, actions, content -> ShellPage(title, tag, actions, content) } }
    val inspector = remember(nav) { InspectorOpener { nav.push(Route.FlowLog(it)) } }
    val openInsights: () -> Unit = remember(nav) {
        {
            Log.info("ui.shell", "open insights setting")
            nav.push(Route.Screen(INSIGHTS_SETTING))
        }
    }
    val clientConfig = AppStore.view.clientConfig
    val remoteUpdate = clientConfig.update
    val isDemo = AppStore.view.account.demo
    // At most one status sheet: opening either closes the other.
    var openNotice by remember { mutableStateOf<ClientNotice?>(null) }
    var openPaused by remember { mutableStateOf<PausedScope?>(null) }
    var openOtpAutofill by remember { mutableStateOf(false) }
    val showNotice: (ClientNotice) -> Unit = remember {
        { notice ->
            openPaused = null
            openNotice = notice
        }
    }
    val openVtop = { Platform.actions.openUrl("https://mitaoe.mastersofterp.in") }
    var offlineReadOverride by remember { mutableStateOf(false) }
    LaunchedEffect(remoteUpdate?.forceUpdate) {
        if (remoteUpdate?.forceUpdate != true) offlineReadOverride = false
    }
    val showUpdateRequired = host.updateBlocked || (!isDemo && remoteUpdate?.forceUpdate == true && !offlineReadOverride)
    val settingsEnv = remember(host) { host.makeSettingsEnv() }
    CompositionLocalProvider(
        LocalNav provides nav,
        LocalPage provides pageHost,
        LocalSettingsEnv provides settingsEnv,
        LocalInspector provides inspector,
        LocalSignIn provides signIn,
        LocalOpenInsights provides openInsights,
        LocalOpenNotice provides showNotice,
        LocalOpenOtpAutofill provides {
            if (!isDemo) openOtpAutofill = true
        },
        LocalOpenPaused provides { paused ->
            openNotice = null
            openPaused = paused
        },
        LocalOpenUpdateUrl provides { url -> host.openUpdateUrl(url) },
        LocalUser provides user,
    ) {
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).tagsAsResourceIds()) {
            if (showUpdateRequired) {
                val effectiveRemote = remoteUpdate.takeIf { !host.updateBlocked }
                val linkedNotice = effectiveRemote?.noticeId?.let { clientConfig.noticeById(it) }
                val canBrowseOffline = effectiveRemote?.allowOfflineRead == true && session is AppPhase.Ready
                UpdateRequired(
                    remoteUpdate = effectiveRemote,
                    config = clientConfig,
                    canBrowseOffline = canBrowseOffline,
                    onBrowseOffline = if (canBrowseOffline) ({ offlineReadOverride = true }) else null,
                    onReadNote = linkedNotice?.let { notice -> { showNotice(notice) } },
                    linkedNotice = linkedNotice,
                )
            } else {
                when (val s = session) {
                    AppPhase.Booting, is AppPhase.LoadingAccount -> {}
                    is AppPhase.BootFailed -> EmptyState(Lucide.TriangleAlert, "Couldn't start", Modifier.align(Alignment.Center), message = s.message)
                    AppPhase.SignedOut -> {
                        // Rust's status moves the app on once signed in; addresses a sign-out couldn't
                        // leave (offline) are left now, not at the next start.
                        LoginScreen { AppCore.leaveOldForwarding() }
                        (nav.top as? Route.FlowLog)?.let {
                            host.HostBackHandler { nav.pop() }
                            FlowScreen(it.flow)
                        }
                    }
                    is AppPhase.InviteGate -> InviteGateScreen(s.status)
                    is AppPhase.PickingSemester -> ChooseSemester()
                    is AppPhase.Onboarding -> Onboarding {
                        AppScope.launch { attempt { coreFlow("onboarding.done") { core, f -> core.onboardingDone(f) } } }
                    }
                    is AppPhase.Ready -> Shell(nav)
                }
                FetchOtpOverlay()
                VitianExpiredPrompt(nav, suppressed = openNotice != null || openPaused != null)
                val forcedOverridePill = if (offlineReadOverride && !isDemo && remoteUpdate?.forceUpdate == true) {
                    UpdatePill.RemoteAvailable(
                        version = remoteUpdate.latestVersion,
                        note = remoteUpdate.note ?: "Update required to keep syncing",
                        url = remoteUpdate.updateUrl,
                        isSideload = clientConfig.installChannel != InstallChannel.PLAY,
                    )
                } else {
                    null
                }
                UpdatePillHost(
                    overridePill = forcedOverridePill,
                    onOverrideStart = if (forcedOverridePill != null) ({ host.openUpdateUrl(forcedOverridePill.url) }) else null,
                    onOverrideClick = if (forcedOverridePill != null) ({ host.openUpdateUrl(forcedOverridePill.url) }) else null,
                    overrideDismissible = false,
                    isForcedOffline = forcedOverridePill != null,
                )
                ToastHost()
                DownloadFolderPrompt()
            }
            if (openOtpAutofill) {
                OtpAutofillSheet(onDismiss = { openOtpAutofill = false })
            }
            openNotice?.let { notice ->
                ClientNoticeSheet(
                    notice = notice,
                    config = clientConfig,
                    onDismiss = { openNotice = null },
                    onUpdate = { url ->
                        openNotice = null
                        host.openUpdateUrl(url)
                    },
                    onOpenVtop = {
                        openNotice = null
                        openVtop()
                    },
                )
            }
            openPaused?.let { paused ->
                PausedStatusSheet(
                    paused = paused,
                    config = clientConfig,
                    onDismiss = { openPaused = null },
                    onUpdate = { url ->
                        openPaused = null
                        host.openUpdateUrl(url)
                    },
                    onOpenVtop = if (paused.isVtopScope) {
                        {
                            openPaused = null
                            openVtop()
                        }
                    } else {
                        null
                    },
                    onCleared = { openPaused = null },
                )
            }
        }
    }
}

private val AppPhase.user: String?
    get() = when (this) {
        AppPhase.Booting, is AppPhase.BootFailed, AppPhase.SignedOut -> null
        is AppPhase.LoadingAccount -> user
        is AppPhase.InviteGate -> user
        is AppPhase.PickingSemester -> user
        is AppPhase.Onboarding -> user
        is AppPhase.Ready -> user
    }
