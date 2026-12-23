package mitaoemate.features.erp

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.*
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.LogIn
import com.composables.icons.lucide.Lucide
import kotlin.coroutines.resume
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import mitaoemate.core.SettingChange
import mitaoemate.core.SwitchKey
import mitaoemate.core.ErpRecentPage
import mitaoemate.data.AppCore
import mitaoemate.data.Settings
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.data.orNull
import mitaoemate.data.problemOf
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.platform.nanoTime
import mitaoemate.ui.AppDialog
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ProblemView
import mitaoemate.ui.Space
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.showToast

private const val SRC = ERP_LOG_SRC

/** A cancellable job plus a sequence, so a slower earlier run cannot overwrite a later one. */
private class JobSlot(var job: Job? = null, var sequence: Long = 0L)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ErpScreen() {
    val scope = rememberCoroutineScope()
    val background = MaterialTheme.colorScheme.background
    var webState by remember { mutableStateOf(ErpWebState()) }
    val prepare = remember { JobSlot() }
    val pullJob = remember { JobSlot() }
    val recentSlot = remember { JobSlot() }
    val searchSlot = remember { JobSlot() }
    val savedSlot = remember { JobSlot() }
    // Visit writes reach Rust in visit order, not IO completion order: the
    // sequence below only guards the shown list, so two quick visits could
    // still leave the earlier page on top of the stored recents.
    val recentMutex = remember { Mutex() }
    // A toggle whose settings write has not published its final value yet:
    // an intermediate publish (the first of a double-tap) must not revert
    // the page to a value the student has already toggled past.
    var pendingCompact by remember { mutableStateOf<Boolean?>(null) }
    var pendingDesktop by remember { mutableStateOf<Boolean?>(null) }
    // Dark pages follow the app theme until toggled; a theme change while the screen
    // is open re-derives it instead of leaving the page in the old theme's mode.
    var dark by remember(background) { mutableStateOf(background.luminance() < 0.5f) }
    val compact = Settings.current.erpCompact
    val desktop = Settings.current.erpDesktop

    var recent by remember { mutableStateOf(emptyList<ErpPage>()) }
    var searching by remember { mutableStateOf(false) }
    var sidebar by remember { mutableStateOf<List<ErpPage>?>(null) }
    var saved by remember { mutableStateOf<String?>(null) }
    val assets = rememberErpAssetCache()
    val pull = rememberPullToRefreshState()
    val pullPx = with(LocalDensity.current) { PullToRefreshDefaults.PositionalThreshold.toPx() }
    val haptics = rememberHaptics()
    LaunchedEffect(pull) { snapshotFlow { pull.distanceFraction >= 1f }.drop(1).collect { if (it) haptics.threshold() } }

    lateinit var controller: ErpBrowserController

    fun dispatch(event: ErpWebEvent) {
        val transition = webState.reduce(event, nanoTime() / 1_000_000L)
        webState = transition.state
        for (effect in transition.effects) {
            when (effect) {
                ErpWebEffect.DestroyView -> controller.destroy()
                ErpWebEffect.CancelPrepare -> {
                    prepare.job?.cancel()
                    prepare.job = null
                }
                is ErpWebEffect.Prepare -> {
                    prepare.job?.cancel()
                    prepare.job = scope.launch {
                        var id = ""
                        attempt {
                            flow(effect.flowName) { flowId ->
                                id = flowId
                                controller.flow = flowId
                                // The web view shares the app's cookie store: a session Rust confirmed
                                // against ERP (never a credential replay) is all it needs.
                                val fresh = withContext(Dispatchers.IO) { AppCore.await().webSession(flowId, effect.force) }
                                Log.info(SRC, "session ready", flowId, mapOf("force" to effect.force.toString()))
                                dispatch(ErpWebEvent.PrepareSucceeded(effect.requestId, fresh))
                            }
                        }.onFailure { e ->
                            val problem = problemOf(e, id)
                            Log.warn(SRC, "not opened: ${e::class.simpleName}", id)
                            dispatch(ErpWebEvent.PrepareFailed(effect.requestId, problem))
                        }
                    }
                }
                is ErpWebEffect.OpenSession -> controller.open(effect.session)
            }
        }
    }

    fun reload(trigger: String) {
        scope.launch { flow("erp.reload") { id -> Log.info(SRC, "reload", id, mapOf("trigger" to trigger)); controller.reload() } }
    }

    controller = rememberErpBrowserController(
        onLoginPage = { dispatch(ErpWebEvent.LoginPageHit) },
        onAuthenticated = { dispatch(ErpWebEvent.Authenticated) },
        onLost = { lostFlow -> dispatch(ErpWebEvent.RenderProcessLost(lostFlow)) },
    )
    controller.onVisit = { page ->
        // Payment pages are never recorded as recents (Rust refuses and purges
        // them too), and neither is a visit that is not a menu page at all
        // (a javascript:/off-ERP data-url, a blank title).
        if (!isBlockedErpPage(page) && page.title.isNotBlank() && isSafeErpMenuUrl(page.url) &&
            !isErpDownloadMenuUrl(page.url)
        ) {
            val sequence = ++recentSlot.sequence
            scope.launch {
                recentMutex.withLock {
                    orNull { coreFlow("erp.visit") { c, f -> c.erpVisited(f, ErpRecentPage(page.url, page.title, page.section)) } }
                        ?.let {
                            // A slower earlier visit (or the initial load) must not regress recents.
                            if (recentSlot.sequence == sequence) {
                                recent = it.map(::erpPage).withoutBlockedErpPages()
                                    .filterNot { page -> isErpDownloadMenuUrl(page.url) }
                            }
                        }
                }
            }
        }
    }
    controller.onPull = { d ->
        // One snap at a time: queued snaps landing out of order jitter the indicator,
        // and a snap after pull-end would resurrect it.
        pullJob.job?.cancel()
        // Clamp both ends and guard the divisor: a negative or NaN fraction (a zero
        // threshold, an overscroll bounce) must not reach the indicator's snap.
        val fraction = if (pullPx > 0f && d.isFinite()) (d / pullPx).coerceIn(0f, 1.5f) else 0f
        pullJob.job = scope.launch { pull.snapTo(fraction) }
    }
    controller.onPullEnd = { d ->
        pullJob.job?.cancel()
        pullJob.job = null
        // Stored like a snap, so a new pull cancels the hide instead of
        // fighting it for the indicator.
        if (d >= pullPx) {
            reload("pull")
            // A reload that cannot run yet (iOS cookie sync) never toggles
            // reloading, so nothing would hide the indicator; check shortly
            // after, and a new pull cancels this like any other snap.
            pullJob.job = scope.launch {
                delay(300)
                if (!controller.reloading) pull.animateToHidden()
            }
        } else {
            pullJob.job = scope.launch { pull.animateToHidden() }
        }
    }
    var wasReloading by remember { mutableStateOf(false) }
    LaunchedEffect(controller.reloading) {
        if (controller.reloading) {
            wasReloading = true
        } else {
            if (wasReloading && controller.error == null && webState.phase is ErpWebPhase.Active) haptics.confirm()
            wasReloading = false
            pullJob.job?.cancel()
            pullJob.job = scope.launch { pull.animateToHidden() }
        }
    }
    // A theme or settings change while the screen is open reaches the live page too,
    // not only the next page load's injection. Assigned here, not in composition:
    // recompositions (progress ticks) must not revert a toggle whose settings write
    // has not published yet.
    LaunchedEffect(dark, compact, desktop) {
        controller.dark = dark
        if (pendingCompact == null || compact == pendingCompact) {
            controller.compact = compact
            pendingCompact = null
        }
        if (pendingDesktop == null || desktop == pendingDesktop) {
            controller.desktop = desktop
            pendingDesktop = null
        }
        controller.applyPreferences()
    }

    LaunchedEffect(Unit) {
        val sequence = ++recentSlot.sequence
        val loaded = recentMutex.withLock { orNull { recentPages() }.orEmpty() }
        if (recentSlot.sequence == sequence) recent = loaded
    }
    LaunchedEffect(Unit) { dispatch(ErpWebEvent.Open) }
    DisposableEffect(Unit) {
        onDispose {
            prepare.job?.cancel()
            controller.destroy()
        }
    }

    val phase = webState.phase
    val ready = phase is ErpWebPhase.Active
    // The search sheet must not outlive the Active page it was opened from:
    // a login bounce into auto-relogin left it over the loading screen, and
    // picking a page there drove openMenu against the login page mid-relogin.
    LaunchedEffect(ready) { if (!ready) searching = false }
    // Back steps through ERP's pages (closing an overlay first) while there is one to go back to;
    // otherwise it is the app's back (predictive) and the screen closes. The arrow always closes.
    val close = rememberErpBackHandler(enabled = ready && controller.canStepBack) { onUnhandled ->
        controller.back { handled -> if (!handled) onUnhandled() }
    }

    Scaffold(
        topBar = {
            ErpToolbar(
                // Off ERP, the ERP page title would be a lie over someone else's page.
                title = controller.address?.takeIf { !it.erp }?.host ?: controller.page?.title ?: "ERP",
                address = controller.address,
                enabled = ready,
                onClose = close,
                onHome = { controller.home() },
                saved = saved,
                onMenu = {
                    val sequence = ++savedSlot.sequence
                    scope.launch {
                        // A cache-size read failure shows nothing, never crashes
                        // the screen; a slower earlier read (or one started
                        // before a clear) must not resurrect a stale size.
                        val size = orNull { withContext(Dispatchers.IO) { formatBytes(assets.bytes()) } }
                        if (savedSlot.sequence == sequence) saved = size
                    }
                },
                onClearSaved = {
                    // Invalidate any in-flight size read and drop the shown
                    // size at once: it described files that are being cleared,
                    // and the next menu open re-reads whatever remains.
                    savedSlot.sequence++
                    saved = null
                    scope.launch {
                        val cleared = orNull {
                            flow("erp.clear_saved") { id ->
                                withContext(Dispatchers.IO) { assets.clear() }
                                Log.info(SRC, "saved files cleared", id)
                            }
                        }
                        if (cleared == null) {
                            showToast("Couldn't clear saved files", "ERP will keep using the files it has.")
                        } else {
                            // A size read started while the clear ran may have
                            // measured files that no longer exist; invalidate
                            // it and drop the shown size until the next open.
                            savedSlot.sequence++
                            saved = null
                            // The clear may land after a sign-out bounce: reloading
                            // then would reload the login/relogin page, and the
                            // toast would claim a reload that must not happen.
                            if (webState.phase is ErpWebPhase.Active) {
                                showToast("Reloading ERP", "ERP's site files will reload fresh.")
                                reload("clear_saved")
                            } else {
                                showToast("Saved files cleared", "ERP's site files will reload fresh next time.")
                            }
                        }
                    }
                },
                onSearch = {
                    sidebar = null
                    searching = true
                    val sequence = ++searchSlot.sequence
                    scope.launch {
                        flow("erp.search") { id ->
                            // A page list that never answers must not spin in the sheet
                            // forever, and a superseded search must not overwrite a newer one.
                            val pages = withTimeoutOrNull(10_000L) {
                                // A platform callback that fires twice (or after the
                                // timeout) must not resume a dead continuation.
                                suspendCancellableCoroutine { done ->
                                    controller.pages { if (done.isActive) done.resume(it) }
                                }
                            }.orEmpty()
                            if (searchSlot.sequence == sequence) sidebar = pages
                            Log.info(SRC, "search pages", id, mapOf("pages" to pages.size.toString(), "recent" to recent.size.toString()))
                        }
                    }
                },
                toggles = listOf(
                    ErpToggle("dark", "Dark pages", dark) {
                        dark = !dark
                        controller.dark = dark
                        controller.applyPreferences()
                    },
                    ErpToggle("compact", "Compact view", pendingCompact ?: compact) {
                        // The settings write publishes asynchronously, so the target is
                        // read from the controller's live field: a fast double-tap
                        // toggles twice instead of setting the same value twice, and
                        // the page updates now rather than when the write lands.
                        val target = !controller.compact
                        pendingCompact = target
                        Settings.set(SettingChange.Switch(SwitchKey.ERP_COMPACT, target))
                        controller.compact = target
                        controller.applyPreferences()
                    },
                    ErpToggle("desktop", "Desktop mode", pendingDesktop ?: desktop) {
                        val target = !controller.desktop
                        pendingDesktop = target
                        Settings.set(SettingChange.Switch(SwitchKey.ERP_DESKTOP, target))
                        controller.desktop = target
                        controller.applyPreferences()
                    },
                ),
            )
        },
        containerColor = background,
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding)) {
            // The view starts while the session is prepared, so its start-up overlaps the network work.
            ErpWebSurface(
                state = webState,
                controller = controller,
                background = background,
                onViewAttached = { generation -> dispatch(ErpWebEvent.ViewAttached(generation)) },
                modifier = Modifier.fillMaxSize().testTag("erp.web"),
            )
            if (ready) PullToRefreshDefaults.LoadingIndicator(pull, controller.reloading, Modifier.align(Alignment.TopCenter).testTag("erp.pull"))
            if (ready && controller.busy) {
                val bar = Modifier.fillMaxWidth().align(Alignment.TopCenter).testTag("erp.progress")
                if (controller.pageLoading && controller.progress in 1..99) LinearWavyProgressIndicator({ controller.progress / 100f }, bar)
                else LinearWavyProgressIndicator(bar)
            }
            if (ready && !controller.hasContent) {
                Box(Modifier.fillMaxSize().background(background), Alignment.Center) { LoadingIndicator() }
            }
            val notice = controller.error
            if (ready && notice != null) {
                Column(
                    Modifier.fillMaxWidth().padding(Space.md).clip(MaterialTheme.shapes.large)
                        .background(MaterialTheme.colorScheme.surfaceContainerHigh)
                        .border(1.dp, MaterialTheme.colorScheme.outlineVariant, MaterialTheme.shapes.large)
                        .padding(Space.lg)
                        // The notice appears over the page (a payment refusal,
                        // a load failure): TalkBack must hear it without the
                        // student hunting for it. The live-region node itself
                        // carries the words, as ProblemBanner/Toast learned —
                        // the Text below is an unmerged descendant.
                        .semantics {
                            contentDescription = notice
                            liveRegion = LiveRegionMode.Polite
                        }
                        .testTag("erp.notice"),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(notice, style = MaterialTheme.typography.bodyMedium, textAlign = TextAlign.Center)
                    Button({ controller.home(reload = true) }, Modifier.padding(top = Space.md).testTag("erp.notice.home"), variant = ButtonVariant.Outline) { Text("Open Home") }
                }
            }
            when (phase) {
                is ErpWebPhase.Failed -> Box(Modifier.fillMaxSize().background(background), Alignment.Center) {
                    ProblemView(phase.problem, onRetry = { dispatch(ErpWebEvent.Retry) })
                }
                is ErpWebPhase.Crashed -> Box(Modifier.fillMaxSize().background(background), Alignment.Center) {
                    ProblemView(phase.problem, onRetry = { dispatch(ErpWebEvent.Retry) })
                }
                is ErpWebPhase.Preparing -> ErpLoading(phase.force)
                is ErpWebPhase.WaitingForView -> ErpLoading(phase.recovery == ErpRecovery.AutoRelogin)
                is ErpWebPhase.Active -> {}
            }
        }
    }

    if (searching) {
        ErpSearch(sidebar, recent, onSelect = { page ->
            searching = false
            // Search never lists a payment or write page; this refuses one again
            // if it is ever picked, with the notice rather than a silent sheet
            // dismissal. Payment first: a page that is both keeps its notice.
            if (isBlockedErpPage(page)) {
                if (isBlockedErpTitle(page.title) || isPaymentLikeErpMenuUrl(page.url)) {
                    showToast("Payment stopped", ERP_PAYMENT_NOTICE)
                } else {
                    showToast("Submitting is off", ERP_WRITE_NOTICE)
                }
                return@ErpSearch
            }
            // Nor a menu item that is not a menu page at all, if one is ever picked.
            if (page.title.isBlank() || !isSafeErpMenuUrl(page.url) ||
                isErpDownloadMenuUrl(page.url)
            ) {
                showToast("Couldn't open that page", "That ERP page link isn't one MITAOE Mate can open.")
                return@ErpSearch
            }
            // A recent's url is only the safe route (Rust strips the enc
            // segment before storing): rebase it onto the current menu item
            // when the sidebar is in hand, and pass the label either way so
            // the live menu can be matched by label + safe route. The enc
            // segment itself is never logged or stored from here.
            val target = sidebar?.let { resolveErpMenuPage(page, it) } ?: page
            if (isBlockedErpPage(target)) {
                if (isBlockedErpTitle(target.title) || isPaymentLikeErpMenuUrl(target.url)) {
                    showToast("Payment stopped", ERP_PAYMENT_NOTICE)
                } else {
                    showToast("Submitting is off", ERP_WRITE_NOTICE)
                }
                return@ErpSearch
            }
            scope.launch {
                flow("erp.open_page") { id ->
                    // The menu data-url is an opaque, session-bound href: never logged.
                    Log.info(SRC, "open page", id, mapOf("title" to page.title, "recent" to (page in recent).toString()))
                    controller.openMenu(target.url, target.title)
                }
            }
        }, onDismiss = { searching = false })
    }

    if (phase is ErpWebPhase.Active && phase.recovery == ErpRecovery.PromptRelogin) {
        AppDialog(
            { dispatch(ErpWebEvent.DismissReloginPrompt) },
            "Signed out of ERP",
            "Sign in",
            { dispatch(ErpWebEvent.ConfirmRelogin) },
            Modifier.testTag("erp.relogin.dialog"),
            icon = Lucide.LogIn.autoMirrored(),
            confirmTag = "erp.relogin.confirm",
        ) { Text("ERP signed you out. Sign in again?") }
    }
}

private suspend fun recentPages(): List<ErpPage> =
    // A payment page recorded before the exclusion is never offered again (Rust purges the
    // stored list itself; this filter covers a list already in hand).
    coreFlow("erp.recent") { c, f -> c.erpRecent(f) }.map(::erpPage).withoutBlockedErpPages()
        .filterNot { isErpDownloadMenuUrl(it.url) }

private fun erpPage(page: ErpRecentPage) = ErpPage(page.url, page.title, page.section)
