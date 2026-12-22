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
import mitaoemate.data.AppStore
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.data.demo
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.data.rememberPage
import mitaoemate.data.username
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
    // Keyed by viewed semester: a pick/expansion from another semester must not
    // silently apply to a same-named group/paper in this one.
    // Selected too: viewed is "" for the default semester, so a default
    // change alone must not carry a same-named pick into the new semester.
    val account = AppStore.view.account
    // Account in the keys too: a pick/expansion must not carry into
    // another account's same-named group/paper.
    var picked by rememberSaveable(viewed, SemesterChoice.selected, account.username) { mutableStateOf<String?>(null) }
    var expanded by rememberSaveable(viewed, SemesterChoice.selected, account.username) { mutableStateOf(listOf<String>()) }
    Column(Modifier.fillMaxSize()) {
        DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
        // Improvement Exam Registration write seam: demo disabled
        // unconditionally, and no FFI gateway is wired yet, so the
        // entry renders disabled (ImprovementExamSeam.kt). Identity
        // as well as standing, as DemoDataLabel judges it: during
        // sign-in the account can name the demo user before its
        // standing flips to Demo, and standing alone would enable
        // the entry for the demo account once a gateway is wired.
        ImprovementExamEntry(
            demo = account.demo || account.username.equals("DEMO2026", ignoreCase = true),
            gateway = null,
            onOpen = {},
        )
        SemesterPicker(viewed.ifEmpty { SemesterChoice.selected.orEmpty() }, "exams") { id ->
            viewed = id.takeIf { it != SemesterChoice.selected }.orEmpty()
        }
        PageScaffold(
            page.state,
            { page.refresh("pull") },
            isEmpty = { data -> data.groups.all { it.papers.isEmpty() } },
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
            // Keyed by semester/account as well as size: same-sized
            // groups in another semester (or account) must not inherit
            // this one's scroll offsets and open mid-list.
            val lists = remember(viewed, SemesterChoice.selected, account.username, groups.size) {
                List(groups.size) { LazyListState() }
            }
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
                        "next" to group.papers.filter { it.day != null && it !in done }
                            .minWithOrNull(compareBy({ it.day }, { it.start ?: Int.MAX_VALUE }))?.key,
                        "expanded" to expanded,
                    ),
                )
            }
            Column(Modifier.fillMaxSize()) {
                // Duplicate group names (bad parse) would collide ConnectedChoice keys and
                // make selection ambiguous; swipe still reaches every group.
                // tagKeys too: "CAT 1" / "CAT-1" / "cat 1" are distinct
                // names with one tagKey, which would collide the choice
                // keys and test tags just like duplicate names would.
                if (groups.size > 1 && groupNames.distinct().size == groupNames.size &&
                    groupNames.map { it.tagKey() }.distinct().size == groupNames.size
                ) {
                    ConnectedChoice(
                        groupNames,
                        groups[pager.targetPage.coerceIn(0, groups.lastIndex)].name,
                        onSelect = { name ->
                            picked = name
                            // Guard -1: a refresh between composition and tap
                            // could remove the group; animateScrollToPage(-1) throws.
                            val index = groups.indexOfFirst { it.name == name }
                            if (index >= 0) scope.launch { pager.animateScrollToPage(index) }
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
                // Undated papers are still to go (done() is false without
                // a day): filtering them out claimed "0 to go" beside a
                // "Date not announced" section.
                val shown = groups[pager.targetPage.coerceIn(0, groups.lastIndex)].papers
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
                HorizontalPager(
                    pager,
                    Modifier.weight(1f).testTag("exams.pager"),
                    // getOrNull: a refresh that shrank the groups must not
                    // crash on a stale page index (calendar's pager guards
                    // this the same way).
                    key = { "$it.${groups.getOrNull(it)?.name}" },
                ) { i ->
                    val g = groups.getOrNull(i) ?: return@HorizontalPager
                    ExamTimeline(
                        g,
                        lists[i],
                        today,
                        minute,
                        done,
                        expanded,
                        showGaps = insights,
                        onToggle = { paper, occurrence ->
                            // Occurrence included: duplicated rows sharing a
                            // key (regular + backlog) must not expand together.
                            val id = "${g.name}/$occurrence/${paper.key}"
                            val open = id !in expanded
                            expanded = if (open) expanded + id else expanded - id
                            scope.launch {
                                val what = if (open) "expand" else "collapse"
                                flow("exams.$what") { f -> Log.info("ui.exams", "$what ${paper.key}", f, mapOf("exam" to g.name, "paper" to paper.key)) }
                            }
                        },
                        // Index included: distinct names can share a
                        // tagKey ("CAT 1" / "CAT-1") and adjacent pager
                        // pages compose together, so the tag alone
                        // would be ambiguous.
                        Modifier.testTag("exams.list.$i.${g.name.tagKey()}"),
                    )
                }
            }
        }
    }
}

/**
 * Test-tag segment for a served group name: any whitespace run
 * (spaces, tabs, newlines a parser can leave in a heading) becomes
 * one hyphen and the ends are trimmed, so " CAT\t1 " and "CAT 1"
 * tag alike instead of carrying raw whitespace into the tag.
 */
internal fun String.tagKey() = lowercase().trim().replace(Regex("\\s+"), "-")
