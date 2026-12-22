package mitaoemate.features.developer

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.snapshots.SnapshotStateList
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.SquareActivity
import mitaoemate.core.Run
import mitaoemate.core.RunKind
import mitaoemate.data.epochDayOf
import mitaoemate.observability.Inspector
import mitaoemate.platform.nowMs
import mitaoemate.ui.ACTIVITY
import mitaoemate.ui.AppSheet
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.EmptyState
import mitaoemate.ui.LocalNav
import mitaoemate.ui.Page
import mitaoemate.ui.Route
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ActivitySheet(onDismiss: () -> Unit) {
    // Opens once the runs are read, straight at its height (wrapping them, at most 4/5 of the
    // screen): no half-height stop, no jump when they arrive.
    val runs = Inspector.recentRuns.collectAsState().value ?: return
    val nav = LocalNav.current
    val density = LocalDensity.current
    val containerHeightPx = LocalWindowInfo.current.containerSize.height
    val max = if (containerHeightPx > 0) with(density) { (containerHeightPx * 0.8f).toDp() } else 600.dp
    val live = liveOf(runs)
    AppSheet(onDismiss, "activity.sheet") {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Activity", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Button({ onDismiss(); nav.push(Route.Screen(ACTIVITY)) }, Modifier.testTag("activity.all"), variant = ButtonVariant.Ghost) { Text("See all") }
        }
        val card = MaterialTheme.colorScheme.surfaceContainerHigh
        LazyColumn(Modifier.heightIn(max = max), contentPadding = PaddingValues(8.dp, 0.dp, 8.dp, 16.dp), verticalArrangement = Arrangement.spacedBy(RUN_GAP)) {
            live?.let { run ->
                item(key = "live", contentType = "live") {
                    LiveRunHero(run, Modifier.then(quickItem()).padding(bottom = 8.dp))
                }
            }
            runItems(runs.filter { it !== live }, SHEET_RUNS, card, empty = if (live == null) "Nothing yet" else null)
        }
    }
}

@Composable
fun ActivityScreen(showOlder: Boolean = false) {
    var older by remember(showOlder) { mutableStateOf(showOlder) }
    var filter by rememberSaveable { mutableStateOf(RunFilter.ALL) }
    val unfolded = remember { mutableStateListOf<String>() }
    val runs = rememberAllRuns(older)
    val live = runs?.let(::liveOf)
    val rest = runs?.filter { it !== live }
    val card = AppTheme.colors.card
    Page("Activity", ACTIVITY) { padding ->
        LazyColumn(
            contentPadding = PaddingValues(start = 8.dp, end = 8.dp, top = padding.calculateTopPadding(), bottom = padding.calculateBottomPadding()),
            verticalArrangement = Arrangement.spacedBy(RUN_GAP),
        ) {
            live?.let { run ->
                item(key = "live", contentType = "live") { LiveRunHero(run, Modifier.then(quickItem()).padding(top = 4.dp, bottom = 6.dp)) }
            }
            // Chips stay while a non-All filter is picked even if the rest empties out
            // (a restored filter, only the live run left): hiding them would strand the
            // pick with no way back to All.
            if (!rest.isNullOrEmpty() || (rest != null && filter != RunFilter.ALL)) {
                item(key = "filters", contentType = "filters") { Filters(rest.orEmpty(), filter, { filter = it }, Modifier.then(quickItem())) }
            }
            runItems(
                rest?.filter(filter.test),
                Int.MAX_VALUE,
                card,
                empty = when {
                    filter != RunFilter.ALL -> "Nothing here"
                    live == null -> "Nothing yet"
                    else -> null
                },
                unfolded = unfolded,
            )
            if (!older && runs != null) {
                item(key = "older") {
                    Box(Modifier.fillMaxWidth().then(quickItem()).padding(vertical = 13.dp), Alignment.Center) {
                        Button({ older = true }, Modifier.testTag("activity.older"), variant = ButtonVariant.Tonal) { Text("Show older") }
                    }
                }
            }
        }
    }
}

@Composable
internal fun rememberAllRuns(older: Boolean): List<Run>? {
    val recent by Inspector.recentRuns.collectAsState()
    if (!older) return recent
    // This session's runs stay while both files are read.
    return Inspector.allRuns.collectAsState().value ?: recent
}

/**
 * Still going or waiting in this process. A saved run from before it (legacy history
 * can carry a running or waiting step) is not live now, however its steps read.
 */
private fun isLive(run: Run): Boolean = (run.running || run.waiting) && run.startT >= Inspector.startedAt

/** The run pinned on top: the newest still going, or waiting. */
private fun liveOf(runs: List<Run>): Run? = runs.firstOrNull(::isLive)

private const val SHEET_RUNS = 5

internal val RUN_GAP = 3.dp

/** Activity's chips: each a view over what Rust says of a run. */
private enum class RunFilter(val label: String, val test: (Run) -> Boolean) {
    ALL("All", { true }),
    LOOK("Needs a look", { it.failed || it.waiting }),
    YOURS("Yours", { it.kind == RunKind.USER }),
    BACKGROUND("Background", { it.kind == RunKind.BACKGROUND }),
}

@Composable
private fun Filters(runs: List<Run>, picked: RunFilter, onPick: (RunFilter) -> Unit, modifier: Modifier) {
    Row(modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 4.dp, vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        RunFilter.entries.forEach { f ->
            val on = f == picked
            ChoiceChip(
                selected = on,
                onClick = { onPick(f) },
                label = "${f.label}  ${runs.count(f.test)}",
                modifier = Modifier.testTag("activity.filter.${f.name.lowercase()}"),
                icon = if (on) Lucide.Check else null,
            )
        }
    }
}

/** A run's place in the list: its card, or back-to-back quiet runs folded into one row. */
private sealed interface Entry {
    data class Card(val run: Run) : Entry
    data class Fold(val id: String, val runs: List<Run>, val open: Boolean) : Entry
}

/**
 * [runs] grouped by when they ended, newest first, each group one segmented card stack. With
 * [unfolded] (the fold ids opened), 2+ quiet runs in a row fold into one row that opens in place.
 * [empty] shows when nothing is left; null shows nothing.
 */
internal fun LazyListScope.runItems(
    runs: List<Run>?,
    limit: Int,
    container: Color,
    inset: Dp = 0.dp,
    empty: String? = "Nothing yet",
    unfolded: SnapshotStateList<String>? = null,
) {
    if (runs == null) return
    if (runs.isEmpty()) {
        empty?.let { item(key = "empty", contentType = "empty") { EmptyState(Lucide.SquareActivity, it, Modifier.fillMaxWidth().then(quickItem()).padding(vertical = 32.dp)) } }
        return
    }
    val now = nowMs()
    // Runs arrive newest-started first, but the groups are by when they ended: a
    // long run that started yesterday and ended a minute ago would otherwise sit
    // below today's earlier groups, and the sheet's limit could cut it for runs
    // that ended long before it. Sort by end (stable, so equal ends keep log
    // order) before capping. Running runs always show, and running/waiting runs
    // first: groupBy keeps first-encounter order, so an older waiting run would
    // otherwise put its "Now" group below today's finished groups.
    // distinctBy id: a duplicated history line (torn append, restored file)
    // otherwise puts two items under one LazyColumn key and crashes the list.
    val byEnd = runs.sortedByDescending { it.endT ?: it.startT }.distinctBy { it.id }
    // Live waiting runs are protected like running ones: a waiting run is
    // not `running`, its endT is null so it sorts by its (old) start, and
    // the sheet's limit cut it for five newer finished runs — the OTP wait
    // the sheet exists to surface, gone.
    // Pick who survives the cap by index, then keep byEnd order: concatenating
    // protected-first moved a legacy (not live) running run from days ago above
    // today's groups under its old date header.
    val protected = byEnd.indices.filter { byEnd[it].running || isLive(byEnd[it]) }.toSet()
    val kept = protected + byEnd.indices.filterNot { it in protected }.take(limit.coerceAtLeast(0))
    val capped = byEnd.filterIndexed { i, _ -> i in kept }
    val shown = capped.filter(::isLive) + capped.filterNot(::isLive)
    shown.groupBy { groupOf(it, now) }.entries.forEachIndexed { gi, (g, members) ->
        item(key = "group.${g.first}", contentType = "group") { GroupHeader(g.second, members, gi == 0, inset) }
        val entries = entriesOf(members, unfolded)
        entries.forEachIndexed { i, entry ->
            when (entry) {
                is Entry.Card -> item(key = "run.${entry.run.id}", contentType = "run") {
                    RunCard(entry.run, container, flowSegment(i, entries.lastIndex), Modifier.then(quickItem()).padding(horizontal = inset))
                }
                is Entry.Fold -> item(key = entry.id, contentType = "fold") {
                    QuietFold(entry, container, flowSegment(i, entries.lastIndex), Modifier.then(quickItem()).padding(horizontal = inset)) {
                        unfolded?.let { if (!it.remove(entry.id)) it.add(entry.id) }
                    }
                }
            }
        }
    }
}

private fun entriesOf(members: List<Run>, unfolded: SnapshotStateList<String>?): List<Entry> {
    if (unfolded == null) return members.map(Entry::Card)
    val streaks = mutableListOf<MutableList<Run>>()
    for (run in members) {
        val last = streaks.lastOrNull()
        if (run.quiet && last != null && last.first().quiet) last += run else streaks += mutableListOf(run)
    }
    return streaks.flatMap { streak ->
        if (streak.size < 2) streak.map(Entry::Card)
        else {
            // Anchored on the oldest run: a new quiet run joining the top of the streak
            // (the live case) must not change the fold's identity and snap it shut.
            val id = "fold.${streak.last().id}"
            val open = id in unfolded
            listOf(Entry.Fold(id, streak, open)) + if (open) streak.map(Entry::Card) else emptyList()
        }
    }
}

@Composable
private fun LazyItemScope.GroupHeader(group: String, members: List<Run>, first: Boolean, inset: Dp) {
    val scheme = MaterialTheme.colorScheme
    val danger = AppTheme.tones.danger.base
    val failed = members.count { it.failed && !it.running }
    Text(
        buildAnnotatedString {
            append(group)
            if (group != NOW) withStyle(SpanStyle(color = scheme.onSurfaceVariant, fontWeight = FontWeight.Medium)) {
                append("  ${members.size}")
                if (failed > 0) {
                    append(" · ")
                    withStyle(SpanStyle(color = danger, fontWeight = FontWeight.SemiBold)) { append("$failed failed") }
                }
            }
        },
        Modifier.then(quickItem()).padding(start = inset + 10.dp, top = if (first) 6.dp else 14.dp, bottom = 6.dp).semantics { heading() },
        style = MaterialTheme.typography.titleSmall.nums(),
        color = scheme.onSurface,
    )
}

@Composable
private fun QuietFold(fold: Entry.Fold, container: Color, shape: Shape, modifier: Modifier, onToggle: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val turn by animateFloatAsState(if (fold.open) 180f else 0f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "fold-chevron")
    Surface(onToggle, modifier.fillMaxWidth().testTag("activity.fold").semantics { stateDescription = if (fold.open) "expanded" else "collapsed" }, shape = shape, color = container) {
        Row(Modifier.padding(start = 12.dp, end = 14.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Box(Modifier.width(38.dp), Alignment.Center) {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    repeat(2) { Box(Modifier.size(7.dp).border(1.5.dp, scheme.outline, CircleShape)) }
                }
            }
            Text(
                buildAnnotatedString {
                    withStyle(SpanStyle(color = scheme.onSurface.copy(alpha = 0.8f), fontWeight = FontWeight.Medium)) { append("${fold.runs.size} quiet runs") }
                    append(" · " + fold.runs.map { it.title }.distinct().joinToString(", "))
                },
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodyMedium.nums(),
                color = scheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Icon(Lucide.ChevronDown, if (fold.open) "Fold" else "Unfold", Modifier.size(16.dp).rotate(turn), tint = scheme.onSurfaceVariant)
        }
    }
}

private const val NOW = "Now"

/** Group identity to its label: the label alone ("Wed 1 Jan") merges the same
 *  month-day from different years (saved history, a torn clock) into one group. */
private fun groupOf(run: Run, now: Long): Pair<String, String> {
    if (isLive(run)) return "now" to NOW
    // A time ahead of the clock (it was set back since) counts as now.
    val end = minOf(run.endT ?: run.startT, now)
    val day = epochDayOf(end)
    val label = when (epochDayOf(now).toLong() - day) {
        0L -> if (now - end < 15 * 60_000) "Just now" else "Earlier today"
        1L -> "Yesterday"
        in 2L..6L -> formatDay(day, "EEEE")
        else -> formatDay(day, "EEE d MMM")
    }
    return "$day:$label" to label
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun LazyItemScope.quickItem(): Modifier = MaterialTheme.motionScheme.let {
    Modifier.animateItem(fadeInSpec = it.fastEffectsSpec(), placementSpec = it.fastSpatialSpec(), fadeOutSpec = it.fastEffectsSpec())
}
