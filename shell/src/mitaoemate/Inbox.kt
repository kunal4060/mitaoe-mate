package mitaoemate

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Bell
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.EllipsisVertical
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Trash2
import kotlinx.coroutines.launch
import mitaoemate.core.ChangesAction
import mitaoemate.core.ErpInboxChange
import mitaoemate.core.ErpInboxChangeDetail
import mitaoemate.core.ErpInboxKind
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.attempt
import mitaoemate.data.coreFlow
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.epochDayOf
import mitaoemate.data.minuteOf
import mitaoemate.data.offMain
import mitaoemate.data.orNull
import mitaoemate.observability.Log
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.platform.nanoTime
import mitaoemate.platform.nowMs
import mitaoemate.ui.AppDialog
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Chevron
import mitaoemate.ui.Dot
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.INBOX
import mitaoemate.ui.LocalNav
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Page
import mitaoemate.ui.ProblemView
import mitaoemate.ui.Route
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ToastTone
import mitaoemate.ui.showToast
import mitaoemate.ui.Tone
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay
import mitaoemate.ui.is24Hour
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.rememberHaptics
import mitaoemate.ui.tappable

/**
 * A screen to open from outside (a change notification, a launcher shortcut, a finished
 * shared-file import); the shell opens it and clears it. One per task: a launcher shortcut
 * clears the task, and the activity on its way out must not take the new one's request, while
 * a same-process recreation of the same activity record adopts the previous instance's holder
 * (MainActivity.onCreate) so a request still waiting for the shell survives it.
 *
 * A request is not a standing order. It expires ([Pending.expiresAtMs]): one made while no shell
 * is composed (booting, signed out, onboarding) must not yank the student to that screen whenever
 * the shell eventually appears, however much later that is. A conditional request (an import
 * finishing) also names the screen the student was on when the work started
 * ([Pending.expectedTopKey], null when no shell was up then): it lands only if they are still
 * there — or already on the target — when it completes, so a slow copy, a download-folder prompt
 * or a queued batch finishing after the student moved on to something else never hijacks their
 * navigation. The shell drops a request that does not land, showing its dropped toast instead
 * when it carries one. Main thread only: the activity makes requests, the shell consumes them.
 */
/**
 * Monotonic ms for [OpenRequest] expiry: the wall clock can step (NTP, the student
 * fixing the time), and a step backwards would keep a stale request alive to yank
 * navigation whenever the shell eventually appears, while a step forwards would
 * drop a fresh one. Same source the developer-tap window uses.
 */
internal fun monotonicMs(): Long = nanoTime() / 1_000_000

/** The shell's name for the same monotonic source [OpenRequest] expiry is judged against. */
internal fun openRequestNowMs(): Long = monotonicMs()

class OpenRequest {
    data class Pending(
        val id: Long,
        val screen: String,
        val expiresAtMs: Long,
        val expectedTopKey: String?,
        val conditional: Boolean,
        val droppedTitle: String?,
        val droppedBody: String?,
    )

    var pending by mutableStateOf<Pending?>(null)
        private set

    /**
     * The shell's top route key while it is composed, published by the shell; null while no shell
     * is up (boot, login, onboarding). A plain var, not snapshot state: the activity reads it on
     * the main thread when a share arrives, and publishing it must not recompose anything.
     */
    var currentTopKey: String? = null

    private var nextId = 0L

    /**
     * Dropped toasts of conditional requests that never reached the shell: replaced by a
     * newer request, or suppressed by a waiting outside open. The shell only toasts a
     * dropped request it consumes, so without this queue the completion a single-file
     * import carries its toast for was silently lost whenever another request landed
     * first (a notification tap during boot, a second import finishing). The shell
     * flushes these when it next consumes a request. Capped, oldest first out, and
     * consecutive duplicates collapse: a burst of imports while no shell is up must
     * not queue a burst of identical toasts (or grow without bound).
     */
    private val orphanedToasts = mutableListOf<Pair<String, String>>()

    private fun orphanToast(title: String?, body: String?) {
        if (title == null) return
        val toast = title to body.orEmpty()
        if (orphanedToasts.lastOrNull() == toast) return
        orphanedToasts += toast
        while (orphanedToasts.size > MAX_ORPHANED_TOASTS) orphanedToasts.removeAt(0)
    }

    /** The pending request is about to be replaced: its dropped toast, if any, is owed. */
    private fun orphanPendingToast() = pending?.let { orphanToast(it.droppedTitle, it.droppedBody) }

    /** The queued dropped toasts, oldest first; taking them clears the queue. */
    internal fun takeOrphanedToasts(): List<Pair<String, String>> =
        orphanedToasts.toList().also { orphanedToasts.clear() }

    /** An outside open (notification, shortcut, widget): lands if the shell is up, or reaches Ready promptly. */
    fun request(screen: String) {
        orphanPendingToast()
        pending = Pending(++nextId, screen, monotonicMs() + EXTERNAL_TTL_MS, null, false, null, null)
    }

    /**
     * Work the student started from [expectedTopKey] has finished and wants to land on [screen]:
     * only if they are still on that screen (or no shell was up when it started and one appears
     * promptly). [droppedTitle]/[droppedBody] are toasted instead when it does not land, for a
     * completion the student would otherwise never hear about; null when a summary follows anyway.
     */
    fun requestIfStillOn(screen: String, expectedTopKey: String?, droppedTitle: String?, droppedBody: String?) {
        // An explicit outside open still waiting for the shell (notification/shortcut tap
        // during boot) outranks a conditional import landing: replacing it would silently
        // lose the screen the student just asked for. The import does not land, but its
        // dropped toast is queued (see orphanedToasts), not lost with it.
        val waiting = pending
        if (waiting != null && !waiting.conditional && monotonicMs() <= waiting.expiresAtMs) {
            orphanToast(droppedTitle, droppedBody)
            return
        }
        orphanPendingToast()
        pending = Pending(++nextId, screen, monotonicMs() + IMPORT_TTL_MS, expectedTopKey, true, droppedTitle, droppedBody)
    }

    /** Clears [request] if it is still the pending one; a newer request that replaced it stays. */
    fun consume(request: Pending) {
        if (pending?.id == request.id) pending = null
    }

    companion object {
        /** Long enough for a cold start to reach the shell, far too short to survive a sign-in. */
        const val EXTERNAL_TTL_MS = 60_000L

        /** The shell normally consumes at once; this only bounds a request made before it was up. */
        const val IMPORT_TTL_MS = 120_000L

        /** Bound on queued dropped toasts (see orphanedToasts); the toast host buffers 8. */
        const val MAX_ORPHANED_TOASTS = 4
    }
}

/** Whether [request] may still navigate, judged when the shell consumes it against its top route. */
internal fun openRequestLands(request: OpenRequest.Pending, topKey: String, now: Long): Boolean =
    now <= request.expiresAtMs &&
        (!request.conditional || request.expectedTopKey == null || request.expectedTopKey == topKey || topKey == request.screen)

val LocalOpenRequest = staticCompositionLocalOf { OpenRequest() }

suspend fun pageOpened(page: String) {
    // The inbox itself is not a kind's page: matching it here would mark
    // a kind seen the moment the inbox opened — before its list loaded,
    // and even when the load then failed, dropping the badge for a change
    // never shown. InboxScreen's MarkAllSeen owns seen-marking for the inbox.
    if (page == INBOX) return
    val kind = ErpInboxKind.entries.firstOrNull { pageOf(it) == page } ?: return
    orNull { coreFlow("inbox.page_seen") { c, id -> c.changesAction(id, ChangesAction.MarkPageSeen(kind)) } }
}

@Composable
fun rememberUnseenChanges(): Int =
    AppStore.view.unseenChanges.coerceAtMost(Int.MAX_VALUE.toUInt()).toInt()

/**
 * The owner an inbox visit belongs to, normalised as the page watch
 * normalises it: padding/case variants of one username are one owner,
 * a blank name is nobody. [InboxScreen] keys its whole state on this,
 * so an account change under a composed inbox can never keep showing
 * — or MarkAllSeen/Clear, both blanket actions in the core — the
 * previous student's changes against the next student's inbox.
 */
internal fun inboxOwnerKey(user: String?): String? =
    user?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }

@Composable
fun InboxRow(count: Int) {
    val nav = LocalNav.current
    // Same demo gate as the Wrapped card (guarded multi-identity, standing
    // only when nobody is named): the seeded demo changes must not read as
    // real ERP changes from the More row either.
    val demo = wrappedCardDemo(AppStore.view.account.username, AppStore.view.account.demo, LocalUser.current)
    GroupItem(
        "Changes",
        "more.inbox",
        Lucide.Bell,
        when {
            demo && count > 0 -> "$count new · demo data, fictional"
            demo -> "Demo data · fictional"
            count > 0 -> "$count new since you last checked"
            else -> "What changed on ERP"
        },
        onClick = { nav.push(Route.Screen(INBOX)) },
        highlight = count > 0,
        trailing = {
            if (count > 0) {
                Box(Modifier.size(24.dp).background(MaterialTheme.colorScheme.error, CircleShape), Alignment.Center) {
                    Text(if (count > 9) "9+" else "$count", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onError)
                }
            } else {
                Chevron()
            }
        },
    )
}

/** Which changes the list shows: all, or one kind. */
private sealed interface InboxFilter {
    data object All : InboxFilter
    data class Of(val kind: ErpInboxKind) : InboxFilter
}

private fun InboxFilter.keeps(change: ErpInboxChange): Boolean = when (this) {
    InboxFilter.All -> true
    is InboxFilter.Of -> change.kind() == kind
}

/** The page a change belongs to, from its structured detail. */
fun ErpInboxChange.kind(): ErpInboxKind = when (detail) {
    is ErpInboxChangeDetail.AttendancePercentChanged,
    is ErpInboxChangeDetail.AttendanceSummaryPercentChanged -> ErpInboxKind.ATTENDANCE
    is ErpInboxChangeDetail.NewNotice -> ErpInboxKind.NOTICES
}

/** An ERP-printed percent as the inbox draws it: "82%", "83.7%". */
fun percentText(percent: Float?): String? {
    val value = percent?.takeIf { it.isFinite() && it in 0f..100f } ?: return null
    val text = if (value % 1f == 0f) value.toInt().toString()
    else value.toString().trimEnd('0').trimEnd('.')
    return "$text%"
}

private fun percentMove(old: Float?, new: Float?): String {
    val before = percentText(old)
    val after = percentText(new)
    return when {
        before != null && after != null -> "Attendance $before \u2192 $after"
        after != null -> "Attendance now $after"
        before != null -> "Attendance was $before"
        else -> "Attendance percent updated"
    }
}

/** What the change is about: the course by name when ERP gave one. */
fun ErpInboxChange.title(): String = when (val detail = detail) {
    is ErpInboxChangeDetail.AttendancePercentChanged ->
        detail.courseName?.takeIf { it.isNotBlank() } ?: detail.courseCode
    is ErpInboxChangeDetail.AttendanceSummaryPercentChanged -> "Overall attendance"
    is ErpInboxChangeDetail.NewNotice -> detail.title
}

/** What happened, rendered from the structured fields. */
fun ErpInboxChange.body(): String = when (val detail = detail) {
    is ErpInboxChangeDetail.AttendancePercentChanged -> percentMove(detail.oldPercent, detail.newPercent)
    is ErpInboxChangeDetail.AttendanceSummaryPercentChanged -> percentMove(detail.oldPercent, detail.newPercent)
    is ErpInboxChangeDetail.NewNotice ->
        "New notice" + (detail.date?.takeIf { it.isNotBlank() }?.let { " \u00b7 $it" } ?: "")
}

/** The percent move as (before, after) for the delta pill; null without a new figure. */
fun ErpInboxChange.delta(): Pair<String?, String>? = when (val detail = detail) {
    is ErpInboxChangeDetail.AttendancePercentChanged ->
        percentText(detail.newPercent)?.let { percentText(detail.oldPercent) to it }
    is ErpInboxChangeDetail.AttendanceSummaryPercentChanged ->
        percentText(detail.newPercent)?.let { percentText(detail.oldPercent) to it }
    is ErpInboxChangeDetail.NewNotice -> null
}

/** Up is good news, down is worth a look; no threshold is invented. */
@Composable
private fun ErpInboxChange.deltaTone(): Tone {
    val (old, new) = when (val detail = detail) {
        is ErpInboxChangeDetail.AttendancePercentChanged -> detail.oldPercent to detail.newPercent
        is ErpInboxChangeDetail.AttendanceSummaryPercentChanged -> detail.oldPercent to detail.newPercent
        is ErpInboxChangeDetail.NewNotice -> null to null
    }
    return when {
        old == null || new == null || old == new -> neutralTone
        new > old -> AppTheme.tones.success
        else -> AppTheme.tones.warning
    }
}

/**
 * The ids to mark new on this visit: the unseen ids, plus any change that arrived
 * after the first fetch but before MarkAllSeen landed (it is in [shownIds] but was
 * not in [firstIds]) — the blanket mark-seen already counted it as seen, so without
 * this it would lose its new mark and its badge without ever being shown as new.
 * Intersected with what is actually shown, so a since-cleared id cannot put more
 * new than total in the summary.
 */
internal fun inboxFreshIds(unseen: Set<String>, firstIds: Set<String>, shownIds: Set<String>): Set<String> =
    (unseen + (shownIds - firstIds)) intersect shownIds

/**
 * Whether a change recorded while the inbox is open must reload it: only once the
 * first load has landed (that load's own fetch/mark-seen already accounts for
 * anything arriving during it, and the loaded flag flipping re-judges a badge
 * that rose meanwhile). Without this the open list — empty state included —
 * stayed stale under a rising badge until the student left and re-entered.
 */
internal fun inboxShouldReload(unseen: UInt, loaded: Boolean): Boolean = loaded && unseen > 0u


@Composable
fun InboxScreen() {
    val account = AppStore.view.account
    // Owner isolation on the shell side (the core store is already
    // namespace- and owner-stamp-bound): keying on the owner disposes
    // the loaded list, fresh marks and any open clear dialog the
    // moment the account changes, and cancels the visit's effects, so
    // a stale list is never rendered for — or cleared against — the
    // next student. The demo label is judged like the Wrapped card's:
    // guarded multi-identity, so DEMO2026 in either slice is labelled
    // before its standing flips and any real identity never is on a
    // stale standing. The owner key stays the account username alone.
    val demo = wrappedCardDemo(account.username, account.demo, LocalUser.current)
    key(inboxOwnerKey(account.username)) {
        InboxScreenContent(demo = demo)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun InboxScreenContent(demo: Boolean) {
    val nav = LocalNav.current
    val scope = rememberCoroutineScope()
    var changes by remember { mutableStateOf<List<ErpInboxChange>?>(null) }
    var problem by remember { mutableStateOf<Problem?>(null) }
    var round by remember { mutableIntStateOf(0) }
    var fresh by remember { mutableStateOf(emptySet<String>()) }
    var filter by remember { mutableStateOf<InboxFilter>(InboxFilter.All) }
    var menu by remember { mutableStateOf(false) }
    var confirmClear by remember { mutableStateOf(false) }
    var clearing by remember { mutableStateOf(false) }
    var loading by remember { mutableStateOf(false) }
    // The unseen count when the clear dialog was opened: Clear is a blanket
    // delete, so a change arriving while the dialog is up (never shown in
    // its counts) must abort the confirm, not be deleted unseen.
    var clearBaselineUnseen by remember { mutableStateOf<UInt?>(null) }
    val unseenCount = AppStore.view.unseenChanges
    // The menu and clear dialog only compose over a non-empty list, so a load landing
    // empty under either (a reload already in flight when the dialog opened, a trim
    // while the menu was up) left their state set with nothing on screen to dismiss:
    // the menu popped open unprompted on the next change, and a stuck confirmClear
    // blocked every later reload below, leaving the inbox empty under a rising badge
    // until the student left and re-entered. Reset both with the list they belonged to;
    // clearing confirmClear re-judges the badge and reloads then.
    LaunchedEffect(changes.isNullOrEmpty()) {
        if (changes.isNullOrEmpty()) {
            menu = false
            confirmClear = false
            clearBaselineUnseen = null
        }
    }
    // Not while a clear is in flight: its re-fetch already accounts for what
    // survives it, and a reload racing it would mark seen a change the blanket
    // Clear is about to delete. The clearing flag flipping re-judges the badge.
    // Not while the clear dialog is up either: its counts are the list the
    // student is approving, and a reload under it would change them (the
    // baseline check on confirm catches the arrival instead; closing the
    // dialog re-judges the badge and reloads then).
    LaunchedEffect(unseenCount, changes != null, clearing, confirmClear) {
        if (!clearing && !confirmClear && inboxShouldReload(unseenCount, changes != null)) round++
    }
    LaunchedEffect(round) {
        val myRound = round
        loading = true
        try {
            problem = null
            flow("inbox.open") { id ->
                val loaded = offMain("ui.inbox", "open", id) {
                    val core = AppCore.await()
                    // Changes first, then unseen: a change landing between the two is
                    // named by unseen (and picked up by the re-fetch below), instead of
                    // sitting in the list unmarked while the summary says caught up.
                    val first = core.changes(id)
                    core.unseenChangeIds(id).toSet() to first
                }
                if (loaded == null) {
                    // offMain already logged the failure; a failed load is not an empty inbox,
                    // and nothing is marked seen, so a retry still shows what is new.
                    problem = Problem(ProblemKind.UNEXPECTED, "Couldn't load changes", "Please try again.", id, retryable = true, userInitiated = true, scope = null)
                    // A live-arrival reload failing over a list already on screen:
                    // the problem view only renders with no list, so without this
                    // the stale list reads as current and the arrival stays hidden.
                    if (changes != null) showToast("Couldn't load changes", "Please try again.", tone = ToastTone.Error)
                    return@flow
                }
                val (unseen, loadedAll) = loaded
                // The list keys rows by id and groups by day: a duplicated id would crash the
                // LazyColumn and an out-of-order batch would scramble the day headers.
                // Normalise here, whatever the store handed up.
                // Sorted first, so a duplicated id keeps its newest copy, not whichever
                // stale copy the store happened to hand up first.
                val first = loadedAll.sortedByDescending { it.atMs }.distinctBy { it.id }
                // Marking seen is its own offMain call: if it fails (logged there), the changes
                // just fetched still show, with their new marks, instead of being discarded.
                // Re-fetch in the same call, after the mark: MarkAllSeen is a blanket
                // watermark, so a change a sync recorded between the first fetch and the
                // mark is already counted seen — the re-fetch is what still shows it,
                // marked new for this visit (see inboxFreshIds). Anything arriving after
                // the mark keeps its badge as usual. A failed re-fetch falls back to the
                // first list rather than discarding it.
                val refetched = offMain("ui.inbox", "mark seen", id) {
                    val core = AppCore.await()
                    core.changesAction(id, ChangesAction.MarkAllSeen)
                    core.changes(id)
                }
                val all = refetched?.sortedByDescending { it.atMs }?.distinctBy { it.id } ?: first
                // Union with this visit's earlier new marks: a live-arrival reload
                // must not strip the New mark from changes that were new when the
                // student opened the inbox. Intersected with what is shown now, so
                // a since-cleared id cannot inflate the summary.
                fresh = (fresh + inboxFreshIds(
                    unseen,
                    first.mapTo(mutableSetOf()) { it.id },
                    all.mapTo(mutableSetOf()) { it.id },
                )) intersect all.mapTo(mutableSetOf()) { it.id }
                changes = all
                Log.info("ui.inbox", "open", id, mapOf("changes" to "${changes?.size}", "new" to "${fresh.size}"))
            }
        } finally {
            // Only the current round clears the flag: a cancelled load's
            // finally can land after its successor set it.
            if (round == myRound) loading = false
        }
    }
    val open: (ErpInboxChange) -> Unit = { change ->
        val target = pageOf(change.kind())
        scope.logAction("inbox.open_change", "ui.inbox", "open ${change.kind().name.lowercase()}")
        if (target in navTabs) nav.goTab(target) else nav.push(Route.Screen(target))
    }
    Page("Changes", INBOX, actions = {
        if (!changes.isNullOrEmpty()) {
            Box {
                IconButton({ menu = true }, Modifier.testTag("inbox.more")) { Icon(Lucide.EllipsisVertical, "More") }
                DropdownMenu(menu, { menu = false }) {
                    DropdownMenuItem(
                        { Text("Clear all…", color = MaterialTheme.colorScheme.error) },
                        { menu = false; clearBaselineUnseen = unseenCount; confirmClear = true },
                        Modifier.testTag("inbox.clear"),
                        leadingIcon = { Icon(Lucide.Trash2, null, tint = MaterialTheme.colorScheme.error) },
                        // A clear already in flight must not be confirmed again: the
                        // second blanket Clear would delete changes that arrived
                        // after the first, which the student never saw or approved.
                        // Nor while a reload is in flight: it could land after the
                        // clear's re-fetch and resurrect the cleared list on screen
                        // (badge already zero) until the student re-enters.
                        enabled = !clearing && !loading,
                    )
                }
            }
        }
    }) { padding ->
        val list = changes
        if (list == null) {
            Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    if (demo) InboxDemoLabel(Modifier.padding(horizontal = 16.dp))
                    problem?.let { ProblemView(it, { round++ }, Modifier.testTag("inbox.error")) }
                        ?: LoadingIndicator(Modifier.testTag("inbox.loading"))
                }
            }
            return@Page
        }
        if (list.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(padding), Alignment.Center) {
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    // Labelled even empty (e.g. after clearing the seeded
                    // demo changes): the screen is still demo data's.
                    if (demo) InboxDemoLabel(Modifier.padding(horizontal = 16.dp))
                    EmptyView(Lucide.Bell, "No changes yet", Modifier.testTag("inbox.empty"))
                }
            }
            return@Page
        }
        val newIds = fresh
        // A filter whose changes are gone (none left of that kind) falls back to all.
        val shownFilter = filter.takeIf { f -> f == InboxFilter.All || list.any { f.keeps(it) } } ?: InboxFilter.All
        val shown = remember(list, shownFilter) { list.filter { shownFilter.keeps(it) } }
        val today = epochDayOf(nowMs())
        LazyColumn(
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = padding.calculateTopPadding(), bottom = padding.calculateBottomPadding() + 16.dp),
            verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
        ) {
            if (demo) item("demo_label") { InboxDemoLabel(Modifier.padding(top = 2.dp, bottom = 8.dp)) }
            // Intersect with the rows shown: unseen ids fetched a moment earlier can
            // name a change since trimmed/cleared, and "5 new · 3 total" must not render.
            item("summary") { InboxSummary(list.count { it.id in newIds }, list.size) }
            item("filters") { InboxFilters(list, shownFilter) { filter = it } }
            shown.groupBy { epochDayOf(it.atMs) }.forEach { (day, items) ->
                item("day.$day") { DayHeader(dayLabel(day, today), items.count { it.id in newIds }, items.size) }
                // Namespaced: a restored change id ("summary", "day.5") must not collide
                // with this list's own static/day keys and crash the LazyColumn.
                itemsIndexed(items, key = { _, c -> "change.${c.id}" }) { i, change ->
                    ChangeRow(change, change.id in newIds, ListItemDefaults.segmentedShapes(i, items.size).shape) { open(change) }
                }
            }
        }
    }
    val list = changes.orEmpty()
    if (confirmClear && list.isNotEmpty()) {
        ClearDialog(
            total = list.size,
            new = list.count { it.id in fresh },
            onDismiss = { confirmClear = false; clearBaselineUnseen = null },
        ) {
            confirmClear = false
            val baseline = clearBaselineUnseen
            clearBaselineUnseen = null
            if (baseline == null || baseline != 0u || unseenCount != baseline) {
                // Unseen changes exist that the dialog's counts never
                // included — arrived under it, or just before it opened:
                // the blanket Clear would delete them unseen. Closing
                // re-judges the badge and reloads with them shown.
                showToast("New changes arrived", "Review them before clearing.", tone = ToastTone.Error)
            } else if (!clearing) {
                clearing = true
                val clearedIds = list.mapTo(mutableSetOf()) { it.id }
                scope.launch {
                    try {
                        if (attempt { coreFlow("inbox.clear") { c, f -> c.changesAction(f, ChangesAction.Clear) } }.isSuccess) {
                            // Re-fetch, like the mark-seen path: a change recorded
                            // after the clear (or surviving it) must show instead of
                            // the list claiming empty while the badge disagrees.
                            val remaining = offMain("ui.inbox", "clear re-fetch") {
                                coreFlow("inbox.clear_refetch") { c, f -> c.changes(f) }
                            }?.sortedByDescending { it.atMs }?.distinctBy { it.id }
                            if (remaining == null) {
                                // The clear landed but what survived it is
                                // unknown: claiming an empty inbox would be
                                // a guess. Reload from scratch instead; a
                                // failed reload shows its problem view.
                                showToast("Changes cleared", "Couldn't reload the list. Please try again.", tone = ToastTone.Error)
                                changes = null
                                fresh = emptySet()
                                filter = InboxFilter.All
                                round++
                            } else {
                                changes = remaining
                                fresh = inboxFreshIds(
                                    emptySet(),
                                    clearedIds,
                                    remaining.mapTo(mutableSetOf()) { it.id },
                                )
                                if (remaining.isEmpty()) filter = InboxFilter.All
                            }
                        } else {
                            // The dialog already closed; without this the unchanged list reads as
                            // a clear that silently did not happen.
                            showToast("Couldn't clear changes", "Please try again.", tone = ToastTone.Error)
                        }
                    } finally {
                        clearing = false
                    }
                }
            }
        }
    }
}

internal fun dayLabel(day: Int, today: Int): String = when (today.toLong() - day.toLong()) {
    // Long diff: epochDayOf saturates an extreme atMs to Int.MIN/MAX_VALUE, so
    // the Int subtraction overflowed (the wrapped value happened to stay in the
    // year branch, but the maths must not rely on that).
    0L -> "Today"
    1L -> "Yesterday"
    // A future-dated change (clock skew on the ERP side) is tomorrow, not a bare weekday.
    -1L -> "Tomorrow"
    // Within the week the weekday is unambiguous; older (or further future) needs
    // the year, or last January reads as this January.
    in 2L..6L, in -6L..-2L -> formatDay(day, "EEEE, d MMMM")
    else -> formatDay(day, "EEEE, d MMMM yyyy")
}

/**
 * Mock-honesty label, as on every feature screen: the demo account's
 * inbox is seeded from its bundle (notices + summary percent), so it
 * must never read as changes a real ERP sweep found. Callers gate it
 * on the demo account (see [InboxScreen]); a real student's sweep-fed
 * changes are never labelled.
 */
@Composable
private fun InboxDemoLabel(modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    // Measurements mirror design Callout (Vitap): large 16dp radius, 12dp padding.
    Row(
        modifier.fillMaxWidth().background(tone.subtle, MaterialTheme.shapes.large)
            .padding(12.dp).testTag("inbox.demo_label"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Icon(Lucide.Info, null, Modifier.padding(top = 1.dp).size(18.dp), tint = tone.base)
        Text(
            "Demo data — not your ERP data. These changes are fictional.",
            Modifier.weight(1f),
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}

/** "5 new · 14 total" under the title, or "14 total · all caught up". */
@Composable
private fun InboxSummary(new: Int, total: Int) {
    val scheme = MaterialTheme.colorScheme
    Row(Modifier.padding(start = 4.dp, top = 2.dp).testTag("inbox.summary"), verticalAlignment = Alignment.CenterVertically) {
        if (new > 0) Dot(Modifier.padding(end = 8.dp), size = 8.dp, color = AppTheme.tones.accent)
        Text(
            if (new == 0) "$total total · all caught up" else "$new new · $total total",
            style = MaterialTheme.typography.bodyMedium.nums(),
            color = scheme.onSurfaceVariant,
        )
    }
}

/** All, then each kind that has changes, with counts. */
@Composable
private fun InboxFilters(list: List<ErpInboxChange>, picked: InboxFilter, onPick: (InboxFilter) -> Unit) {
    val haptics = rememberHaptics()
    val kinds = remember(list) { list.groupingBy { it.kind() }.eachCount() }
    val chips = buildList {
        add(Triple<InboxFilter, String, Int>(InboxFilter.All, "All", list.size))
        ErpInboxKind.entries.forEach { kind -> kinds[kind]?.let { add(Triple(InboxFilter.Of(kind), labelOf(kind), it)) } }
    }
    LazyRow(
        Modifier.fillMaxWidth().padding(top = 8.dp, bottom = 4.dp).testTag("inbox.filters"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        items(chips, key = { it.first.toString() }) { (filter, label, count) ->
            val selected = filter == picked
            val tag = when (filter) {
                InboxFilter.All -> "all"
                is InboxFilter.Of -> filter.kind.name.lowercase()
            }
            FilterChip(
                selected = selected,
                onClick = { haptics.tick(); onPick(filter) },
                label = {
                    Text(
                        buildAnnotatedString {
                            append(label)
                            withStyle(SpanStyle(fontWeight = FontWeight.Normal)) { append("  $count") }
                        },
                        style = MaterialTheme.typography.labelLarge.nums(),
                        maxLines = 1,
                    )
                },
                leadingIcon = if (selected) ({ Icon(Lucide.Check, null, Modifier.size(FilterChipDefaults.IconSize)) }) else null,
                colors = FilterChipDefaults.filterChipColors(),
                modifier = Modifier.testTag("inbox.filter.$tag"),
            )
        }
    }
}

/** A quiet day header with its new count (or its count) on the right. */
@Composable
private fun DayHeader(day: String, new: Int, total: Int) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 16.dp, bottom = 6.dp).testTag("inbox.day"),
        verticalAlignment = Alignment.Bottom,
    ) {
        Text(day, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, color = scheme.onSurfaceVariant)
        Text(
            if (new > 0) "$new new" else "$total",
            style = MaterialTheme.typography.labelMedium.nums(),
            color = if (new > 0) AppTheme.tones.accent else scheme.onSurfaceVariant,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ChangeRow(change: ErpInboxChange, new: Boolean, shape: Shape, onClick: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val accent = tones.accent
    val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
    val badge = if (new) tones.accentTone
    else Tone(scheme.onSurfaceVariant, scheme.surfaceContainerHighest, scheme.onSurfaceVariant)
    Row(
        Modifier.fillMaxWidth()
            .clip(shape)
            .background(if (new) tones.accentTone.subtle.copy(alpha = 0.6f) else AppTheme.colors.card)
            .then(
                // The accent edge marks what came since the last visit, for the whole visit.
                if (new) Modifier.drawBehind {
                    val w = 3.dp.toPx()
                    // Start edge, not physical left: in RTL the row starts at the right.
                    val x = if (rtl) size.width - w else 0f
                    drawRoundRect(accent, Offset(x, 10.dp.toPx()), Size(w, size.height - 20.dp.toPx()), CornerRadius(w, w))
                } else Modifier,
            )
            .tappable(onClick, change.title(), Role.Button)
            .padding(start = 12.dp, top = 12.dp, end = 14.dp, bottom = 12.dp)
            .testTag("inbox.change"),
        verticalAlignment = Alignment.Top,
    ) {
        KindBadge(change.kind(), badge, 40.dp)
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(change.title(), Modifier.weight(1f).padding(end = 8.dp), style = MaterialTheme.typography.titleSmall)
                Text(clock(minuteOf(change.atMs), is24Hour()), style = MaterialTheme.typography.labelSmall.nums(), color = scheme.onSurfaceVariant)
            }
            Text(change.body(), Modifier.padding(top = 2.dp), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant)
            val delta = change.delta()
            if (delta != null || new) {
                FlowRow(
                    Modifier.padding(top = 8.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    if (delta != null) DeltaPill(delta, change.deltaTone())
                    if (new) StatusChip("New", tones.accentTone, Modifier.testTag("inbox.change.new"))
                }
            }
        }
    }
}

/** "78% \u2192 73%" in the move's tone; just the new value when there was none before. */
@Composable
private fun DeltaPill(delta: Pair<String?, String>, tone: Tone) {
    Text(
        buildAnnotatedString {
            delta.first?.let { before ->
                withStyle(SpanStyle(color = tone.onSubtle, fontWeight = FontWeight.Medium)) { append(before) }
                append(" \u2192 ")
            }
            append(delta.second)
        },
        Modifier.background(tone.subtle, RoundedCornerShape(50)).padding(horizontal = 9.dp, vertical = 3.dp).testTag("inbox.delta"),
        style = MaterialTheme.typography.labelMedium.nums(fontWeight = FontWeight.Bold),
        color = tone.onSubtle,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun KindBadge(kind: ErpInboxKind, tone: Tone, size: Dp) {
    Box(Modifier.size(size).background(tone.subtle, shapeOf(kind)), Alignment.Center) {
        Icon(iconOf(kind), null, Modifier.size(size * 0.45f), tint = tone.base)
    }
}

@Composable
private fun ClearDialog(total: Int, new: Int, onDismiss: () -> Unit, onConfirm: () -> Unit) {
    val tones = AppTheme.tones
    AppDialog(
        onDismiss = onDismiss,
        title = if (total == 1) "Clear this change?" else "Clear all $total changes?",
        confirm = if (total == 1) "Clear" else "Clear all",
        onConfirm = onConfirm,
        modifier = Modifier.testTag("inbox.clear.dialog"),
        icon = Lucide.Trash2,
        danger = true,
        confirmTag = "inbox.clear.confirm",
        dismissTag = "inbox.clear.cancel",
    ) {
        FlowRow(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterHorizontally),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (new > 0) StatusChip("$new new", tones.accentTone)
            StatusChip("$total in all", neutralTone)
        }
        Text(
            "They leave this list for good. Your pages stay as they are, and new changes still show up here.",
            Modifier.padding(top = 12.dp),
        )
    }
}

private fun labelOf(kind: ErpInboxKind): String = when (kind) {
    ErpInboxKind.ATTENDANCE -> "Attendance"
    ErpInboxKind.NOTICES -> "Notices"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun shapeOf(kind: ErpInboxKind): Shape = when (kind) {
    ErpInboxKind.ATTENDANCE -> MaterialShapes.Cookie9Sided.toShape()
    ErpInboxKind.NOTICES -> MaterialShapes.Flower.toShape()
}

private fun iconOf(kind: ErpInboxKind): ImageVector = when (kind) {
    ErpInboxKind.ATTENDANCE -> Lucide.CalendarCheck
    ErpInboxKind.NOTICES -> Lucide.Bell
}

fun pageOf(kind: ErpInboxKind): String = when (kind) {
    ErpInboxKind.ATTENDANCE -> "attendance"
    ErpInboxKind.NOTICES -> "notices"
}
