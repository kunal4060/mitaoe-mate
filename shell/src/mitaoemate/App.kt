package mitaoemate

import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.*
import androidx.compose.ui.*
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import kotlinx.coroutines.launch
import mitaoemate.core.AppPhase
import mitaoemate.core.ClientNotice
import mitaoemate.core.InstallChannel
import mitaoemate.core.PausedScope
import mitaoemate.data.AppScope
import mitaoemate.data.InspectorOpener
import mitaoemate.data.LocalInspector
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.features.developer.FlowScreen
import mitaoemate.data.signOut
import mitaoemate.features.login.ChooseSemester
import mitaoemate.features.login.FfiLoginFlowGateway
import mitaoemate.features.login.LoginScreen
import mitaoemate.features.settings.LocalSettingsEnv
import mitaoemate.observability.Log
import mitaoemate.platform.Platform
import mitaoemate.platform.isTrustedUpdateUrl
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.ClientNoticeSheet
import mitaoemate.ui.DownloadFolderPrompt
import mitaoemate.ui.EmptyState
import mitaoemate.ui.INSIGHTS_SETTING
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalOpenInsights
import mitaoemate.ui.LocalOpenNotice
import mitaoemate.ui.LocalOpenPaused
import mitaoemate.ui.LocalOpenUpdateUrl
import mitaoemate.ui.LocalPage
import mitaoemate.ui.LocalSignIn
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageHost
import mitaoemate.ui.PausedStatusSheet
import mitaoemate.ui.Route
import mitaoemate.ui.ToastHost
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast
import mitaoemate.ui.dismissNoticeOnce
import mitaoemate.ui.noticeById
import mitaoemate.ui.pausedFor
import mitaoemate.ui.tagsAsResourceIds

@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun App() {
    val session = AppStore.view.phase
    val host = LocalHostAppActions.current
    host.ReportAppDrawn { session !is AppPhase.Booting && session !is AppPhase.LoadingAccount }
    val user = session.user
    val nav = rememberNav()
    // Real-login gateway for the login screen: wired over the core
    // session owner's login exports (fetchLoginChallenge /
    // refreshLoginCaptcha / submitLogin) and passed in, but
    // REAL_ERP_LOGIN_ENABLED (features/login) is still false, so the form
    // stays unreachable and this build remains demo-only. Constructing it
    // touches nothing; the core resolves lazily on first use.
    val loginFlow = remember { FfiLoginFlowGateway() }
    // A sign-in the core has already installed (demo, real submit, or an
    // AlreadySignedIn challenge fetch): the signed-in screen itself comes
    // from the core phase transition below (SignedOut gives way to
    // PickingSemester/Onboarding/Ready as Rust pushes), never from
    // navigation here. This only resets the stack to the root tab, so a
    // FlowLog pushed over the login screen — or a restored deep stack —
    // does not resurface inside the new session.
    val onSignedIn: () -> Unit = remember(nav) {
        {
            Log.info("ui.shell", "signed in; resetting to root tab")
            nav.goTab(navTabs.first())
        }
    }
    // Reset to the root tab on entering SignedOut, keyed on that phase itself: keying on
    // signed-in-ness missed the cold-start Booting -> SignedOut transition (no user in
    // either), so a restored deep stack survived boot and resurfaced after sign-in.
    // Booting -> LoadingAccount/Ready never flips this, so a signed-in restore keeps its
    // stack; staying in SignedOut doesn't re-run it, so a FlowLog pushed over the login
    // screen (rendered below) isn't wiped either.
    val signedOut = session is AppPhase.SignedOut
    LaunchedEffect(signedOut) {
        if (signedOut) nav.goTab(navTabs.first())
    }
    // A problem's "Sign in": ERP login is hard-disabled in this demo-only build, so this
    // only opens the Account page's explanation (no credential fields there either).
    val signIn: () -> Unit = remember(nav) {
        {
            if (AppStore.view.account.username != null) {
                Log.info("ui.shell", "account (login disabled)")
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
    // Demo-only build, fail closed at the shell too: a restored non-demo account must never
    // render (or browse offline past a forced update), whatever order Rust's pushes and the
    // boot gate land in. Either slice naming one blocks — the phase user, or the signed-in
    // account user, judged by identity as in DemoGate, not by standing: during sign-in/out
    // transitions the account can already name DEMO2026 before its standing flips to Demo,
    // and that must not flash the blocked screen. A real username blocks whatever the
    // standing says.
    val accountUser = AppStore.view.account.username
    // Demo by identity too, not standing alone (same judging as blockedNonDemo below):
    // DEMO2026 named before its standing flips to Demo must not flash the forced-update
    // gate (or its offline pill) that the demo account is exempt from.
    val demoIdentity = listOf(user, accountUser).any { it?.equals("DEMO2026", ignoreCase = true) == true }
    val blockedNonDemo = (user != null && !user.equals("DEMO2026", ignoreCase = true)) ||
        (accountUser != null && !accountUser.equals("DEMO2026", ignoreCase = true))
    // At most one status sheet: opening either closes the other.
    var openNotice by remember { mutableStateOf<ClientNotice?>(null) }
    var openPaused by remember { mutableStateOf<PausedScope?>(null) }
    val showNotice: (ClientNotice) -> Unit = remember {
        { notice ->
            openPaused = null
            openNotice = notice
        }
    }
    // Remembered like showNotice above: these two feed static composition locals, so a
    // fresh lambda on every App recomposition (every Rust push) invalidated the whole
    // subtree under the provider instead of only the screens reading the changed state.
    val showPaused: (PausedScope) -> Unit = remember {
        { paused ->
            openNotice = null
            openPaused = paused
        }
    }
    val openUpdateUrl: (String) -> Unit = remember(host) {
        { url -> host.openUpdateUrl(url) }
    }
    // A refused open (no browser) must say so: the sheet that offered this
    // has already closed, so a silent false reads as a dead tap.
    val openErp = {
        if (!Platform.actions.openUrl("https://mitaoe.mastersofterp.in")) {
            showToast("Couldn't open the ERP site", "No browser could open it. Try again.", tone = ToastTone.Error)
        }
    }
    // "Browse saved offline data" is consent to bypass one specific forced update, not
    // forced updates in general, so key the override on that update's identity (build
    // floor, target build/version, update URL) and the terms it was offered under (still
    // forced, offline read still allowed, no host store block superseding it, matching
    // effectiveRemote below). A later config that raises the target or revokes
    // allowOfflineRead while forceUpdate stays true recreates it as false during
    // composition, so UpdateRequired returns at once; resetting only when forceUpdate
    // flipped let the old tap bypass the new gate (and its pill). Note/notice wording is
    // not part of the identity, so editing it doesn't throw the user back to the gate.
    var offlineReadOverride by remember(
        remoteUpdate?.minBuild,
        remoteUpdate?.latestBuild,
        remoteUpdate?.latestVersion,
        remoteUpdate?.updateUrl,
        remoteUpdate?.forceUpdate,
        remoteUpdate?.allowOfflineRead,
        // The channel is part of the terms: the same URL is a different destination
        // (Play vs APK vs none) when the channel changes under the override.
        clientConfig.installChannel,
        host.updateBlocked,
        // Consent is the account's, given from Ready (the only phase the button is
        // offered in): signing out/in as someone else, or leaving Ready, must not
        // inherit the bypass under the same update identity.
        user,
        accountUser,
        session is AppPhase.Ready,
    ) { mutableStateOf(false) }
    val showUpdateRequired = host.updateBlocked || (!isDemo && !demoIdentity && remoteUpdate?.forceUpdate == true && !offlineReadOverride)
    val settingsEnv = remember(host) { host.makeSettingsEnv() }
    CompositionLocalProvider(
        LocalNav provides nav,
        LocalPage provides pageHost,
        LocalSettingsEnv provides settingsEnv,
        LocalInspector provides inspector,
        LocalSignIn provides signIn,
        LocalOpenInsights provides openInsights,
        LocalOpenNotice provides showNotice,
        LocalOpenPaused provides showPaused,
        LocalOpenUpdateUrl provides openUpdateUrl,
        LocalUser provides user,
    ) {
        Box(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).tagsAsResourceIds()) {
            if (blockedNonDemo) {
                EmptyState(
                    Lucide.TriangleAlert,
                    "Sign-in isn't available",
                    Modifier.align(Alignment.Center),
                    message = "ERP login is disabled in this demo-only build. Sign out to return to the demo.",
                    action = { TextButton({ signOut() }) { Text("Sign out") } },
                )
            } else if (showUpdateRequired) {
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
                        // The core phase transition moves the app on once signed in (the
                        // session is installed in Rust before onSignedIn fires; it only
                        // resets the nav stack). Addresses a sign-out couldn't leave
                        // (offline) are left now, not at the next start.
                        LoginScreen(loginFlow = loginFlow, onSignedIn = onSignedIn)
                        (nav.top as? Route.FlowLog)?.let {
                            host.HostBackHandler { nav.pop() }
                            FlowScreen(it.flow)
                        }
                    }
                    // MITAOE Mate has no invite gate; if older saved state surfaces this phase,
                    // say so plainly instead of asking for a code that does not exist.
                    is AppPhase.InviteGate -> EmptyState(
                        Lucide.TriangleAlert,
                        "Sign-in isn't available",
                        Modifier.align(Alignment.Center),
                        message = "MITAOE Mate doesn't use invite codes, and ERP login is disabled in this demo-only build. Sign out to return to the demo.",
                        action = { TextButton({ signOut() }) { Text("Sign out") } },
                    )
                    is AppPhase.PickingSemester -> {
                        ChooseSemester()
                        // The problem banner's Details pushes FlowLog; render it here too,
                        // or that tap is dead in this phase (as it was).
                        (nav.top as? Route.FlowLog)?.let {
                            host.HostBackHandler { nav.pop() }
                            FlowScreen(it.flow)
                        }
                    }
                    is AppPhase.Onboarding -> {
                        Onboarding {
                            AppScope.launch { attempt { coreFlow("onboarding.done") { core, f -> core.onboardingDone(f) } } }
                        }
                        // As in SignedOut/PickingSemester: a FlowLog on top of the
                        // restored stack must render (and back must pop it), not
                        // sit invisible over onboarding with back exiting the app.
                        (nav.top as? Route.FlowLog)?.let {
                            host.HostBackHandler { nav.pop() }
                            FlowScreen(it.flow)
                        }
                    }
                    is AppPhase.Ready -> Shell(nav)
                }
                // No pill when there is nowhere for its Update button to go
                // (no update destination / empty URL): a dead button is worse
                // than no reminder, and the gate itself returns next launch.
                val forcedOverridePill = if (
                    offlineReadOverride && !isDemo && !demoIdentity && remoteUpdate?.forceUpdate == true &&
                    isTrustedUpdateUrl(remoteUpdate.updateUrl, clientConfig.installChannel)
                ) {
                    UpdatePill.RemoteAvailable(
                        version = remoteUpdate.latestVersion,
                        note = remoteUpdate.note ?: "Update required to keep syncing",
                        url = remoteUpdate.updateUrl,
                        isSideload = clientConfig.installChannel == InstallChannel.SIDELOAD ||
                            clientConfig.installChannel == InstallChannel.DEBUG,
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
                DownloadFolderPrompt()
            }
            // Toasts are global feedback (a failed sign-out from the blocked gate above,
            // an update that could not open): composed only in the else branch they were
            // dropped exactly on the two gates where the student most needs the reason.
            ToastHost()
            // The sheets show the notice/pause as the config now has it, not the
            // copy from the tap (the login screen's sheet already resolves live):
            // a config refresh landing while a sheet is open could revise the
            // wording/URL (dismiss then used the stale revision), lift the pause,
            // or revoke the notice outright, and the stale sheet still offered
            // its update link. A revoked notice / lifted pause closes its sheet.
            val liveNotice = openNotice?.let { opened ->
                clientConfig.notices.firstOrNull { it.id == opened.id } ?: clientConfig.noticeById(opened.id)
            }
            LaunchedEffect(openNotice, liveNotice) {
                if (openNotice != null && liveNotice == null) openNotice = null
            }
            liveNotice?.let { notice ->
                ClientNoticeSheet(
                    notice = notice,
                    config = clientConfig,
                    onDismiss = { openNotice = null },
                    onUpdate = { url ->
                        openNotice = null
                        host.openUpdateUrl(url)
                    },
                    onOpenErp = {
                        openNotice = null
                        openErp()
                    },
                    onDismissNotice = if (notice.dismissible) {
                        {
                            openNotice = null
                            dismissNoticeOnce(notice)
                        }
                    } else {
                        null
                    },
                )
            }
            val livePaused = openPaused?.let { opened -> clientConfig.pausedFor(opened.scope) }
            LaunchedEffect(openPaused, livePaused) {
                if (openPaused != null && livePaused == null) openPaused = null
            }
            livePaused?.let { paused ->
                PausedStatusSheet(
                    paused = paused,
                    config = clientConfig,
                    onDismiss = { openPaused = null },
                    onUpdate = { url ->
                        openPaused = null
                        host.openUpdateUrl(url)
                    },
                    onOpenErp = if (paused.isErpScope) {
                        {
                            openPaused = null
                            openErp()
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
