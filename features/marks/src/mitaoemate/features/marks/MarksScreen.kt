package mitaoemate.features.marks

import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.LayoutGrid
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.Marks
import mitaoemate.core.MarksCourse
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.username
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.rememberSyncedPager
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.SemesterPicker

private enum class Kind { All, Theory, Lab }

private fun List<MarksCourse>.of(kind: Kind) = when (kind) {
    Kind.All -> this
    Kind.Theory -> filter { !it.isLab }
    Kind.Lab -> filter { it.isLab }
}

@Composable
fun MarksScreen() {
    var viewed by remember(SemesterChoice.selected) { mutableStateOf("") }
    val page = rememberPage<Marks>(PageId.Marks, item = viewed)
    val scope = rememberCoroutineScope()
    // Saveable state is keyed to the account (the saveable-state holder
    // outlives sign-out, so unkeyed state would restore the previous
    // account's filter/expanded course keys under the next sign-in, as
    // GradesScreen already guards), and expansion also to the semester
    // being viewed: a same-keyed course in another semester must not
    // arrive pre-expanded (as ExamsScreen already guards).
    val account = AppStore.view.account.username
    val semester = viewed.ifEmpty { SemesterChoice.selected.orEmpty() }
    var filter by rememberSaveable(account) { mutableStateOf(Kind.All) }
    var expanded by rememberSaveable(account, semester) { mutableStateOf(listOf<String>()) }
    Column(Modifier.fillMaxSize()) {
        DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
        SemesterPicker(semester, "marks") { id ->
            viewed = id.takeIf { it != SemesterChoice.selected }.orEmpty()
        }
        PageScaffold(
            page.state,
            { page.refresh("pull") },
            isEmpty = { it.courses.isEmpty() },
            empty = { EmptyView(Lucide.ClipboardList, "No marks yet", Modifier.testTag("marks.empty")) },
            modifier = Modifier.weight(1f),
        ) { data ->
            val labs = data.courses.count { it.isLab }
            val pages = if (labs in 1..<data.courses.size) Kind.entries else listOf(Kind.All)
            // A saved Theory/Lab filter outlives a semester (or refresh)
            // with only one kind: the pager then shows All while the
            // filter/report still claim the stale kind. Fall back to All.
            LaunchedEffect(pages) {
                if (filter !in pages) filter = Kind.All
            }
            val pager = rememberSyncedPager(pages, filter) { kind ->
                filter = kind
                flow("marks.filter") { id -> Log.info("ui.marks", "filter ${kind.name.lowercase()} (swipe)", id, mapOf("filter" to kind.name.lowercase(), "by" to "swipe")) }
            }
            val lists = Kind.entries.map { rememberLazyListState() }
            ScrollToTopOnReselect(lists[pages[pager.currentPage.coerceIn(0, pages.lastIndex)].ordinal])
            LaunchedEffect(data, filter, expanded) {
                StateRegistry.report(
                    "ui.marks",
                    mapOf(
                        "filter" to filter.name.lowercase(),
                        "shown" to data.courses.of(filter).size,
                        "courses" to data.courses.size,
                        "assessments" to data.courses.sumOf { it.assessments.size },
                        "assessed" to data.courses.count { it.totals.posted > 0 || it.totals.absent > 0 },
                        "expanded" to expanded,
                    ),
                )
            }
            Column(Modifier.fillMaxSize()) {
                if (pages.size > 1) {
                    val counts = mapOf(Kind.All to data.courses.size, Kind.Theory to data.courses.size - labs, Kind.Lab to labs)
                    ConnectedChoice(
                        Kind.entries,
                        pages[pager.targetPage.coerceIn(0, pages.lastIndex)],
                        onSelect = { kind ->
                            filter = kind
                            scope.launch { pager.animateScrollToPage(pages.indexOf(kind)) }
                            scope.launch {
                                flow("marks.filter") { id -> Log.info("ui.marks", "filter ${kind.name.lowercase()}", id, mapOf("filter" to kind.name.lowercase(), "by" to "tap")) }
                            }
                        },
                        tag = "marks.filter",
                        position = { pager.currentPage + pager.currentPageOffsetFraction },
                        key = { it.name.lowercase() },
                        label = { "${it.name} ${counts[it] ?: 0}" },
                        icon = { when (it) { Kind.All -> Lucide.LayoutGrid; Kind.Theory -> Lucide.BookOpen; Kind.Lab -> Lucide.FlaskConical } },
                        labelOnSelected = true,
                        modifier = Modifier.padding(start = Space.sm, top = Space.xs, end = Space.sm, bottom = Space.sm),
                    )
                }
                HorizontalPager(pager, Modifier.weight(1f).testTag("marks.pager"), key = { pages[it].name }) { i ->
                    CourseList(
                        data.courses.of(pages[i]),
                        lists[pages[i].ordinal],
                        expanded,
                        onToggle = { course ->
                            val open = course.key !in expanded
                            expanded = if (open) expanded + course.key else expanded - course.key
                            scope.launch {
                                val what = if (open) "expand" else "collapse"
                                flow("marks.$what") { id ->
                                    Log.info("ui.marks", "$what ${course.key}", id, mapOf("course" to course.key, "assessments" to "${course.assessments.size}", "band" to course.displayBand.name))
                                }
                            }
                        },
                        Modifier.testTag("marks.list.${pages[i].name.lowercase()}"),
                    )
                }
            }
        }
    }
}

@Composable
private fun CourseList(courses: List<MarksCourse>, state: LazyListState, expanded: List<String>, onToggle: (MarksCourse) -> Unit, modifier: Modifier) {
    LazyColumn(
        modifier.fillMaxSize(),
        state,
        contentPadding = PaddingValues(
            start = Space.sm,
            top = Space.xs,
            end = Space.sm,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
        verticalArrangement = Arrangement.spacedBy(Space.md),
    ) {
        items(courses, key = { it.key }) { course ->
            MarksCard(course, course.key in expanded, onToggle = { onToggle(course) }, Modifier.animateItem())
        }
        if (!Settings.current.calculatedInsights) item("insights.hint") { InsightsHint(Modifier.animateItem()) }
        item("updated") { UpdatedFooter() }
    }
}
