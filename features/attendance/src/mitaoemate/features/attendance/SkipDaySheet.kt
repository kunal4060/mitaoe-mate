package mitaoemate.features.attendance

import com.composables.icons.lucide.ChevronUp
import com.composables.icons.lucide.CalendarDays
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.X
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.core.AttendanceProjection
import mitaoemate.core.projectAttendance
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.Space
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.AppSheet
import androidx.compose.foundation.background
import androidx.compose.ui.unit.dp

private enum class Mark { Skip, Attend }

/** The shared exam horizon, or null when plans disagree or any runs past it. */
internal fun unanimousHorizon(untils: List<String?>): String? {
    if (untils.isEmpty() || untils.any { it.isNullOrBlank() }) return null
    // Raw-name unanimity, not display: CAT-II and FAT both read
    // "Exam" but end on different days.
    if (untils.map { it!!.trim().uppercase() }.distinct().size != 1) return null
    return examDisplayName(untils.first()!!).takeIf { it.isNotBlank() }
}

private data class PlannedCourse(val course: AttendanceCourse, val attend: Int, val skip: Int, val projection: AttendanceProjection)

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class, ExperimentalComposeUiApi::class)
@Composable
internal fun SkipDaySheet(courses: List<AttendanceCourse>, outlook: Map<String, AttendancePlan>, onDismiss: () -> Unit) {
    val scope = rememberCoroutineScope()
    val tones = AppTheme.tones
    // Days from the courses on screen, deduped like the rows below:
    // the outlook map can hold stale keys, whose class days would
    // otherwise be tappable phantom days no course is hit by.
    val plans = courses.distinctBy { it.key }.mapNotNull { outlook[it.key] }
    // Positive classes only, the producer's own invariant (it filters
    // classes > 0): a drifted zero/negative-count day is a tappable
    // phantom no course is hit by, and marking it would claim every
    // other course has "no class on those days".
    val days = plans.flatMap { plan -> plan.days.filter { it.classes > 0 }.map { it.day } }.distinct().sorted()
    // The outlook plan stops at the next exam when one is coming, so
    // these are not every class day of the semester; name the horizon
    // instead of letting the calendar imply the semester ends there.
    // Only a horizon every plan shares: one course ending at an exam
    // beside another running to semester end must not label the
    // union of their days "till" that exam.
    val horizon = unanimousHorizon(plans.map { it.until })
    var mark by rememberSaveable { mutableStateOf(Mark.Skip) }
    var skipped by rememberSaveable { mutableStateOf(emptyList<Int>()) }
    var attended by rememberSaveable { mutableStateOf(emptyList<Int>()) }
    var calendar by rememberSaveable { mutableStateOf(false) }
    // Saved marks for days that have left the plan (passed, or a refresh
    // moved them) must not linger: they would hold Clear on and show the
    // results area with no rows. An empty outlook is not proof, so only
    // prune against a non-empty day list.
    LaunchedEffect(days) {
        // A drifted saved list can repeat a day or hold it in both
        // lists: toggle's minus removes only the first copy, so the
        // mark would survive its own un-tap. Skip wins, as stateOf
        // already reads it first.
        val cleanSkipped = skipped.distinct()
        val cleanAttended = attended.distinct().filter { it !in cleanSkipped }
        if (cleanSkipped != skipped) skipped = cleanSkipped
        if (cleanAttended != attended) attended = cleanAttended
        if (days.isNotEmpty()) {
            val valid = days.toSet()
            if (skipped.any { it !in valid }) skipped = skipped.filter { it in valid }
            if (attended.any { it !in valid }) attended = attended.filter { it in valid }
        }
    }
    val log: (String, Map<String, String>) -> Unit = { what, fields ->
        scope.logAction("attendance.plan_days", "ui.attendance", "plan days $what", fields)
    }
    AppSheet(onDismiss, "attendance.skip_day", containerColor = MaterialTheme.colorScheme.surface, slimHandle = true) {
        Column(Modifier.fillMaxWidth().fillMaxHeight(0.9f)) {
            Row(Modifier.padding(start = Space.lg, end = Space.sm, top = Space.sm), verticalAlignment = Alignment.CenterVertically) {
                Text("Plan days", Modifier.weight(1f), style = MaterialTheme.typography.titleLargeEmphasized)
                Button(
                    if (skipped.isNotEmpty() || attended.isNotEmpty()) ({ skipped = emptyList(); attended = emptyList(); log("clear", emptyMap()) }) else null,
                    Modifier.testTag("attendance.skip_day.clear"),
                    variant = ButtonVariant.Ghost,
                ) { Text("Clear") }
            }
            Text(
                "Tap days you plan to skip or attend to see how each course is affected." +
                    (horizon?.let { " Class days till $it are shown." } ?: ""),
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.md),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            // The sheet covers the labelled list behind it; its projections are
            // demo figures on the demo account, so it carries the label itself.
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, bottom = Space.md))
            if (days.isEmpty()) {
                // Not necessarily "before the next exam": the semester may be
                // over, or the outlook may not have loaded.
                Text("No upcoming class days to plan.", Modifier.padding(Space.lg), style = MaterialTheme.typography.bodyLarge)
                return@Column
            }
            val stateOf = { d: Int ->
                when (d) {
                    in skipped -> Mark.Skip
                    in attended -> Mark.Attend
                    else -> null
                }
            }
            val toggle = { d: Int ->
                val state = stateOf(d)
                skipped = skipped - d
                attended = attended - d
                if (state != mark) {
                    if (mark == Mark.Skip) skipped = skipped + d else attended = attended + d
                }
                log("day", mapOf("day" to formatDay(d, "yyyy-MM-dd"), "mark" to if (state == mark) "none" else mark.name.lowercase()))
            }
            val hit = remember(courses, outlook, skipped, attended) {
                // Deduped like the list behind the sheet: a repeated
                // course key crashes the rows' item keys below.
                courses.distinctBy { it.key }.mapNotNull { course ->
                    val plan = outlook[course.key] ?: return@mapNotNull null
                    // Long, non-negative, saturating (as Calculator does):
                    // an Int sumOf could wrap negative and drop the row,
                    // and a drifted negative count must not subtract.
                    // One entry per day: PlanDay is a per-day aggregate,
                    // so a duplicated day is drift, not two lots of
                    // classes to count twice.
                    val planDays = plan.days.distinctBy { it.day }
                    val skip = planDays.filter { it.day in skipped }
                        .sumOf { it.classes.toLong().coerceAtLeast(0L) }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
                    val attend = planDays.filter { it.day in attended }
                        .sumOf { it.classes.toLong().coerceAtLeast(0L) }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
                    if (skip + attend == 0) null
                    else PlannedCourse(course, attend, skip, projectAttendance(course, attend, skip, 0))
                }.sortedBy { it.projection.percent }
            }
            LazyColumn(
                Modifier.fillMaxWidth().weight(1f),
                contentPadding = PaddingValues(bottom = Space.xl),
                verticalArrangement = Arrangement.spacedBy(Space.md),
            ) {
                item("mark") {
                    ConnectedChoice(
                        Mark.entries,
                        mark,
                        { m -> mark = m; log("mark", mapOf("mark" to m.name.lowercase())) },
                        tag = "attendance.skip_day.mark",
                        key = { it.name.lowercase() },
                        label = { it.name },
                        icon = { if (it == Mark.Skip) Lucide.X else Lucide.Check },
                        modifier = Modifier.padding(horizontal = Space.lg),
                    )
                }
                item("days") {
                    Column(Modifier.animateContentSize(MaterialTheme.motionScheme.defaultSpatialSpec())) {
                        Row(Modifier.padding(start = Space.lg, end = Space.sm), verticalAlignment = Alignment.CenterVertically) {
                            // The week window starts at the first class day,
                            // which after a break is not within 7 days of
                            // today; label the window, not the calendar.
                            Text(
                                if (calendar) "Every class day" + (horizon?.let { " till $it" } ?: "") else "Next class week",
                                Modifier.weight(1f),
                                style = MaterialTheme.typography.titleSmall,
                            )
                            Button(
                                { calendar = !calendar; log("calendar", mapOf("open" to "$calendar")) },
                                Modifier.testTag("attendance.skip_day.calendar"),
                                variant = ButtonVariant.Ghost,
                                prefix = if (calendar) Lucide.ChevronUp else Lucide.CalendarDays,
                            ) {
                                Text(if (calendar) "Week" else "Calendar")
                            }
                        }
                        if (calendar) {
                            PlanCalendar(
                                days,
                                "attendance.skip_day",
                                { d -> stateOf(d)?.let { if (it == Mark.Skip) tones.danger else tones.success } },
                                toggle,
                                Modifier.padding(horizontal = Space.lg).testTag("attendance.skip_day.month"),
                                AppTheme.shapes.medium,
                                labelOf = { d ->
                                    when (stateOf(d)) {
                                        Mark.Skip -> "skipping"
                                        Mark.Attend -> "attending"
                                        null -> null
                                    }
                                },
                            ) { d, tone ->
                                stateOf(d)?.let { st ->
                                    Icon(if (st == Mark.Skip) Lucide.X else Lucide.Check, null, Modifier.size(12.dp).align(Alignment.TopEnd).padding(top = 4.dp, end = 4.dp), tint = tone?.base ?: Color.Unspecified)
                                }
                            }
                        } else {
                            val week = days.filter { it.toLong() < days.first().toLong() + 7 } // Long: first + 7 wraps at Int.MAX_VALUE
                            LazyRow(horizontalArrangement = Arrangement.spacedBy(Space.sm), contentPadding = PaddingValues(horizontal = Space.lg)) {
                                items(week, key = { it }) { d ->
                                    val state = stateOf(d)
                                    ChoiceChip(
                                        selected = state != null,
                                        onClick = { toggle(d) },
                                        label = formatDay(d, "EEE d MMM"),
                                        modifier = Modifier.testTag("attendance.skip_day.$d"),
                                        icon = state?.let { if (it == Mark.Skip) Lucide.X else Lucide.Check },
                                    )
                                }
                            }
                        }
                    }
                }
                if (skipped.isEmpty() && attended.isEmpty()) {
                    item("hint") {
                        Text("Tap a day above.", Modifier.padding(horizontal = Space.lg), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    return@LazyColumn
                }
                // Held but not on ERP yet: not counted, so the numbers can still move.
                val behind = hit.count { (outlook[it.course.key]?.unposted ?: 0) > 0 }
                if (behind > 0) item("unposted") { UnpostedNote(behind, Modifier.padding(horizontal = Space.lg)) }
                items(hit, key = { it.course.key }) { row ->
                    PlanRow(row, outlook[row.course.key]?.unposted ?: 0, Modifier.padding(horizontal = Space.lg))
                }
                // Count from the courses on screen, not the outlook map: it
                // can hold stale keys, and a course with no plan at all is
                // unknown, not "no class on those days".
                val hitKeys = hit.map { it.course.key }.toSet()
                val others = courses.distinctBy { it.key }.count { it.key in outlook && it.key !in hitKeys }
                if (others > 0) item("others") {
                    Text(
                        "$others other ${if (others == 1) "course has" else "courses have"} no class on those days",
                        Modifier.padding(horizontal = Space.lg),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
        }
    }
}

@Composable
private fun UnpostedNote(courses: Int, modifier: Modifier = Modifier) {
    val tone = AppTheme.tones.warning
    Row(
        modifier.fillMaxWidth().background(tone.subtle, AppTheme.shapes.medium).padding(Space.md).testTag("attendance.skip_day.unposted"),
        verticalAlignment = Alignment.Top,
    ) {
        Icon(Lucide.Info, null, Modifier.size(16.dp).padding(top = 2.dp), tint = tone.base)
        Text(
            "${if (courses == 1) "1 course has" else "$courses courses have"} classes ERP hasn't posted yet. " +
                "They aren't counted here, so these numbers can change once they're posted.",
            Modifier.padding(start = Space.sm),
            style = MaterialTheme.typography.bodySmall,
            color = tone.onSubtle,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PlanRow(row: PlannedCourse, unposted: Int, modifier: Modifier = Modifier) {
    val tones = AppTheme.tones
    val course = row.course
    val attend = row.attend
    val skip = row.skip
    val projection = row.projection
    val tone = if (projection.safe) tones.success else tones.danger
    val unit = { n: Int -> course.labs(n).ifEmpty { if (n == 1) " class" else " classes" } }
    Row(modifier.fillMaxWidth().testTag("attendance.skip_day.course.${course.key}"), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(course.displayName, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                listOfNotNull(
                    if (course.isLab) "Lab" else "Theory",
                    "attend $attend${unit(attend)}".takeIf { attend > 0 },
                    "miss $skip${unit(skip)}".takeIf { skip > 0 },
                    "$unposted not posted".takeIf { unposted > 0 },
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        // Nothing held yet: the base label is the core's 0 placeholder,
        // not a current percentage to move from.
        Text(
            if (course.noClassesYet) "– → " else "${projection.baseLabel}% → ",
            style = MaterialTheme.typography.labelLarge.nums(),
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            "${projection.label}%",
            Modifier.background(tone.subtle, AppTheme.shapes.small).padding(horizontal = 8.dp, vertical = 2.dp),
            style = MaterialTheme.typography.labelLargeEmphasized.nums(),
            color = tone.onSubtle,
        )
    }
}
