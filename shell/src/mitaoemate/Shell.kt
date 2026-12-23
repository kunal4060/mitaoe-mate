package mitaoemate

import androidx.compose.animation.*
import androidx.compose.animation.core.*
import androidx.compose.foundation.MutatePriority
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.*
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.*
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.*
import androidx.navigation3.runtime.NavEntry
import androidx.navigation3.ui.NavDisplay
import kotlin.math.abs
import kotlin.math.roundToInt
import kotlinx.coroutines.Job
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.launch
import mitaoemate.core.SettingsPage
import mitaoemate.data.LocalPageVisible
import mitaoemate.features.account.AccountScreen
import mitaoemate.features.developer.ActivityScreen
import mitaoemate.features.developer.DeveloperHost
import mitaoemate.features.developer.DeveloperScreen
import mitaoemate.features.developer.FlowScreen
import mitaoemate.features.developer.InspectorScreen
import mitaoemate.features.developer.SyncHistoryScreen
import mitaoemate.features.settings.BackgroundSyncSetting
import mitaoemate.features.settings.SettingsPageScreen
import mitaoemate.features.settings.SettingsScreen
import mitaoemate.features.settings.TabsScreen
import mitaoemate.features.settings.ThemeStudioScreen
import mitaoemate.features.settings.rememberSettingsRows
import mitaoemate.features.settings.rememberSwitchEffects
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.ACCOUNT
import mitaoemate.ui.ACTIVITY
import mitaoemate.ui.ACTIVITY_HISTORY
import mitaoemate.ui.DEVELOPER
import mitaoemate.ui.DetailOpener
import mitaoemate.ui.INBOX
import mitaoemate.ui.INSIGHTS_SETTING
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.LocalRoute
import mitaoemate.ui.LocalTabReselect
import mitaoemate.ui.LocalUser
import mitaoemate.ui.logKey
import mitaoemate.ui.MORE
import mitaoemate.ui.Nav
import mitaoemate.ui.NavBarSpace
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.SETTINGS
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast
import mitaoemate.ui.SYNC_HISTORY
import mitaoemate.ui.UPDATES
import mitaoemate.ui.AppTheme
import mitaoemate.ui.system.AtmosphereHost
import mitaoemate.ui.system.BackdropHost
import mitaoemate.ui.system.isReducedMotion

private sealed interface OverlayEntry {
    val key: String

    data class Empty(override val key: String) : OverlayEntry

    data class Single(val route: Route) : OverlayEntry {
        override val key get() = route.key
    }
}

/**
 * The empty overlay entry's NavDisplay key, chosen against the stack's own route
 * keys: a restored/forged Screen literally named "__empty__" would otherwise
 * duplicate the placeholder's key and crash NavDisplay on entry.
 */
internal fun overlayEmptyKey(routeKeys: Collection<String>): String {
    var key = "__empty__"
    while (key in routeKeys) key += "_"
    return key
}


/**
 * The tab pager moves only by the nav bar. The default connection lets a tab's own horizontal
 * pager (Timetable days, Attendance kinds) drag it while it is between tabs, mid-glide or
 * mid-scrub, and nothing settles it afterwards, leaving it halfway between two tabs.
 */
private val NoTabNestedScroll = object : NestedScrollConnection {}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun Shell(nav: Nav) {
    // Shell motion derives from the theme's motion scheme (StyleMotion), so the user's
    // Fluid/Snappy/Gentle/Reduced choice governs the largest moves too, not just controls.
    // System reduced-motion does not change the scheme, so gate it explicitly: spatial
    // moves collapse to instant and transitions become short fades, mirroring the
    // MOTION_REDUCED specs in StyleMotion.
    val motion = MaterialTheme.motionScheme
    val reducedMotion = isReducedMotion()
    val tabSlideSpec: FiniteAnimationSpec<Float> =
        if (reducedMotion) tween(1) else motion.defaultSpatialSpec()
    val pushSpatial: FiniteAnimationSpec<IntOffset> =
        if (reducedMotion) tween(1) else motion.slowSpatialSpec()
    val pushScale: FiniteAnimationSpec<Float> =
        if (reducedMotion) tween(1) else motion.slowSpatialSpec()
    val popSpatial: FiniteAnimationSpec<IntOffset> =
        if (reducedMotion) tween(1) else motion.defaultSpatialSpec()
    val popScale: FiniteAnimationSpec<Float> =
        if (reducedMotion) tween(1) else motion.defaultSpatialSpec()
    val navBarSpatial: FiniteAnimationSpec<IntOffset> =
        if (reducedMotion) tween(1) else motion.slowSpatialSpec()
    val fadeInSpec: FiniteAnimationSpec<Float> =
        if (reducedMotion) tween(80) else motion.defaultEffectsSpec()
    val fadeOutSpec: FiniteAnimationSpec<Float> =
        if (reducedMotion) tween(50) else motion.fastEffectsSpec()
    val tabs = rememberNavTabs()
    val barScroll = rememberNavBarScrollState()
    val scope = rememberCoroutineScope()
    val tabStates = rememberSaveableStateHolder()
    val reselect = remember { MutableSharedFlow<Unit>(extraBufferCapacity = 1) }
    val keys by remember(nav) { derivedStateOf { nav.stack.map { it.key } } }
    val host = LocalHostAppActions.current
    LaunchedEffect(keys, tabs) {
        barScroll.show()
        // logKey, never key: a Detail key carries its item/title (doc name, OD reason)
        // into the shareable log and state dump.
        val logKeys = nav.stack.map { it.logKey }
        Log.info("ui.shell", "route ${nav.top.logKey}", fields = mapOf("tab" to nav.tab.orEmpty(), "stack" to logKeys.joinToString(">")))
        StateRegistry.report("route", mapOf("route" to nav.top.logKey, "tab" to nav.tab, "stack" to logKeys, "tabs" to tabs))
    }
    LaunchedEffect(nav.top.key) { pageOpened(nav.top.key) }
    val barTop = remember { mutableIntStateOf(0) }
    LaunchedEffect(barScroll) {
        snapshotFlow { (barTop.intValue - barScroll.offset).roundToInt().coerceAtLeast(0) }.collect { NavBarSpace.px = it }
    }
    DisposableEffect(Unit) { onDispose { NavBarSpace.px = 0 } }
    val open = LocalOpenRequest.current
    // Published for the activity: a share arriving now captures the screen the student is on, so
    // its import landing later can tell whether they have since moved on. Cleared when the shell
    // leaves (sign-out, boot gate), so a share then is judged as arriving with no shell up.
    SideEffect { open.currentTopKey = nav.top.key }
    DisposableEffect(open) { onDispose { open.currentTopKey = null } }
    LaunchedEffect(open.pending) {
        val request = open.pending ?: return@LaunchedEffect
        open.consume(request)
        // Dropped toasts of conditional requests replaced/suppressed before the shell
        // could consume them (see OpenRequest.orphanedToasts), oldest first, ahead of
        // this request's own outcome: the completion they announce already happened.
        open.takeOrphanedToasts().forEach { (title, body) -> showToast(title, body, tone = ToastTone.Success) }
        val id = request.screen
        // Stale, or conditional on a screen the student has left: drop it rather than yank them
        // back, and toast the completion instead when the request carries one (a single shared
        // file has no summary toast of its own). Judged here, against the live top route, not
        // when the request was made — the student can move in between.
        // A screen that may not be opened from outside (developer/full-screen) is a
        // drop too, not a silent swallow: a conditional request naming one still
        // owes its dropped toast.
        if (!externallyOpenable(id) || !openRequestLands(request, nav.top.key, openRequestNowMs())) {
            // The screen id is outside-supplied (any app's intent): logKey, never raw.
            Log.info("ui.shell", "open dropped", fields = mapOf("screen" to Route.Screen(id).logKey, "top" to nav.top.logKey, "conditional" to "${request.conditional}"))
            request.droppedTitle?.let { showToast(it, request.droppedBody.orEmpty(), tone = ToastTone.Success) }
            return@LaunchedEffect
        }
        when {
            id in tabs -> nav.goTab(id)
            else -> {
                // NavDisplay keys its entries by route key, so a screen already in the stack
                // must be returned to, not pushed again: a second copy duplicates the key and
                // crashes. Checking only the top missed a repeat open (notification, shortcut,
                // shared file) while another screen sat above the one being opened.
                if (nav.stack.any { it.key == id }) {
                    while (nav.top.key != id) nav.pop()
                } else {
                    nav.push(Route.Screen(id))
                }
            }
        }
    }
    host.HostBackHandler(nav.stack.size == 1 && nav.root.key != tabs.first()) { nav.goTab(tabs.first()) }
    // Removing the tab being stood on (Tabs editor over it) then backing out leaves that
    // screen as a sole root the bar no longer contains: land on the first tab instead of
    // rendering it as an orphan overlay under a bar selecting a tab that is not open.
    val rootId = (nav.root as? Route.Screen)?.id
    val stackSize = nav.stack.size
    LaunchedEffect(tabs, rootId, stackSize) {
        // Cold start: a fresh nav was rooted on the default first tab
        // before settings loaded (see Nav.coldStartRoot); land on the
        // configured first tab instead. Judged once — the pending root
        // is cleared whatever the outcome, so later tab edits never yank
        // the student — and only while the stack is untouched.
        val pendingRoot = nav.coldStartRoot
        if (pendingRoot != null) {
            nav.coldStartRoot = null
            // Live stack, not this composition's capture: the open-request
            // effect above runs first and may already have headed the
            // student somewhere this must not yank them back from.
            val liveRootId = (nav.root as? Route.Screen)?.id
            coldStartFirstTab(pendingRoot, liveRootId, nav.stack.size, tabs)?.let { nav.goTab(it) }
        }
        if (isOrphanTabRoot(rootId, stackSize, tabs)) nav.goTab(tabs.first())
    }

    // While a cold-start root is still to be judged (effect above), the
    // pager and bar already stand on the configured first tab it will
    // move to, so landing there is not a visible glide from the default.
    val pendingFirstTab = coldStartFirstTab(nav.coldStartRoot, rootId, stackSize, tabs)
    val activeTabIndex = tabs.indexOf(pendingFirstTab ?: nav.tab).coerceAtLeast(0)
    val tabPager = rememberPagerState(initialPage = activeTabIndex) { tabs.size }
    var scrubbing by remember { mutableStateOf(false) }
    val scrubTarget = remember { MutableStateFlow<Float?>(null) }
    var scrubJob by remember { mutableStateOf<Job?>(null) }
    var glideJob by remember { mutableStateOf<Job?>(null) }
    var lastTabs by remember { mutableStateOf(tabs) }
    var lastSyncedTab by remember { mutableIntStateOf(activeTabIndex) }

    LaunchedEffect(activeTabIndex, tabs, tabSlideSpec) {
        val tabsChanged = tabs != lastTabs
        lastTabs = tabs
        if (tabsChanged) {
            lastSyncedTab = activeTabIndex
            glideJob?.cancel()
            scrubJob?.cancelAndJoin()
            tabPager.scrollToPage(activeTabIndex)
        } else if (!scrubbing && activeTabIndex != lastSyncedTab) {
            lastSyncedTab = activeTabIndex
            glideJob?.cancel()
            glideJob = scope.launch { tabPager.animateScrollToPage(activeTabIndex, animationSpec = tabSlideSpec) }
        }
    }

    // Safety net: whatever stops the pager between tabs (an interrupted glide, the tabs leaving
    // mid-glide, a tab's bringIntoView), it glides on to the tab it belongs on once it is at rest.
    // Keyed on tabs.size too: the closure's tab count must be today's, or a shrink
    // mid-glide leaves the safety net animating to a page that no longer exists.
    LaunchedEffect(tabPager, tabSlideSpec, tabs.size) {
        snapshotFlow { !scrubbing && !tabPager.isScrollInProgress && abs(tabPager.currentPageOffsetFraction) > 1e-3f }
            .collect { offPage ->
                if (!offPage) return@collect
                glideJob?.cancel()
                val dest = lastSyncedTab.coerceIn(0, (tabs.size - 1).coerceAtLeast(0))
                glideJob = scope.launch { tabPager.animateScrollToPage(dest, animationSpec = tabSlideSpec) }
            }
    }

    val hasTabsRoot by remember(nav, tabs) {
        derivedStateOf { (nav.stack.firstOrNull() as? Route.Screen)?.id in tabs }
    }
    val atTabsRoot by remember(nav, tabs) {
        derivedStateOf { hasTabsRoot && nav.stack.size == 1 }
    }
    val overlayStack: List<OverlayEntry> by remember(nav, tabs) {
        derivedStateOf {
            if (hasTabsRoot) {
                buildList(nav.stack.size) {
                    add(OverlayEntry.Empty(overlayEmptyKey(nav.stack.map { it.key })))
                    for (i in 1 until nav.stack.size) add(OverlayEntry.Single(nav.stack[i]))
                }
            } else {
                nav.stack.map { OverlayEntry.Single(it) }
            }
        }
    }
    // Keep neighbouring tabs composed after cold start settles, one at a time, so tab switches
    // stay warm without adding work to cold start; tabs stay mounted under pushed screens so
    // popping back to a tab never tears down or re-composes the root tabs.
    var warmBeyond by remember { mutableIntStateOf(0) }
    val maxWarmBeyond = (tabs.size - 1).coerceAtMost(2)
    LaunchedEffect(maxWarmBeyond) {
        withFrameNanos {}
        delay(350)
        for (count in 1..maxWarmBeyond) {
            warmBeyond = count
            if (count < maxWarmBeyond) delay(200)
        }
    }
    val tabsProgress = remember { Animatable(if (atTabsRoot) 0f else 1f) }
    LaunchedEffect(atTabsRoot, pushScale, popScale) {
        tabsProgress.animateTo(if (atTabsRoot) 0f else 1f, if (atTabsRoot) popScale else pushScale)
    }
    val hideTabs by remember { derivedStateOf { !atTabsRoot && tabsProgress.value >= 0.999f } }

    val design = AppTheme.design
    // Slide offsets and translationX are physical (positive = right), but forward navigation
    // is leftward in RTL (mirrored back arrow), so mirror every horizontal slide by this sign:
    // push enters from the end edge and the covered screen parallaxes toward the start edge.
    val slideSign = if (LocalLayoutDirection.current == LayoutDirection.Rtl) -1 else 1
    BackdropHost(
        enabled = design.needsBackdrop,
        modifier = Modifier.fillMaxSize().nestedScroll(barScroll.connection),
        content = {
            if (hasTabsRoot) {
            HorizontalPager(
                state = tabPager,
                modifier = Modifier
                    .fillMaxSize()
                    .graphicsLayer {
                        val p = tabsProgress.value
                        translationX = -size.width * 0.25f * p * slideSign
                        val s = 1f - 0.05f * p
                        scaleX = s
                        scaleY = s
                        alpha = if (!atTabsRoot && p >= 0.999f) 0f else 1f
                    }
                    .then(if (hideTabs) Modifier.clearAndSetSemantics {} else Modifier)
                    // Pointer was blocked and semantics cleared under a pushed
                    // screen, but keyboard focus still walked into the covered
                    // tab pages (and the warm neighbour pages beside the
                    // active one, which are off-screen).
                    .focusProperties { canFocus = atTabsRoot }
                    .then(
                        if (!atTabsRoot) {
                            Modifier.pointerInput(Unit) {
                                awaitPointerEventScope {
                                    while (true) {
                                        awaitPointerEvent(PointerEventPass.Initial).changes.forEach { it.consume() }
                                    }
                                }
                            }
                        } else {
                            Modifier
                        },
                    ),
                userScrollEnabled = false,
                pageNestedScrollConnection = NoTabNestedScroll,
                beyondViewportPageCount = warmBeyond,
                key = { idx -> tabs[idx] },
            ) { idx ->
                val tabRoute = Route.Screen(tabs[idx])
                val tabVisible = idx == activeTabIndex && atTabsRoot
                // Warm neighbour pages are composed off-screen: keep their
                // controls out of the focus order and the semantics tree until
                // they are the page, else TalkBack can focus and activate
                // controls on a tab that is not on screen.
                Box(
                    Modifier.fillMaxSize()
                        .focusProperties { canFocus = idx == activeTabIndex }
                        .then(if (idx != activeTabIndex) Modifier.clearAndSetSemantics {} else Modifier),
                ) {
                    CompositionLocalProvider(
                        LocalIsTabRoot provides true,
                        LocalPageVisible provides tabVisible,
                        LocalTabReselect provides reselect,
                        LocalRoute provides tabRoute,
                    ) {
                        Entry(tabRoute, tabStates)
                    }
                }
            }
        }
        val depth = (overlayStack.size - 1).toFloat()
        NavDisplay(
            backStack = overlayStack,
            onBack = nav::pop,
            modifier = Modifier.fillMaxSize(),
            transitionSpec = {
                if (reducedMotion) {
                    ContentTransform(
                        targetContentEnter = fadeIn(fadeInSpec),
                        initialContentExit = fadeOut(fadeOutSpec),
                        targetContentZIndex = depth,
                    )
                } else {
                    // Pure GPU slide + scale avoids allocating a full-screen saveLayer alpha FBO on push.
                    ContentTransform(
                        targetContentEnter = slideInHorizontally(pushSpatial) { slideSign * it },
                        initialContentExit = slideOutHorizontally(pushSpatial) { slideSign * (-it / 4) } +
                            scaleOut(pushScale, targetScale = 0.95f),
                        targetContentZIndex = depth,
                    )
                }
            },
            popTransitionSpec = {
                if (reducedMotion) {
                    ContentTransform(
                        targetContentEnter = fadeIn(fadeInSpec),
                        initialContentExit = fadeOut(fadeOutSpec),
                        targetContentZIndex = depth,
                    )
                } else {
                    ContentTransform(
                        targetContentEnter = slideInHorizontally(popSpatial) { slideSign * (-it / 4) } +
                            scaleIn(popScale, initialScale = 0.95f),
                        initialContentExit = slideOutHorizontally(popSpatial) { slideSign * it },
                        targetContentZIndex = depth,
                    )
                }
            },
            predictivePopTransitionSpec = {
                if (reducedMotion) {
                    ContentTransform(
                        targetContentEnter = fadeIn(fadeInSpec),
                        initialContentExit = fadeOut(fadeOutSpec),
                        targetContentZIndex = depth,
                    )
                } else {
                    ContentTransform(
                        targetContentEnter = scaleIn(popScale, initialScale = 0.94f) +
                            fadeIn(fadeInSpec, initialAlpha = 0.45f),
                        initialContentExit = scaleOut(popScale, targetScale = 0.88f) +
                            slideOutHorizontally(popSpatial) { slideSign * (it / 6) } +
                            fadeOut(fadeOutSpec),
                        targetContentZIndex = depth,
                    )
                }
            },
            entryProvider = { entry ->
                NavEntry(entry, entry.key) {
                    when (it) {
                        is OverlayEntry.Empty -> Unit
                        is OverlayEntry.Single -> Box(Modifier.fillMaxSize()) {
                            // Sibling behind the screen absorbs touches on non-interactive space so
                            // they never reach the retained HorizontalPager below, without sitting on
                            // an ancestor's Final pass (top-down), which cancels child taps and drags.
                            Box(
                                Modifier.fillMaxSize().pointerInput(Unit) {
                                    awaitPointerEventScope {
                                        while (true) {
                                            awaitPointerEvent(PointerEventPass.Initial)
                                        }
                                    }
                                },
                            )
                            CompositionLocalProvider(
                                LocalIsTabRoot provides false,
                                LocalPageVisible provides (it == overlayStack.lastOrNull()),
                                LocalTabReselect provides reselect,
                                LocalRoute provides it.route,
                            ) {
                                Entry(it.route, tabStates)
                            }
                        }
                    }
                }
            },
        )
        },
        overlay = {
            AtmosphereHost(Modifier.fillMaxSize())
            // Starts hidden, so the bar rises into place when the shell first appears (after the splash).
            AnimatedVisibility(
            visibleState = remember { MutableTransitionState(false) }.apply { targetState = nav.stack.size == 1 },
            modifier = Modifier.align(Alignment.BottomCenter),
            enter = if (reducedMotion) fadeIn(fadeInSpec) else slideInVertically(navBarSpatial) { it } + fadeIn(fadeInSpec),
            exit = if (reducedMotion) fadeOut(fadeOutSpec) else slideOutVertically(navBarSpatial) { it } + fadeOut(fadeOutSpec),
        ) {
            DisposableEffect(Unit) {
                onDispose {
                    barTop.intValue = 0
                    barScroll.limit = 0f
                }
            }
            val tabFeatures by remember(tabs) { derivedStateOf { tabs.mapNotNull(::featureById) } }
            NavBar(
                tabs = tabFeatures,
                selectedIndex = activeTabIndex,
                position = { (tabPager.currentPage + tabPager.currentPageOffsetFraction).coerceIn(0f, (tabs.size - 1).coerceAtLeast(0).toFloat()) },
                scroll = barScroll,
                onSelect = { idx ->
                    val id = tabs.getOrNull(idx) ?: return@NavBar
                    if (id == nav.tab) {
                        reselect.tryEmit(Unit)
                    } else {
                        nav.goTab(id)
                    }
                },
                onScrubStart = {
                    glideJob?.cancel()
                    scrubJob?.cancel()
                    scrubbing = true
                    scrubTarget.value = null
                    scrubJob = scope.launch {
                        tabPager.scroll(MutatePriority.UserInput) {
                            scrubTarget.filterNotNull().collect { targetPos ->
                                val current = tabPager.currentPage + tabPager.currentPageOffsetFraction
                                val pagePx = tabPager.layoutInfo.pageSize + tabPager.layoutInfo.pageSpacing
                                if (pagePx > 0) scrollBy((targetPos - current) * pagePx)
                            }
                        }
                    }
                },
                onScrub = { pos -> scrubTarget.value = pos },
                onScrubEnd = { rawTarget ->
                    // Tabs can shrink mid-scrub (settings sync); the gesture's last
                    // index may name a page that is gone, and animating to it throws.
                    val target = rawTarget.coerceIn(0, (tabs.size - 1).coerceAtLeast(0))
                    scrubbing = false
                    val scrub = scrubJob
                    scrubJob = null
                    scrubTarget.value = null
                    lastSyncedTab = target
                    tabs.getOrNull(target)?.let { id -> if (id != nav.tab) nav.goTab(id) }
                    glideJob?.cancel()
                    // The scrub holds the pager at UserInput priority until it unwinds; a glide started
                    // before that is refused and the pager stays where the finger left it.
                    glideJob = scope.launch {
                        scrub?.cancelAndJoin()
                        tabPager.animateScrollToPage(target, animationSpec = tabSlideSpec)
                    }
                },
                onEdit = { nav.push(Route.Tabs) },
                modifier = Modifier
                    .navigationBarsPadding()
                    .padding(bottom = 16.dp)
                    .onGloballyPositioned {
                        val h = (it.findRootCoordinates().size.height - it.positionInRoot().y).roundToInt()
                        barTop.intValue = h
                        barScroll.limit = h.toFloat()
                    },
            )
        }
        },
    )
}

@Composable
private fun Entry(route: Route, tabStates: SaveableStateHolder) {
    // The route gate judges the same identities as More's tile: the account
    // slice plus LocalUser, so a restored ERP route is refused for the demo
    // and admitted for a real student either slice already names.
    val localUser = LocalUser.current
    when (route) {
        Route.Tabs -> TabsScreen()
        Route.ThemeStudio -> ThemeStudioScreen()
        is Route.Settings -> SettingsPageScreen(route.page)
        is Route.FlowLog -> FlowScreen(route.flow)
        is Route.Detail -> {
            val owner = featureById(route.feature)
            if (owner == null || !available(owner, localUser)) return Page(route.title, "detail") { ComingSoon(route.feature) }
            val detail = owner.detail ?: return Page(route.title, "detail") { ComingSoon(route.feature) }
            val nav = LocalNav.current
            val openDetail = remember(route.feature, nav) { DetailOpener(route.feature) { feature, item, title -> nav.push(Route.Detail(feature, item, title)) } }
            Page(route.title, "detail.${route.feature}") { padding ->
                Box(Modifier.padding(top = padding.calculateTopPadding())) {
                    CompositionLocalProvider(
                        LocalContentPadding provides PaddingValues(bottom = padding.calculateBottomPadding()),
                        LocalOpenDetail provides openDetail,
                    ) {
                        detail(route.item)
                    }
                }
            }
        }
        is Route.Screen -> when (route.id) {
            MORE -> MoreScreen()
            SETTINGS -> SettingsScreen()
            INSIGHTS_SETTING -> SettingsPageScreen(SettingsPage.INSIGHTS)
            INSPECTOR -> InspectorScreen()
            ACTIVITY -> ActivityScreen()
            ACTIVITY_HISTORY -> ActivityScreen(showOlder = true)
            SYNC_HISTORY ->
                // Background checking is forced off (ERP captcha), so there is no next
                // check to query; the setting card must receive and render the stats
                // lambda (with on = false) instead of dropping it.
                SyncHistoryScreen({ null }) { stats -> BackgroundSyncSetting(stats) }
            DEVELOPER -> {
                val hostActions = LocalHostAppActions.current
                val rows = rememberSettingsRows(SettingsPage.DEVELOPER)
                val onSwitch = rememberSwitchEffects()
                val host = remember(rows, onSwitch, hostActions) {
                    DeveloperHost(
                        rows = rows,
                        onSwitch = onSwitch,
                        onSyncNow = { hostActions.syncNow() },
                        onTestNotification = { hostActions.notifyTest() },
                        onPreviewLiveUpdates = { hostActions.previewLiveUpdates() },
                        onPreviewUpdate = { kind -> hostActions.previewUpdate(kind) },
                        onPreviewConfig = hostActions::previewConfig,
                    )
                }
                DeveloperScreen(host)
            }
            ACCOUNT -> AccountScreen()
            UPDATES -> UpdatesScreen()
            INBOX -> InboxScreen()
            else -> {
                // Title is not the raw id: a stale/forged route id must not be shown to
                // the student (ComingSoon's own rule); the tag stays the id for tests.
                val f = featureById(route.id)?.takeIf { available(it, localUser) } ?: return Page("This screen", route.id) { ComingSoon(route.id) }
                if (f.fullScreen) return Box(Modifier.fillMaxSize().testTag("screen.${f.id}")) { f.content() }
                val nav = LocalNav.current
                val openDetail = remember(f.id, nav) { DetailOpener(f.id) { feature, item, title -> nav.push(Route.Detail(feature, item, title)) } }
                Page(f.label, f.id, f.actions) { padding ->
                    Box(Modifier.padding(top = padding.calculateTopPadding()).padding(horizontal = 8.dp)) {
                        CompositionLocalProvider(
                            LocalContentPadding provides PaddingValues(bottom = padding.calculateBottomPadding()),
                            LocalOpenDetail provides openDetail,
                        ) {
                            // Tab page and pushed overlay are two instances of one feature
                            // (a warm neighbour tab under a pushed copy of itself, after
                            // the Tabs editor pins a screen already in the stack): one
                            // provider key for both crashes SaveableStateHolder.
                            val stateKey = if (LocalIsTabRoot.current) "tab.${f.id}" else "overlay.${f.id}"
                            tabStates.SaveableStateProvider(stateKey) { f.content() }
                        }
                    }
                }
            }
        }
    }
}
