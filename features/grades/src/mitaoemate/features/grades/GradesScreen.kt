package mitaoemate.features.grades

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Calculator
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.History
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.GradeHistory
import mitaoemate.core.Grades
import mitaoemate.core.PageId
import mitaoemate.core.Semester
import mitaoemate.data.AppStore
import mitaoemate.data.username
import mitaoemate.data.PageState
import mitaoemate.data.SemesterChoice
import mitaoemate.ui.SemesterPicker
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.rememberSyncedPager

private enum class View { Semester, History, Planner }

/**
 * Default semester for Grades View: the second-to-last semester chronologically (index 1 in
 * ERP's newest-first list), falling back to the only semester when there is just one.
 */
internal fun defaultGradesSemester(semesters: List<Semester>, selected: String?): String =
    (semesters.getOrNull(1) ?: semesters.firstOrNull())?.id ?: selected.orEmpty()

@Composable
fun GradesScreen() {
    val history = rememberPage<GradeHistory>(PageId.GradeHistory)
    val scope = rememberCoroutineScope()
    val semesters = SemesterChoice.semesters?.items.orEmpty()
    val defaultSemester = defaultGradesSemester(semesters, SemesterChoice.selected)
    // Saveable state is keyed to the account: the saveable-state holder
    // outlives sign-out in the activity registry, so unkeyed state
    // (viewed semester, expanded courses, the typed plan) would
    // restore under the next account signed in on this device.
    val account = AppStore.view.account.username
    var view by rememberSaveable(account) { mutableStateOf(View.Semester) }
    // Saveable like view/expanded/filter below, so rotation or process death
    // keeps the semester being viewed; keyed on the global selection so a
    // change there still resets to the default.
    var viewed by rememberSaveable(account, SemesterChoice.selected) { mutableStateOf("") }
    // A restored pick can name a semester the current list no longer has
    // (account switch, ERP drift): SemesterPicker hides itself for an
    // unknown id and the page would fetch the stale semester, so fall
    // back to the default once the list is known. While the list is
    // still loading the pick is kept, so it applies when the list lands.
    val activeSemester = viewed.takeIf { it.isNotEmpty() && (semesters.isEmpty() || semesters.any { s -> s.id == it }) }
        ?: defaultSemester
    var expanded by rememberSaveable(account) { mutableStateOf(listOf<String>()) }
    var historyOpen by rememberSaveable(account) { mutableStateOf(listOf<String>()) }
    var filter by rememberSaveable(account) { mutableStateOf<String?>(null) }
    // Keyed on the account like the saveable state above: this screen can
    // stay composed across sign-out/sign-in, and unkeyed details would
    // show the previous account's breakdowns (same semester/course ids)
    // to the next account, with `shown` naming its semester meanwhile.
    var shown by remember(account) { mutableStateOf<Grades?>(null) }
    val details = remember(account) { Details() }
    // Saveable like view/expanded/filter: a plan typed before process
    // death (backgrounded app killed) must not silently reset.
    val planner = rememberSaveable(account, saver = Planner.saver) { Planner() }
    val insights = Settings.current.calculatedInsights
    val views = remember(insights) { if (insights) View.entries else listOf(View.Semester, View.History) }
    val activeView = if (view in views) view else View.Semester
    LaunchedEffect(views, view) {
        if (view !in views) view = View.Semester
    }
    val pager = rememberSyncedPager(views, activeView) { to ->
        view = to
        flow("grades.view") { id -> Log.info("ui.grades", "view ${to.name.lowercase()} (swipe)", id, mapOf("view" to to.name.lowercase(), "by" to "swipe")) }
    }
    val lists = View.entries.map { rememberLazyListState() }
    ScrollToTopOnReselect(lists[views[pager.currentPage.coerceIn(0, views.lastIndex)].ordinal])
    val historyData = (history.state as? PageState.Ready)?.data
    LaunchedEffect(activeView, activeSemester, shown, expanded, filter, historyData, planner.rows.size, details.loaded.keys.toList()) {
        StateRegistry.report(
            "ui.grades",
            mapOf(
                "view" to activeView.name.lowercase(),
                "semester" to shown?.semesterId,
                "viewed" to activeSemester,
                "courses" to shown?.courses?.size,
                "expanded" to expanded,
                "details" to details.loaded.keys.toList(),
                "historyCourses" to historyData?.courseCount,
                "sessions" to historyData?.sessions?.size,
                "filter" to filter,
                "planRows" to planner.rows.size,
            ),
        )
    }
    Column(Modifier.fillMaxSize()) {
        DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
        // Only the Semester view is per semester, so a pick shows it.
        SemesterPicker(activeSemester.ifEmpty { shown?.semesterId.orEmpty() }, "grades") { id ->
            viewed = id
            view = View.Semester
            scope.launch { pager.animateScrollToPage(views.indexOf(View.Semester)) }
        }
        ConnectedChoice(
            views,
            views[pager.targetPage.coerceIn(0, views.lastIndex)],
            onSelect = { to ->
                view = to
                scope.launch { pager.animateScrollToPage(views.indexOf(to)) }
                scope.logAction("grades.view", "ui.grades", "view ${to.name.lowercase()}", mapOf("view" to to.name.lowercase(), "by" to "tap"))
            },
            tag = "grades.view",
            position = { pager.currentPage + pager.currentPageOffsetFraction },
            key = { it.name.lowercase() },
            label = { it.name },
            icon = {
                when (it) {
                    View.Semester -> Lucide.GraduationCap
                    View.History -> Lucide.History.autoMirrored()
                    View.Planner -> Lucide.Calculator
                }
            },
            modifier = Modifier.padding(start = Space.sm, top = Space.xs, end = Space.sm, bottom = Space.xs),
            labelOnSelected = true,
        )
        HorizontalPager(pager, Modifier.weight(1f).testTag("grades.pager"), key = { views[it].name }) { i ->
            val current = views[i]
            when (current) {
                View.Semester -> SemesterView(
                    activeSemester,
                    history = historyData,
                    details = details,
                    expanded = expanded,
                    onToggle = { key ->
                        val open = key !in expanded
                        expanded = if (open) expanded + key else expanded.filterNot { it == key }
                        scope.launch {
                            val what = if (open) "expand" else "collapse"
                            flow("grades.$what") { id -> Log.info("ui.grades", "$what $key", id, mapOf("course" to key)) }
                        }
                    },
                    list = lists[current.ordinal],
                    shown = { shown = it },
                )
                View.History -> HistoryView(
                    history,
                    filter,
                    onFilter = { to ->
                        filter = to
                        scope.logAction("grades.filter", "ui.grades", "filter ${to ?: "all"}", mapOf("filter" to (to ?: "all")))
                    },
                    expanded = historyOpen,
                    onToggle = { key ->
                        val open = key !in historyOpen
                        historyOpen = if (open) historyOpen + key else historyOpen.filterNot { it == key }
                        scope.launch {
                            val what = if (open) "expand" else "collapse"
                            flow("grades.history.$what") { id -> Log.info("ui.grades", "history $what $key", id, mapOf("course" to key)) }
                        }
                    },
                    list = lists[current.ordinal],
                )
                View.Planner -> PlannerView(planner, historyData, lists[current.ordinal])
            }
        }
    }
}
