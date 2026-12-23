package mitaoemate.data

import androidx.compose.runtime.*
import kotlin.coroutines.cancellation.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.core.PageActivity
import mitaoemate.core.PageContent
import mitaoemate.core.PageId
import mitaoemate.core.PageListener
import mitaoemate.core.PageSnapshot
import mitaoemate.core.PageStatus
import mitaoemate.core.PageWatch
import mitaoemate.core.pageIdName
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.postMain
import mitaoemate.platform.withPlatformLock

/** Whether the screen hosting a [rememberPage] watch is currently visible to the user. */
val LocalPageVisible = compositionLocalOf { true }

// Account-scoped, like NoticeReadState: without the account in the key, a snapshot
// already queued on Main when the student signs out / switches could land after
// Histories.clear() and be read back as the next student's Ready page (same
// page/item/semester). Keying by account makes that late put unreachable for
// anyone else, with no first-frame window.
internal data class PageCacheKey(val page: PageId, val item: String, val semester: String?, val account: String?)
internal data class CachedPage(val data: Any, val updatedAt: Long)

/** Bounded process-local LRU mirror of Ready pages so revisits open directly in [PageState.Ready]. */
internal object PageMemoryCache {
    private const val MAX_ENTRIES = 12
    private val lock = PlatformLock()
    private val entries = LinkedHashMap<PageCacheKey, CachedPage>()

    fun get(key: PageCacheKey): CachedPage? = withPlatformLock(lock) {
        val hit = entries.remove(key) ?: return@withPlatformLock null
        entries[key] = hit
        hit
    }

    fun put(key: PageCacheKey, data: Any, updatedAt: Long) = withPlatformLock(lock) {
        entries.remove(key)
        entries[key] = CachedPage(data, updatedAt)
        if (entries.size > MAX_ENTRIES) {
            entries.remove(entries.keys.first())
        }
    }

    fun remove(key: PageCacheKey) = withPlatformLock(lock) {
        entries.remove(key)
    }

    fun clear() = withPlatformLock(lock) {
        entries.clear()
    }
}

/**
 * A ERP page on a screen ([rememberPage]). Rust's watch decides when to fetch and pushes delta
 * snapshots ([PageSnapshot]): always the latest [PageStatus], with decoded [PageContent] only on
 * initial cached delivery or when `(semester, updatedAt)` changes. Rust logs every change as
 * `ui.<id>`; this reports it to [StateRegistry] as `page.<id>`. State changes on the main thread.
 */
@Stable
class PageHandle<T> internal constructor(
    val id: String,
    private val scope: CoroutineScope,
    private val cacheKey: PageCacheKey? = null,
    initialData: T? = null,
    initialUpdatedAt: Long? = null,
    private val extract: (PageContent) -> T?,
) : PageListener {
    var state: PageState<T> by mutableStateOf(
        if (initialData != null && initialUpdatedAt != null) PageState.Ready(initialData, initialUpdatedAt, PageActivity.Idle)
        else PageState.Loading(),
    )
        private set

    private val watch = CompletableDeferred<PageWatch>()

    // Main thread only.
    private var status: PageStatus = PageStatus.Loading(null)
    private var data: T? = initialData
    private var dataAt: Long? = initialUpdatedAt
    private var closed = false
    private var visible = true
    private var current: PageWatch? = null
    private var lastProblem: Problem? = null

    override fun onSnapshot(snapshot: PageSnapshot) {
        postMain { show(snapshot) }
    }

    /**
     * Fetches fresh data in a flow `<id>.refresh`; [trigger] says why (`pull`, `button`, `retry`,
     * ...); [user] false for automatic ones (their failure is [Problem.userInitiated]
     * false: no toast by default). Never throws (but cancellation): a failure goes into
     * [PageActivity.Stale], or [PageState.Failed] with nothing cached. A refresh while one runs
     * joins it.
     */
    suspend fun refresh(trigger: String, user: Boolean = true) {
        // Try again (and a pull) on a current-term problem reconciles
        // the semester first: re-running only the page fetch left the
        // semester list/pick stale even when discovery then landed,
        // and repeated the same undiscovered-term failure when it
        // had not. Semester refresh writes the list + pick; the page
        // refresh after it runs under the reconciled term. A
        // reconciliation throw never blocks the page refresh itself.
        if (needsSemesterReconciliation(lastProblem)) {
            try {
                SemesterChoice.refresh("retry")
            } catch (e: CancellationException) {
                throw e
            } catch (e: Throwable) {
                Log.warn("ui.$id", "semester reconciliation failed: ${e::class.simpleName}")
            }
        }
        // A failure is in the state and the log already. Throwable, not
        // attempt's Exception: "never throws" includes a native Error from
        // the watch, which otherwise escaped into the pull-refresh caller.
        try {
            flow("$id.refresh") { f ->
                val w = watch.await()
                withContext(Dispatchers.IO) { w.refresh(f, trigger, user) }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("ui.$id", "refresh failed: ${e::class.simpleName}")
        }
    }

    suspend fun reloadCache() {
        try {
            flow("$id.cache") { f ->
                val w = watch.await()
                withContext(Dispatchers.IO) { w.reloadCache(f) }
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            Log.warn("ui.$id", "cache reload failed: ${e::class.simpleName}")
        }
    }

    internal fun setVisible(on: Boolean) {
        if (closed || visible == on) return
        visible = on
        val watchNow = current
        if (watchNow != null) {
            try {
                watchNow.shown(on)
            } catch (e: Throwable) {
                // Runs in a SideEffect on Main: a native throw crashed the
                // composition. Revert, so the next recomposition's SideEffect
                // retries telling Rust instead of visible == on short-circuiting.
                visible = !on
                Log.warn("ui.$id", "shown not told: ${e::class.simpleName}")
                report(onScreen = visible)
                return
            }
        }
        report(onScreen = on)
    }

    internal fun opened(opened: PageWatch) = postMain {
        // watch already completed means failOpen/close landed first (or this is
        // a second open): adopting the watch would leak it unstopped and leave
        // refresh() awaiting the earlier failure forever while snapshots show.
        if (closed || watch.isCompleted) {
            try {
                opened.stop()
            } catch (e: Throwable) {
                Log.warn("ui.$id", "late watch not stopped: ${e::class.simpleName}")
            }
        } else {
            try {
                opened.shown(visible)
            } catch (e: Throwable) {
                // Adopt the watch anyway (leaking it unstopped and leaving
                // refresh() awaiting forever is worse); revert visible so
                // the next SideEffect retries the shown() tell.
                visible = !visible
                Log.warn("ui.$id", "shown not told: ${e::class.simpleName}")
            }
            current = opened
            watch.complete(opened)
            report(onScreen = visible)
        }
    }

    internal fun failOpen(cause: Throwable) {
        // As in CoreHolder.failBoot: an opener's CancellationException is a
        // failed open, not a refresh caller's cancellation — completing the
        // watch with it as-is made refresh()/reloadCache()'s attempt()
        // rethrow it and cancel the caller's scope instead of leaving the
        // failure in the page state.
        watch.completeExceptionally(
            if (cause is CancellationException) IllegalStateException("page watch open cancelled", cause) else cause,
        )
    }

    internal fun close() {
        closed = true
        watch.completeExceptionally(IllegalStateException("page watch closed"))
        try {
            current?.stop()
        } catch (e: Throwable) {
            // onDispose on Main: a native throw here crashed the composition
            // and skipped the registry report below.
            Log.warn("ui.$id", "watch not stopped: ${e::class.simpleName}")
        }
        current = null
        report(onScreen = false)
    }

    private fun show(snapshot: PageSnapshot) {
        if (closed) return
        val next = snapshot.status
        status = next
        if (next is PageStatus.Ready) {
            val content = snapshot.content
            if (content != null) {
                val fresh = extract(content)
                if (fresh != null) {
                    data = fresh
                    dataAt = next.updatedAt
                    cacheKey?.let { PageMemoryCache.put(it, fresh as Any, next.updatedAt) }
                    // A fetch caches the semester list when there was none.
                    if (SemesterChoice.semesters == null) scope.launch { SemesterChoice.readCache(next.flow) }
                } else {
                    Log.warn("ui.$id", "unexpected page content: ${content::class.simpleName}", next.flow)
                }
            }
        } else if (next is PageStatus.Failed) {
            // Loading keeps the mirror: evicting on a same-key reload made the
            // next visit flash Loading instead of opening Ready. A failure
            // still drops it, so a revisit does not resurrect stale data.
            cacheKey?.let { PageMemoryCache.remove(it) }
        }
        state = stateOf(next)
        report(onScreen = visible)
        val problem = problemIn(next)
        // Current term not discovered yet: re-read the cached semester state;
        // screens degrade in place with a retry, never a picker gate.
        if (problem != lastProblem && problem?.kind == ProblemKind.SEMESTER_NEEDED) scope.launch { SemesterChoice.readCache(problem.flow) }
        lastProblem = problem
    }

    private fun stateOf(status: PageStatus): PageState<T> = when (status) {
        is PageStatus.Loading -> PageState.Loading(status.waiting)
        is PageStatus.Failed -> PageState.Failed(status.problem)
        is PageStatus.Ready -> {
            val shown = data
            val at = dataAt
            // Ready with nothing extractable (unhandled/mismatched content, or
            // a delta with no initial delivery) must not stick in the previous
            // Loading/Failed state forever: surface a retryable failure; a
            // later snapshot carrying usable content still lands Ready above.
            if (shown != null && at != null) PageState.Ready(shown, at, status.activity)
            else PageState.Failed(
                Problem(ProblemKind.UNEXPECTED, "Something went wrong", "Try again in a moment — if it keeps happening, update MITAOE Mate and try again.", status.flow, retryable = true, userInitiated = false, scope = null),
            )
        }
    }

    internal fun report(onScreen: Boolean) {
        val s = state
        val ready = status as? PageStatus.Ready
        StateRegistry.report(
            "page.$id",
            mapOf(
                "kind" to s.kindName(),
                "updatedAt" to (s as? PageState.Ready)?.updatedAt,
                "refreshing" to ((s as? PageState.Ready)?.activity is PageActivity.Refreshing),
                "fetching" to s.fetching,
                "waiting" to (((s as? PageState.Ready)?.activity as? PageActivity.Refreshing)?.waiting ?: (s as? PageState.Loading)?.waiting),
                "count" to ready?.count,
                "problem" to s.problem()?.kind?.name,
                "problemFlow" to s.problem()?.flow,
                "onScreen" to onScreen,
            ),
        )
    }
}

/**
 * The decoded data, or null for a variant this build has no screen for.
 * Never throws: [PageHandle.show] runs on Main, so the old `error(...)` here
 * crashed the app on any unhandled Rust variant instead of reaching its
 * "unexpected page content" warn-and-fail path.
 */
@PublishedApi
internal fun PageContent.payload(): Any? = when (this) {
    is PageContent.Attendance -> data
    is PageContent.AttendanceDetail -> data
    is PageContent.Timetable -> data
    is PageContent.Calendar -> data
    is PageContent.Marks -> data
    is PageContent.Exams -> data
    is PageContent.Grades -> data
    is PageContent.Profile -> data
    // MITAOE ERP pages on bridge cache rows (fees read-only) —
    // docs/DATA-LAYER-BRIDGE.md. Every domain variant has an arm;
    // else stays for a future variant this build has no screen for.
    is PageContent.Fees -> data
    is PageContent.Notices -> data
    is PageContent.Dashboard -> data
    is PageContent.ExamRegistration -> data
    is PageContent.AdmitCard -> data
    is PageContent.StudentDetail -> data
    is PageContent.CourseRegistered -> data
    is PageContent.OdRecords -> data
    is PageContent.Placement -> data
    is PageContent.Assignments -> data
    is PageContent.Mentor -> data
    is PageContent.Feedback -> data
    is PageContent.GrievanceHistory -> data
    else -> null
}

/**
 * Whether a page Try again / pull must reconcile the semester
 * ([SemesterChoice.refresh]) before re-fetching the page: exactly
 * when the shown problem is the current term not being discovered
 * yet (unnamed, conflicting/unusable labels, or discovery's label
 * pages failing to fetch/parse — all SEMESTER_NEEDED). Any other
 * problem (offline, sign-in, layout) is the page's own; a semester
 * refresh there would only repeat the same failure.
 */
internal fun needsSemesterReconciliation(problem: Problem?): Boolean =
    problem?.kind == ProblemKind.SEMESTER_NEEDED

private fun problemIn(status: PageStatus): Problem? = when (status) {
    is PageStatus.Failed -> status.problem
    is PageStatus.Ready -> (status.activity as? PageActivity.Stale)?.problem
    is PageStatus.Loading -> null
}

private fun PageState<*>.kindName() = when (this) {
    is PageState.Loading -> "Loading"
    is PageState.Ready -> "Ready"
    is PageState.Failed -> "Failed"
}

private fun PageState<*>.problem() = when (this) {
    is PageState.Ready -> (activity as? PageActivity.Stale)?.problem
    is PageState.Failed -> problem
    is PageState.Loading -> null
}

internal val PageState<*>.fetching: Boolean
    get() = this is PageState.Loading || (this as? PageState.Ready)?.activity is PageActivity.Refreshing

/**
 * The page [page] (its id is the log src `ui.<id>` and flows `<id>.open` / `<id>.refresh`): Rust
 * reads the cached copy first, then fetches when nothing is saved; with Auto Refresh on
 * ([Settings.autoRefresh]) also when the page was not fetched yet in this process, and when the
 * data is older than [TunableKey.PAGE_MAX_AGE] (6 h; on open or when the app comes back). Fetches
 * outlive the screen: one shown again while its fetch runs or waits joins it, or, when it just
 * finished, shows its saved copy with no second request. [item] tells apart pages of one id (a
 * course's history: its key; see [PageId]).
 */
@Composable
inline fun <reified T> rememberPage(page: PageId, item: String = ""): PageHandle<T> =
    rememberPageHandle(page, item) { it.payload() as? T }

@PublishedApi
@Composable
internal fun <T> rememberPageHandle(page: PageId, item: String, extract: (PageContent) -> T?): PageHandle<T> {
    val scope = rememberCoroutineScope()
    // A new watch per semester: picking another one reads that semester's cache and fetches it.
    // Per account too (see PageCacheKey): a switch must not inherit the last
    // student's cached page, even for the same semester.
    val semester = SemesterChoice.selected
    val account = AppStore.view.account.username?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
    val visible = LocalPageVisible.current
    val handle = remember(page, item, semester, account) {
        // No cache bucket for a null account: null is every signed-out /
        // not-yet-pushed state at once, so a page cached under it could be
        // read back as a different student's after sign-out and back in.
        val key = account?.let { PageCacheKey(page, item, semester, it) }
        val cached = key?.let { PageMemoryCache.get(it) }
        @Suppress("UNCHECKED_CAST")
        val initial = cached?.data as? T
        PageHandle(pageIdName(page), scope, key, initial, if (initial != null) cached.updatedAt else null, extract)
    }
    SideEffect { handle.setVisible(visible) }
    DisposableEffect(handle) {
        // Not cancelled with the screen: a watch opened late is closed at once ([PageHandle.opened]).
        AppScope.launch {
            attempt {
                flow("${handle.id}.open") { f ->
                    val core = AppCore.await()
                    handle.opened(withContext(Dispatchers.IO) { core.pageWatch(f, page, item, handle) })
                }
            }.onFailure {
                handle.failOpen(it)
                Log.warn("ui.${handle.id}", "not watched: ${it::class.simpleName}")
            }
        }
        onDispose { handle.close() }
    }
    return handle
}

/**
 * Class histories fetched again in the background (`Core.historiesRefresh`: one batch at a time,
 * a failure only logs): the attendance screen's that no longer match their summary and the
 * timetable's held classes not posted yet.
 */
object Histories {
    val arrived = mutableStateMapOf<String, Int>()

    // Bumped by clear() (sign-out / account or semester switch): a sync that
    // started for the last student and finishes after the clear must not
    // repopulate arrived for the next one — the same course key would inherit
    // the departed student's count and skew their outlook. Guarded by lock,
    // with the apply, so the check and the write are one step against clear.
    private val lock = PlatformLock()
    private var generation = 0L

    internal fun clear() {
        withPlatformLock(lock) {
            generation++
            arrived.clear()
        }
        PageMemoryCache.clear()
        TimetablePrefetch.clear()
    }

    internal fun generation(): Long = withPlatformLock(lock) { generation }

    /** Applies [got] only if no [clear] landed since [started]; false when dropped. */
    internal fun applyArrived(started: Long, got: List<String>): Boolean = withPlatformLock(lock) {
        if (started != generation) return@withPlatformLock false
        got.forEach { arrived[it] = (arrived[it] ?: 0) + 1 }
        true
    }

    /**
     * Flow `<src>.histories` (log src `ui.<src>`): fetches the course keys [due] lists; how many
     * arrived. With [semester], each course is tried at most once per 15 minutes in it.
     */
    suspend fun sync(src: String, semester: String? = null, due: (Core, String) -> List<String>): Int =
        try {
            flow("$src.histories") { id ->
                val started = generation()
                val got = offMain("ui.$src", "histories", id) { AppCore.await().let { core -> core.historiesRefresh(id, src, semester, due(core, id)) } } ?: return@flow 0
                // Dropped whole after a clear: reporting the count would make the
                // caller re-read arrived as if this student's histories had landed.
                if (withContext(Dispatchers.Main) { applyArrived(started, got) }) got.size else 0
            }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Throwable) {
            // Background catch-up: a native Error (offMain rethrows those)
            // must not crash the screen that merely asked for fresher counts.
            Log.warn("ui.$src", "histories failed: ${e::class.simpleName}")
            0
        }
}
