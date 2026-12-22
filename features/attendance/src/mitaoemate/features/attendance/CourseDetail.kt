package mitaoemate.features.attendance

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.ui.text.style.*
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Calculator
import com.composables.icons.lucide.List
import com.composables.icons.lucide.RefreshCw
import mitaoemate.core.PageActivity
import mitaoemate.core.PageId
import mitaoemate.data.Histories
import mitaoemate.data.PageState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.*
import androidx.compose.ui.layout.layout
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.background
import kotlin.math.roundToInt
import kotlinx.coroutines.launch
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendanceDetail
import mitaoemate.core.attendanceThreshold
import mitaoemate.data.Settings
import mitaoemate.data.rememberPage
import mitaoemate.observability.Log
import mitaoemate.observability.StateRegistry
import mitaoemate.observability.flow
import mitaoemate.ui.InsightsHint
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.IconAction
import mitaoemate.ui.KindChip
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.connected
import mitaoemate.ui.nums
import mitaoemate.ui.rememberSyncedPager
import mitaoemate.ui.labelSmallSemiBold
import mitaoemate.ui.system.IconActionKind

private enum class DetailTab(val label: String) { Overview("Overview"), Calculator("Calculator") }

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CourseDetail(key: String, title: String? = null) {
    val page = rememberPage<AttendanceDetail>(PageId.AttendanceDetail, item = key)
    val scope = rememberCoroutineScope()
    var tab by rememberSaveable(key) { mutableStateOf(DetailTab.Overview) }
    DisposableEffect(key) { onDispose { StateRegistry.remove("ui.attendance.detail") } }
    // A history fetched in the background while this is open: re-read the saved copy without
    // making another request.
    val arrived = Histories.arrived[key]
    // Keyed by course: switching courses in the same composition must not
    // compare the new course's arrival count against the old one's (a
    // spurious reload, or a missed one when the counts happen to match).
    var shownArrival by remember(key) { mutableStateOf(arrived) }
    LaunchedEffect(key, arrived) {
        if (arrived != shownArrival) {
            shownArrival = arrived
            page.reloadCache()
        }
    }
    val state = page.state
    val ready = state as? PageState.Ready
    val busy = state is PageState.Loading || ready?.activity is PageActivity.Refreshing
    // The title, and beside it the refresh (a pull would drag the sheet). A blank title
    // (name and code both missing upstream) renders no empty heading row.
    val heading = title?.trim()?.takeIf { it.isNotEmpty() }
    if (heading != null) Row(Modifier.fillMaxWidth().padding(start = Space.xl, end = Space.sm, bottom = Space.xs), verticalAlignment = Alignment.CenterVertically) {
        Text(
            heading,
            Modifier.weight(1f),
            style = MaterialTheme.typography.titleMediumEmphasized,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        IconAction(
            onPress = if (!busy) ({ scope.launch { page.refresh("button") } }) else null,
            label = "Refresh",
            modifier = Modifier.testTag("attendance.detail.refresh"),
            kind = IconActionKind.Plain,
        ) {
            if (busy) LoadingIndicator(Modifier.size(24.dp)) else Icon(Lucide.RefreshCw, null, Modifier.size(20.dp))
        }
    }
    PageScaffold(state, { page.refresh(if (title != null) "retry" else "pull") }, isEmpty = { false }, empty = {}, pullToRefresh = title == null) { detail ->
        val course = detail.course
        val insights = Settings.current.calculatedInsights
        // Reset in an effect, not during composition; the report below reads
        // the effective tab so it never claims Calculator while Overview shows.
        LaunchedEffect(insights) {
            if (!insights && tab != DetailTab.Overview) tab = DetailTab.Overview
        }
        val effectiveTab = if (insights) tab else DetailTab.Overview
        LaunchedEffect(detail, effectiveTab, insights) {
            StateRegistry.report(
                "ui.attendance.detail",
                mapOf(
                    "course" to course.key,
                    "tab" to effectiveTab.name.lowercase(),
                    "standing" to course.standing.name,
                    "classes" to detail.classes.size,
                    "notPosted" to detail.classes.count { it.status == null },
                    "plans" to if (insights) detail.plans.size else 0,
                ),
            )
        }
        // Per-course composition: switching courses in the same
        // composition must not carry the old course's scroll position,
        // calendar month or pager state into the new course (the tab and
        // calculator state above are already keyed by course).
        key(course.key) {
            Column(Modifier.fillMaxSize().testTag("attendance.detail")) {
                if (!insights) {
                    Overview(detail, insights = false)
                } else {
                    val pager = rememberSyncedPager(DetailTab.entries, tab) { landed ->
                        tab = landed
                        flow("attendance.detail.tab") { id -> Log.info("ui.attendance", "tab ${landed.name.lowercase()} (swipe)", id, mapOf("tab" to landed.name.lowercase(), "by" to "swipe", "course" to course.key)) }
                    }
                    ConnectedChoice(
                        DetailTab.entries,
                        DetailTab.entries[pager.targetPage],
                        { t ->
                            tab = t
                            scope.launch { pager.animateScrollToPage(t.ordinal) }
                            scope.launch {
                                flow("attendance.detail.tab") { id -> Log.info("ui.attendance", "tab ${t.name.lowercase()}", id, mapOf("tab" to t.name.lowercase(), "by" to "tap", "course" to course.key)) }
                            }
                        },
                        tag = "attendance.detail.tab",
                        position = { pager.currentPage + pager.currentPageOffsetFraction },
                        key = { it.name.lowercase() },
                        label = { it.label },
                        icon = { if (it == DetailTab.Overview) Lucide.List else Lucide.Calculator },
                        modifier = Modifier.padding(horizontal = Space.lg, vertical = Space.xs),
                    )
                    HorizontalPager(pager, Modifier.weight(1f), key = { DetailTab.entries[it].name }) { i ->
                        when (DetailTab.entries[i]) {
                            DetailTab.Overview -> Overview(detail, insights = true)
                            DetailTab.Calculator -> Calculator(course, detail.plans)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Overview(detail: AttendanceDetail, insights: Boolean) {
    val course = detail.course
    LazyColumn(
        Modifier.fillMaxSize().testTag("attendance.detail.overview"),
        contentPadding = PaddingValues(
            start = Space.lg,
            top = Space.lg,
            end = Space.lg,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl,
        ),
        verticalArrangement = Arrangement.spacedBy(Space.lg),
    ) {
        item("demo_label") { DemoDataLabel() }
        item("hero") { Hero(course, insights, over = detail.plans.any { it.semesterOver }) }
        if (!insights) item("insights.hint") { InsightsHint() }
        if (insights && detail.classes.any { it.status != null }) item("insights") { Insights(detail) }
        if (detail.classes.isNotEmpty()) item("calendar") { ClassCalendar(detail.classes, showTally = insights) }
        classHistory(detail.classes, showCounts = insights)
        item("updated") { UpdatedFooter() }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hero(course: AttendanceCourse, insights: Boolean, over: Boolean) {
    val standing = course.standing
    val tone = when {
        insights -> standing.tone()
        course.debarred -> AppTheme.tones.danger
        course.total <= 0 -> Standing.NoClasses.tone()
        else -> AppTheme.tones.accentTone
    }
    val ink = tone.onSubtle
    val card = AppTheme.colors.card
    // The hero figure is the ERP-printed percent in both modes, at
    // ERP precision; the computed figure stays in the calculator.
    val percentLabel = course.percentLabel
    // The "%" suffix follows the label: a non-finite percent labels as "–"
    // and must not render "–%".
    val hasPercent = percentLabel != "–"
    // No printed figure: an empty bar under the "–", as on the card.
    val barPercent = course.reportedPercent ?: 0.0
    Column(
        Modifier.fillMaxWidth().background(tone.subtle, AppTheme.shapes.dialog).padding(start = 6.dp, end = 6.dp, top = 18.dp, bottom = Space.md)
            .testTag("attendance.detail.hero"),
    ) {
        Column(Modifier.padding(horizontal = Space.md)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    // Code-only ERP: the code is the identity. If the code is blank too,
                    // displayName still gives a non-empty label, so this line never blanks.
                    listOf(course.code.trim().ifEmpty { course.displayName }, course.faculty.trim())
                        .filter { it.isNotEmpty() }.joinToString(" · "),
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.labelLarge,
                    fontWeight = FontWeight.SemiBold,
                    color = ink.copy(alpha = 0.85f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.width(Space.sm))
                KindChip(course.isLab, fill = card)
            }
            Row(Modifier.padding(top = 6.dp), verticalAlignment = Alignment.Bottom) {
                Text(
                    buildAnnotatedString {
                        append(percentLabel.removeSuffix("%"))
                        if (hasPercent) withStyle(SpanStyle(fontSize = 36.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.7).sp)) { append("%") }
                    },
                    // ERP-precision labels ("89.23") step down so the
                    // figure and the standing column both fit the card.
                    style = MaterialTheme.typography.displayLargeEmphasized.nums(
                        fontSize = if (percentLabel.length > 4) 54.sp else 76.sp,
                        lineHeight = if (percentLabel.length > 4) 52.sp else 72.sp,
                        letterSpacing = (-4).sp,
                    ),
                    color = ink,
                    maxLines = 1,
                )
                Column(Modifier.weight(1f).padding(start = Space.md, bottom = Space.sm), horizontalAlignment = Alignment.End) {
                    if (insights) {
                        (course.debarLine?.let { examDisplayName(it) } ?: course.advice(showSkip = Settings.current.effectiveSkipAdvice()).takeIf { !over })?.let {
                            Text(it, style = MaterialTheme.typography.titleSmallEmphasized.nums(fontWeight = FontWeight.Bold), color = ink, textAlign = TextAlign.End)
                        }
                        Text(standing.label, style = MaterialTheme.typography.labelMedium, color = ink.copy(alpha = 0.8f), textAlign = TextAlign.End)
                    } else {
                        course.verbatimDebar?.let {
                            Text(it, style = MaterialTheme.typography.titleSmallEmphasized.nums(fontWeight = FontWeight.Bold), color = ink, textAlign = TextAlign.End)
                        }
                    }
                }
            }
            AttendanceLine(
                barPercent,
                tone.base,
                Modifier.padding(top = 18.dp, bottom = if (insights) 0.dp else Space.lg),
                thickness = 14.dp,
                track = ink.copy(alpha = 0.14f),
                halo = tone.subtle,
                showThreshold = insights,
            )
            if (insights) {
                val threshold = remember { attendanceThreshold() }
                Text(
                    "$threshold%",
                    Modifier.fillMaxWidth().padding(top = 2.dp, bottom = Space.lg).layout { m, c ->
                        val p = m.measure(c.copy(minWidth = 0))
                        // Clamp inside the track: a threshold near an edge (or
                        // a narrow sheet) must not place the label off-card.
                        val x = (c.maxWidth * (threshold / 100f) - p.width / 2f).roundToInt()
                            .coerceIn(0, (c.maxWidth - p.width).coerceAtLeast(0))
                        layout(c.maxWidth, p.height) { p.place(x, 0) }
                    },
                    style = MaterialTheme.typography.labelSmallSemiBold,
                    color = ink.copy(alpha = 0.75f),
                )
            }
        }
        // ERP's attended/total in both modes. No derived "Missed"
        // box: total − attended is not ERP's Absent column when OD
        // exists, and the counted-sessions figures are calculator
        // extras, not replacements for ERP's counts. The Absent/OD
        // boxes appear only from a matched bridge row (the seam in
        // AttendanceSummary.kt; null until the FFI record lands),
        // verbatim, with an unprinted OD as "–", never 0.
        val absentOd = absentOdFor(course.code, course.isLab, AttendanceBridgeSeam.record)
        val stats = buildList {
            add("${course.attended.coerceAtLeast(0)}" to "Attended")
            absentOd?.let { row -> absentOdCells(row).forEach { add(it.value to it.label) } }
            add("${course.total.coerceAtLeast(0)}" to "Total")
        }
        val outer = AppTheme.shapes.cornerRadius(22.dp)
        val inner = AppTheme.shapes.cornerRadius(8.dp)
        Row(Modifier.fillMaxWidth().testTag("attendance.detail.stats"), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
            stats.forEachIndexed { i, (value, label) ->
                Column(Modifier.weight(1f).background(card, connected(i, stats.size, outer, inner)).padding(horizontal = Space.md, vertical = 10.dp)) {
                    Text(value, style = MaterialTheme.typography.headlineSmallEmphasized.nums(fontSize = 24.sp, fontWeight = FontWeight.W800), color = MaterialTheme.colorScheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
