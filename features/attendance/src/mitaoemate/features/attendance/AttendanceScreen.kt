package mitaoemate.features.attendance

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import com.composables.icons.lucide.CalendarMinus
import androidx.compose.ui.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import kotlinx.coroutines.launch
import mitaoemate.core.Attendance
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.core.PageActivity
import mitaoemate.core.PageId
import mitaoemate.data.Histories
import mitaoemate.data.PageState
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.observability.logAction
import mitaoemate.ui.EmptyView
import mitaoemate.ui.IconAction
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.ScrollToTopOnReselect
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.rememberSyncedPager
import mitaoemate.ui.system.IconActionKind

@Composable
fun AttendanceScreen() {
    val page = rememberPage<Attendance>(PageId.Attendance)
    val scope = rememberCoroutineScope()
    var filter by rememberSaveable { mutableStateOf(Kind.All) }
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    var skipDay by rememberSaveable { mutableStateOf(false) }
    val insights = Settings.current.calculatedInsights
    // After each fetch of the summary, histories that fell behind it are fetched again in the
    // background; the refresh spinner doesn't wait. A newer refresh cancels the last run.
    val fresh = (page.state as? PageState.Ready)?.takeIf { it.activity !is PageActivity.Refreshing }?.updatedAt
    var seen by remember { mutableStateOf<Long?>(null) }
    LaunchedEffect(fresh, insights) {
        if (fresh == null || !insights) return@LaunchedEffect
        val before = seen
        seen = fresh
        if (before == null || before == fresh) return@LaunchedEffect
        Histories.sync("attendance") { c, id -> c.mismatchedAttendanceDetails(id) }
    }
    // ERP's overall summary + per-course Absent/OD columns ride the
    // bridge seam (AttendanceSummary.kt): null until the FFI record
    // lands, so neither surface renders and no figure is derived
    // from the legacy attended/total in their place.
    val bridge = AttendanceBridgeSeam.record
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        // A summary with no course rows is still ERP data to show,
        // not the empty state; with no bridge record (today) this
        // is exactly the old courses-only reading.
        isEmpty = { it.courses.isEmpty() && bridge == null },
        // Empty replaces the content (and its demo label), so the empty
        // state carries the label itself, as FeesScreen's empty state does:
        // on the demo account "no attendance yet" is not an ERP fact.
        empty = {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
                EmptyView(Lucide.ClipboardList, "No attendance yet", Modifier.testTag("attendance.empty"))
            }
        },
    ) { data ->
        // One row per course key: a duplicated key from a drifted cache
        // crashes the list's item keys (and double-counts the filter
        // chips), so every surface below reads the deduped list.
        val courses = remember(data.courses) { data.courses.distinctBy { it.key } }
        // Read again when a history lands too: what is held but not posted yet counts from it.
        // Long sum: an Int total of arrival counts can wrap back onto a
        // previous key and leave the outlook reading the old snapshot.
        val outlook = if (insights) rememberOutlook(data to Histories.arrived.values.sumOf { it.toLong() }) else emptyMap()
        val labs = remember(courses) { courses.count { it.isLab } }
        val pages = remember(labs, courses.size) { if (labs in 1..<courses.size) Kind.entries else listOf(Kind.All) }
        val counts = remember(courses.size, labs) { mapOf(Kind.All to courses.size, Kind.Theory to courses.size - labs, Kind.Lab to labs) }
        val pager = rememberSyncedPager(pages, filter) { kind ->
            filter = kind
            flow("attendance.filter") { id -> Log.info("ui.attendance", "filter ${kind.name.lowercase()} (swipe)", id, mapOf("filter" to kind.name.lowercase(), "by" to "swipe")) }
        }
        val lists = Kind.entries.map { rememberLazyListState() }
        ScrollToTopOnReselect(lists[pages[pager.currentPage.coerceIn(0, pages.lastIndex)].ordinal])
        // Keyed by courses/pages too: a refresh that changes the counts (or
        // shrinks the pages under the same settled index) must re-report,
        // not leave the registry describing the previous snapshot.
        LaunchedEffect(pager.settledPage, courses, pages) {
            val kind = pages.getOrNull(pager.settledPage) ?: return@LaunchedEffect
            StateRegistry.report("ui.attendance", mapOf("filter" to kind.name.lowercase(), "shown" to courses.of(kind).size, "debarred" to courses.count { it.debarred }))
        }
        val canSkipDay = remember(insights, outlook) { insights && outlook.values.any { it.days.isNotEmpty() } }
        LaunchedEffect(insights) {
            if (!insights && skipDay) skipDay = false
        }
        // An open course a refresh removed must not linger in saved
        // state: the sheet would reopen by itself if the key returns.
        LaunchedEffect(courses) {
            if (open != null && courses.none { it.key == open }) open = null
        }
        Column(Modifier.fillMaxSize()) {
            DemoDataLabel(Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs))
            if (pages.size > 1 || canSkipDay) Row(
                Modifier.padding(start = Space.sm, top = Space.xs, end = Space.sm, bottom = Space.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                if (pages.size > 1) KindFilter(
                    // Clamped like the reselect list below: pages can shrink
                    // (last lab course gone) before the pager settles.
                    pages[pager.targetPage.coerceIn(pages.indices)],
                    counts,
                    onSelect = { kind ->
                        filter = kind
                        scope.launch { pager.animateScrollToPage(pages.indexOf(kind)) }
                        scope.launch {
                            flow("attendance.filter") { id ->
                                Log.info("ui.attendance", "filter ${kind.name.lowercase()}", id, mapOf("filter" to kind.name.lowercase(), "by" to "tap"))
                            }
                        }
                    },
                    { pager.currentPage + pager.currentPageOffsetFraction },
                    Modifier.weight(1f),
                ) else Spacer(Modifier.weight(1f))
                if (canSkipDay) {
                    IconAction(
                        Lucide.CalendarMinus,
                        {
                            skipDay = true
                            scope.logAction("attendance.skip_day.open", "ui.attendance", "open skip days")
                        },
                        "Skip days",
                        Modifier.padding(start = Space.sm).testTag("attendance.skip_day.open"),
                        kind = IconActionKind.Tonal,
                    )
                }
            }
            // ERP's summary boxes sit above the table, overall across
            // every course: above the pager, not inside a Theory/Lab
            // page, so filtering never re-reads them as a subtotal.
            bridge?.let { record ->
                OverallSummaryCard(
                    record.summary,
                    Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.sm),
                )
            }
            // getOrNull: pages can shrink (last lab course gone) while the
            // pager still holds the old page index; a stale index must
            // render nothing for a frame, not crash.
            HorizontalPager(pager, Modifier.weight(1f).testTag("attendance.pager"), key = { pages.getOrNull(it)?.name ?: "gone.$it" }) { i ->
                pages.getOrNull(i)?.let { kind ->
                    CourseList(courses.of(kind), lists[kind.ordinal], outlook, bridge, { open = it }, Modifier.testTag("attendance.list.${kind.name.lowercase()}"))
                }
            }
        }
        if (insights && skipDay) SkipDaySheet(courses, outlook) { skipDay = false }
        courses.firstOrNull { it.key == open }?.let { course ->
            CourseSheet(course.key, course.displayName) {
                open = null
                scope.logAction("attendance.detail.close", "ui.attendance", "close ${course.key}", mapOf("course" to course.key))
            }
        }
    }
}

private fun List<AttendanceCourse>.of(kind: Kind) = when (kind) {
    Kind.All -> this
    Kind.Theory -> filter { !it.isLab }
    Kind.Lab -> filter { it.isLab }
}

@Composable
private fun CourseList(
    courses: List<AttendanceCourse>,
    state: LazyListState,
    outlook: Map<String, AttendancePlan>,
    bridge: AttendanceBridgeRecord?,
    onOpen: (String) -> Unit,
    modifier: Modifier,
) {
    val scope = rememberCoroutineScope()
    val insights = Settings.current.calculatedInsights
    val showSkip = Settings.current.effectiveSkipAdvice()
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
            CourseCard(
                course,
                if (insights) outlook[course.key] else null,
                insights,
                showSkip,
                // Absent/OD columns only from a matched bridge row;
                // unmatched or no record yet means no columns, never
                // a derived absent or a zero OD.
                absentOd = absentOdFor(course.code, course.isLab, bridge),
                onClick = {
                    onOpen(course.key)
                    scope.launch {
                        flow("attendance.open_course") { id ->
                            Log.info(
                                "ui.attendance",
                                "open ${course.key}",
                                id,
                                mapOf("course" to course.key, "standing" to course.standing.name, "total" to "${course.total}"),
                            )
                        }
                    }
                },
                Modifier.animateItem(placementSpec = null),
            )
        }
        if (!insights) item("insights.hint") { InsightsHint(Modifier.animateItem(placementSpec = null)) }
        item("updated") { UpdatedFooter() }
    }
}
