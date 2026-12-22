package mitaoemate.ui

import mitaoemate.data.toasts
import mitaoemate.data.AppStore
import mitaoemate.data.rejected
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.drop
import androidx.compose.runtime.*
import androidx.compose.animation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.*
import androidx.compose.material3.*
import androidx.compose.material3.pulltorefresh.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import kotlinx.coroutines.launch
import mitaoemate.core.PageActivity
import mitaoemate.core.PausedScope
import mitaoemate.core.StatusFixAction
import mitaoemate.data.PageState
import mitaoemate.data.ProblemKind
import mitaoemate.platform.isMissingPlatformApi

/**
 * Every screen's states in one place. [PageState.Loading]: [loading] (a skeleton). [PageState.Ready]:
 * pull to refresh and [content] ([empty] when [isEmpty]); a failed refresh shows as a toast with
 * Retry (the data stays), and the data's age is in [LocalUpdated] for an [UpdatedFooter].
 * [PageState.Failed] (nothing cached): a full-screen [ProblemView]. A fetch queued behind other
 * pages says so in a line on top (`waiting`). [onRefresh] runs for pulls and
 * retries and handles its own errors (they arrive as a new state).
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun <T> PageScaffold(
    state: PageState<T>,
    onRefresh: suspend () -> Unit,
    isEmpty: (T) -> Boolean,
    empty: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    pullToRefresh: Boolean = true,
    loading: @Composable () -> Unit = { SkeletonList(Modifier.padding(Space.page)) },
    content: @Composable (T) -> Unit,
) {
    val scope = rememberCoroutineScope()
    var busy by remember { mutableStateOf(false) }
    val haptics = rememberHaptics()
    val latest by rememberUpdatedState(state)
    // A toast's Try again holds this refresh lambda for seconds: it must call the
    // current onRefresh, not the one captured when the failure arrived.
    val latestOnRefresh by rememberUpdatedState(onRefresh)
    val routeId = (LocalRoute.current as? Route.Screen)?.id
    val config = AppStore.view.clientConfig
    val paused = remember(config, routeId) { routeId?.let(config::pausedForRoute) }
    val pageScope = paused?.scope
    val refresh: () -> Unit = {
        // busy flips synchronously, not inside the launched coroutine: two pulls (or a
        // pull and a toast Retry) in the same frame both saw !busy before either launch
        // ran, and refreshed twice.
        if (!busy) {
            busy = true
            scope.launch {
                // onRefresh handles its own errors into state, but attempt()
                // there rethrows a missing-platform-API Error: uncaught in
                // this launch it crashed the app on a pull. That (and any
                // ordinary Exception that escaped) is a failed refresh.
                var threw = false
                try {
                    latestOnRefresh()
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Throwable) {
                    if (e !is Exception && !e.isMissingPlatformApi()) throw e
                    threw = true
                } finally { busy = false }
                if (threw) { haptics.reject(); return@launch }
                // [latest] only updates on recomposition, which lands a frame or
                // two after the refresh returns (the snapshot is posted to Main,
                // then the next frame recomposes): reading it now buzzed the
                // pre-refresh state — confirm on a failed pull, reject on a
                // successful retry. Wait for that recomposition to land.
                repeat(2) { withFrameNanos {} }
                // Pulls and retries only: the student asked, so the result is felt.
                // Still Refreshing means another fetch owns the outcome: unknown,
                // so no buzz rather than a success buzz for a result not in yet.
                when (val now = latest) {
                    is PageState.Ready -> when (val a = now.activity) {
                        is PageActivity.Stale -> if (a.problem.toasts) haptics.reject()
                        PageActivity.Idle -> haptics.confirm()
                        is PageActivity.Refreshing -> {}
                    }
                    is PageState.Failed -> if (now.problem.toasts) haptics.reject()
                    is PageState.Loading -> {}
                }
            }
        }
    }
    val check = rememberConfigCheck(pageScope, onCleared = refresh)
    // While paused a fetch is doomed (a duplicate toast and a reject buzz): a pull checks the pause instead.
    val pull: () -> Unit = if (paused != null) check.check else refresh
    val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Float>()
    val fastEffects = MaterialTheme.motionScheme.fastEffectsSpec<Float>()
    // A cached page answers within a few frames: show it outright rather than flash a skeleton.
    var settled by remember { mutableStateOf(state !is PageState.Loading) }
    if (!settled) {
        LaunchedEffect(Unit) { delay(Motion.SLOW.toLong()); settled = true }
    }
    val readyContent: @Composable (PageState.Ready<T>, Modifier) -> Unit = { s, boxModifier ->
        val ready: @Composable () -> Unit = {
            // Each new failure once, as a toast: "Sign in" when the account needs it, else Retry.
            // Only for refreshes the student asked for (unless "Show background
            // errors"): showToast(problem) itself drops the rest via toasts.
            val signIn = LocalSignIn.current
            val activity = s.activity
            LaunchedEffect((activity as? PageActivity.Stale)?.problem) {
                val p = (activity as? PageActivity.Stale)?.problem ?: return@LaunchedEffect
                // The paused banner already says so on this page.
                if (p.kind == ProblemKind.FEATURE_PAUSED && paused != null) return@LaunchedEffect
                val action = when {
                    p.kind == ProblemKind.SIGN_IN_NEEDED && signIn != null -> (if (AppStore.view.account.rejected) "Update password" else "Sign in") to signIn
                    p.retryable -> "Try again" to refresh
                    else -> null
                }
                showToast(p, action)
            }
            CompositionLocalProvider(LocalUpdated provides (s.updatedAt to (activity is PageActivity.Refreshing))) {
                Column(Modifier.fillMaxSize()) {
                    Waiting((activity as? PageActivity.Refreshing)?.waiting)
                    paused?.let { PausedBanner(it, s.updatedAt, check) }
                    Box(Modifier.weight(1f)) { if (isEmpty(s.data)) ScrollCentered(content = empty) else content(s.data) }
                }
            }
        }
        if (pullToRefresh) {
            val pullState = rememberPullToRefreshState()
            LaunchedEffect(pullState) { snapshotFlow { pullState.distanceFraction >= 1f }.drop(1).collect { if (it && !busy) haptics.threshold() } }
            val pulling = busy || check.state == ConfigCheckState.Checking
            PullToRefreshBox(
                pulling,
                pull,
                boxModifier.testTag("page.ready"),
                pullState,
                indicator = { PullToRefreshDefaults.LoadingIndicator(pullState, pulling, Modifier.align(Alignment.TopCenter)) },
            ) { ready() }
        } else {
            // In a sheet a pull would drag the sheet: the screen offers its own refresh.
            Box(boxModifier.testTag("page.ready")) { ready() }
        }
    }
    val initialKind = remember { state::class }
    var kindChanged by remember { mutableStateOf(false) }
    if (state::class != initialKind) kindChanged = true
    if (!kindChanged && state is PageState.Ready) {
        readyContent(state, modifier.fillMaxSize())
        return
    }
    val loadingLabel = appStrings.loading
    AnimatedContent(
        state,
        modifier.fillMaxSize(),
        transitionSpec = {
            if (!settled && initialState is PageState.Loading) EnterTransition.None togetherWith ExitTransition.None
            else fadeIn(effects) togetherWith fadeOut(fastEffects)
        },
        contentKey = { it::class },
    ) { s ->
        when (s) {
            // Skeletons carry no semantics: without this a screen reader sat in
            // silence for the whole load, then content appeared unannounced.
            is PageState.Loading -> Column(
                Modifier.fillMaxSize().testTag("page.loading").semantics {
                    contentDescription = loadingLabel
                    liveRegion = LiveRegionMode.Polite
                },
            ) {
                Waiting(s.waiting)
                AnimatedVisibility(settled, enter = fadeIn(effects), exit = ExitTransition.None) { loading() }
            }
            is PageState.Failed -> ScrollCentered(Modifier.testTag("page.failed")) { ProblemView(s.problem, refresh, busy = busy) }
            is PageState.Ready -> readyContent(s, Modifier.fillMaxSize())
        }
    }
}

/** The server paused this screen's page on this version: say so above the saved data, which stays. */
@Composable
private fun PausedBanner(paused: PausedScope, savedAt: Long, check: ConfigCheckHandle) {
    val config = AppStore.view.clientConfig
    val openUpdate = LocalOpenUpdateUrl.current
    val openNotice = LocalOpenNotice.current
    val fix = paused.fixAction
    val notice = paused.noticeId?.let(config::noticeById)
    PausedScopeBanner(
        paused,
        onUpdate = if (fix is StatusFixAction.Update && openUpdate != null) ({ openUpdate(fix.url) }) else null,
        // The status sheet (LocalOpenPaused) explains it best; the note is the fallback.
        onDetails = if (LocalOpenPaused.current == null && notice != null && openNotice != null) ({ openNotice(notice) }) else null,
        onCheckAgain = check.check,
        // Inside the shell's 8 dp inset: 8 + 8 lines it up with the cards below at 16 dp.
        modifier = Modifier.padding(horizontal = Space.sm, vertical = Space.xs),
        savedAt = savedAt,
        checkedJustNow = check.state == ConfigCheckState.StillPaused,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Waiting(text: String?) {
    // The last text stays while the line folds away.
    var last by remember { mutableStateOf(text) }
    if (text != null) last = text
    // Motion-scheme specs, not the default tweens: reduced motion collapses the fold.
    val spatial = MaterialTheme.motionScheme.fastSpatialSpec<androidx.compose.ui.unit.IntSize>()
    val effects = MaterialTheme.motionScheme.fastEffectsSpec<Float>()
    AnimatedVisibility(
        text != null,
        enter = expandVertically(spatial, Alignment.Top) + fadeIn(effects),
        exit = shrinkVertically(spatial, Alignment.Top) + fadeOut(effects),
    ) {
        Box(Modifier.fillMaxWidth().padding(vertical = Space.sm), Alignment.Center) { UpdatedLine(0, refreshing = true, busy = last.orEmpty()) }
    }
}

@Composable
private fun ScrollCentered(modifier: Modifier = Modifier, content: @Composable () -> Unit) = BoxWithConstraints(modifier.fillMaxSize()) {
    Box(Modifier.verticalScroll(rememberScrollState()).fillMaxWidth().heightIn(min = maxHeight), Alignment.Center) { content() }
}
