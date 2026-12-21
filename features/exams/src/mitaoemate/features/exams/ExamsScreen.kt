package mitaoemate.features.exams

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.Exams
import mitaoemate.core.PageId
import mitaoemate.core.examPaperDone
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Pips
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow
import mitaoemate.ui.rememberSyncedPager
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.SemesterPicker

@Composable
fun ExamsScreen() {
    var viewed by remember(SemesterChoice.selected) { mutableStateOf("") }
    val page = rememberPage<Exams>(PageId.Exams, item = viewed)
    val scope = rememberCoroutineScope()
    // The exam picked by name, so a refresh that adds one keeps the pick; null = Rust's `opens`.
    var picked by rememberSaveable { mutableStateOf<String?>(null) }
    var expanded by rememberSaveable { mutableStateOf(listOf<String>()) }
    Column(Modifier.fillMaxSize()) {
        SemesterPicker(viewed.ifEmpty { SemesterChoice.selected.orEmpty() }, "exams") { id ->
            viewed = id.takeIf { it != SemesterChoice.selected }.orEmpty()
        }
        PageScaffold(
            page.state,
            { page.refresh("pull") },
            isEmpty = { it.groups.isEmpty() },
            empty = { EmptyView(Lucide.CalendarX, "No exam schedule yet", Modifier.testTag("exams.empty")) },
            modifier = Modifier.weight(1f),
        ) { data ->
            val now by rememberNow()
            val groups = data.groups
            val groupNames = remember(groups) { groups.map { it.name } }
            val today = istDay(now)
            val minute = istMinute(now)
            val done = remember(data, today, minute) {
                val nowMs = clockMs()
                buildSet {
                    for (g in groups) {
                        for (p in g.papers) {
                            if (examPaperDone(p, nowMs)) add(p)
                        }
                    }
                }
            }
            val start = groups.indexOfFirst { it.name == picked }.takeIf { it >= 0 } ?: data.opens.coerceIn(0, groups.lastIndex)
            val pager = rememberSyncedPager(groupNames, groups[start].name) { name ->
                picked = name
                flow("exams.filter") { id -> Log.info("ui.exams", "exam $name (swipe)", id, mapOf("exam" to name, "by" to "swipe")) }
            }
            val lists = remember(groups.size) { List(groups.size) { LazyListState() } }
            ScrollToTopOnReselect(lists[pager.currentPage.coerceIn(0, groups.lastIndex)])
            val group = groups[pager.settledPage.coerceIn(0, groups.lastIndex)]
            LaunchedEffect(data, group, expanded, done) {
                StateRegistry.report(
                    "ui.exams",
                    mapOf(
                        "exam" to group.name,
                        "exams" to groupNames,
                        "papers" to groups.sumOf { it.papers.size },
                        "shown" to group.papers.size,
                        "ahead" to group.papers.count { it !in done },
                        "undated" to group.papers.count { it.day == null },
                        "next" to group.papers.firstOrNull { it !in done }?.key,
                        "expanded" to expanded,
                    ),
                )
            }
            Column(Modifier.fillMaxSize()) {
                if (groups.size > 1) {
                    ConnectedChoice(
                        groupNames,
                        groups[pager.targetPage.coerceIn(0, groups.lastIndex)].name,
                        onSelect = { name ->
                            picked = name
                            scope.launch { pager.animateScrollToPage(groups.indexOfFirst { it.name == name }) }
                            scope.logAction("exams.filter", "ui.exams", "exam $name", mapOf("exam" to name, "by" to "tap"))
                        },
                        tag = "exams.filter",
                        position = { pager.currentPage + pager.currentPageOffsetFraction },
                        key = { it.tagKey() },
                        label = { it },
                        modifier = Modifier.padding(start = Space.sm, top = Space.xs, end = Space.sm, bottom = Space.sm),
                    )
                }
                val insights = Settings.current.calculatedInsights
                val shown = groups[pager.targetPage.coerceIn(0, groups.lastIndex)].papers.filter { it.day != null }
                if (insights && shown.isNotEmpty()) {
                    val written = shown.count { it in done }
                    Column(Modifier.padding(start = Space.lg, end = Space.lg, bottom = Space.sm).testTag("exams.progress")) {
                        Text(
                            "${shown.size - written} to go · $written written",
                            style = MaterialTheme.typography.labelLarge.nums(),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Pips(written, shown.size, Modifier.padding(top = Space.xs))
                    }
                }
                HorizontalPager(pager, Modifier.weight(1f).testTag("exams.pager"), key = { groups[it].name }) { i ->
                    val g = groups[i]
                    ExamTimeline(
                        g,
                        lists[i],
                        today,
                        minute,
                        done,
                        expanded,
                        showGaps = insights,
                        onToggle = { paper ->
                            val id = "${g.name}/${paper.key}"
                            val open = id !in expanded
                            expanded = if (open) expanded + id else expanded - id
                            scope.launch {
                                val what = if (open) "expand" else "collapse"
                                flow("exams.$what") { f -> Log.info("ui.exams", "$what ${paper.key}", f, mapOf("exam" to g.name, "paper" to paper.key)) }
                            }
                        },
                        Modifier.testTag("exams.list.${g.name.tagKey()}"),
                    )
                }
            }
        }
    }
}

internal fun String.tagKey() = lowercase().replace(' ', '-')
