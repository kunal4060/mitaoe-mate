package mitaoemate.features.grades

import mitaoemate.ui.rememberHaptics
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.FileX
import com.composables.icons.lucide.Lucide
import mitaoemate.core.GradeCount
import mitaoemate.core.GradeHistory
import mitaoemate.data.PageHandle
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.EmptyView
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.SectionHeader
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.nums

@Composable
internal fun HistoryView(
    page: PageHandle<GradeHistory>,
    filter: String?,
    onFilter: (String?) -> Unit,
    expanded: List<String>,
    onToggle: (String) -> Unit,
    list: LazyListState,
) {
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { false },
        empty = {},
    ) { history ->
        // Normalised compare, like GradeBadge/gradeTone and the cutoff
        // highlight: filters are trimmed/uppercased in Rust, so a cached
        // course grade "a " must still match the "A" chip instead of
        // filtering to a false "No A courses". Blank/"-" is no filter.
        // Bounded like every other grade label (take(16) in the semester
        // summary): a drift-length grade otherwise became a megabyte
        // filter chip. Courses, chips and the restored filter all compare
        // through this, so the cap cannot split a real match.
        fun normGrade(raw: String) = raw.trim().uppercase().take(16)
        val activeFilter = filter?.let { normGrade(it) }?.takeIf { it.isNotEmpty() && it != "-" }
        // Chip counts count the courses below, not the reported filter
        // totals: a drifted count read "A 5" over three listed A courses
        // (the header and the PDF already count listed courses), and a
        // zero/negative or blank/"-" entry is drift, not a chip. Filter
        // order is kept; a grade the filter list lost still gets its chip.
        val actualCounts = history.sessions.flatMap { it.courses }
            .map { normGrade(it.grade) }
            .filter { it.isNotEmpty() && it != "-" }
            .groupingBy { it }.eachCount()
        val filterOrder = (history.filters.map { normGrade(it.grade) } + actualCounts.keys)
            .filter { it.isNotEmpty() && it != "-" }.distinct()
        val visibleFilters = filterOrder.mapNotNull { grade -> actualCounts[grade]?.let { GradeCount(grade, it) } }
        // A filter restored from before a refresh may name a grade the
        // history no longer has: its chip is gone, so nothing looks selected
        // and every course is hidden. Clear it back to All.
        LaunchedEffect(filter, visibleFilters) {
            if (filter != null && visibleFilters.none { it.grade == activeFilter }) onFilter(null)
        }
        val insights = Settings.current.calculatedInsights
        val sessions = history.sessions.mapNotNull { session ->
            val courses = if (activeFilter == null) session.courses else session.courses.filter { normGrade(it.grade) == activeFilter }
            if (courses.isEmpty()) null else session to courses
        }
        // Count the courses actually listed, not the reported total: a
        // drifted courseCount (0, negative, or stale) hid the header and
        // filter chips while courses were on screen, or printed
        // "3 of -5" beside them (the PDF already counts this way).
        val totalCourses = history.sessions.sumOf { it.courses.size }
        // Occurrence-prefixed list keys: a repeated month/course key/
        // filter grade (or one colliding with a reserved item key like
        // "cgpa") crashes LazyColumn on duplicate keys. The expanded
        // state still uses course.key, so exact duplicates expand
        // together — visible, not a crash.
        val sessionKeys = occurrenceKeys(sessions.map { it.first.month }, "session")
        // Course keys are occurrence-counted across ALL sessions, not per
        // session: the same key in two sessions otherwise produced the
        // same Lazy key twice in one LazyColumn and crashed it.
        val allCourseKeys = occurrenceKeys(sessions.flatMap { it.second }.map { it.key }, "course")
        var courseKeyAt = 0
        val courseKeys = sessions.map { (_, courses) -> List(courses.size) { allCourseKeys[courseKeyAt++] } }
        val filterKeys = occurrenceKeys(visibleFilters.map { it.grade }, "filter")
        LazyColumn(
            Modifier.fillMaxSize().testTag("grades.list.history"),
            list,
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            item("cgpa") { CgpaCard(history, insights) }
            if (!insights) item("insights.hint") { InsightsHint(Modifier.padding(vertical = Space.sm)) }
            if (totalCourses > 0) {
                item("courses") {
                    SectionHeader("Courses", trailing = { Text("${sessions.sumOf { it.second.size }} of $totalCourses") })
                }
                item("filters") {
                    val haptics = rememberHaptics()
                    LazyRow(Modifier.testTag("grades.filter"), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                        item("filter.all") {
                            ChoiceChip(
                                selected = activeFilter == null,
                                onClick = { haptics.tick(); onFilter(null) },
                                label = "All",
                                modifier = Modifier.testTag("grades.filter.all"),
                            )
                        }
                        itemsIndexed(visibleFilters, key = { i, _ -> filterKeys[i] }) { _, count ->
                            ChoiceChip(
                                selected = activeFilter == count.grade,
                                onClick = { haptics.tick(); onFilter(if (activeFilter == count.grade) null else count.grade) },
                                label = "${count.grade}  ${count.count}",
                                modifier = Modifier.testTag("grades.filter.${count.grade}"),
                            )
                        }
                    }
                }
            }
            if (sessions.isEmpty()) {
                item("none") {
                    // Filtered-to-nothing is not an empty history.
                    val title = if (activeFilter == null) "No courses yet" else "No $activeFilter courses"
                    EmptyView(Lucide.FileX, title, Modifier.testTag("grades.history.empty"))
                }
            }
            sessions.forEachIndexed { si, (session, courses) ->
                item(sessionKeys[si]) {
                    // Non-finite/out-of-scale GPA is drift, not a chip
                    // reading "GPA NaN" or "GPA 100.00".
                    // Bounded: SectionHeader does not ellipsise, so a
                    // drift-length label wrapped the whole list header.
                    SectionHeader(session.label.trim().take(64).ifBlank { "Other" }, Modifier.animateItem(), trailing = if (insights) session.gpa?.takeIf { it.isFinite() && it in 0.0..10.0 }?.let { gpa ->
                        {
                            Text(
                                "GPA ${gpa.fixed2()}",
                                Modifier.background(MaterialTheme.colorScheme.surfaceContainerHigh, RoundedCornerShape(AppTheme.shapes.cornerRadius(11.dp))).padding(horizontal = 10.dp, vertical = 3.dp),
                                style = MaterialTheme.typography.labelMediumEmphasized.nums(),
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    } else null)
                }
                itemsIndexed(courses, key = { i, _ -> courseKeys[si][i] }) { i, course ->
                    HistoryCourseCard(course, course.key in expanded, { onToggle(course.key) }, Modifier.animateItem(), segment(i, courses.size))
                }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}

/** Unique Lazy keys from possibly-repeated [bases], namespaced by [prefix]. */
private fun occurrenceKeys(bases: List<String>, prefix: String): List<String> {
    val seen = mutableMapOf<String, Int>()
    return bases.map { base ->
        val occurrence = seen.getOrElse(base) { 0 }
        seen[base] = occurrence + 1
        // Length prefix too: "$prefix.$base#$occurrence" could collide
        // with a real base that itself ends in "#1".
        "$prefix:$occurrence:${base.length}:$base"
    }
}
