package mitaoemate.features.timetable

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.nums

private const val MAX = 4

/**
 * Courses with a counted class, lowest first. A no-classes-yet course
 * ([noClassesYet], incl. total > 0 with nothing counted yet) has no standing:
 * its safe/canSkip-0 producer reading would surface here as "0% · don't skip",
 * inflate the to-watch count, and poison the lowest-course line.
 */
internal fun countedCourses(records: List<AttendanceCourse>): List<AttendanceCourse> =
    // Lowest displayed figure first (ERP's print, else the computed one);
    // a counted course with no figure at all sorts last, never "lowest".
    records.filter { !noClassesYet(it) }.sortedBy { displayedPercent(it) ?: Double.MAX_VALUE }

/**
 * Courses to watch, debarred first then lowest percent. Debarred and
 * figure-less courses are always watched: a debarred course can be
 * "safe" with skips in hand (and can even have no counted class yet), and a
 * course with neither an ERP-printed nor a computed percent has no
 * standing — neither may hide behind the "All courses at or above 75%" line.
 */
internal fun watchCourses(records: List<AttendanceCourse>, skips: Boolean): List<AttendanceCourse> =
    records.filter {
        it.debarred || (!noClassesYet(it) && (displayedPercent(it) == null || !it.safe || (skips && it.canSkip <= 0)))
    }.sortedWith(compareBy({ !it.debarred }, { displayedPercent(it) ?: Double.MAX_VALUE }))

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AttendanceWatch(records: List<AttendanceCourse>) {
    val counted = countedCourses(records)
    val skips = Settings.current.effectiveSkipAdvice()
    val watch = watchCourses(records, skips)
    if (counted.isEmpty() && watch.isEmpty()) return
    val scheme = MaterialTheme.colorScheme

    @Composable
    fun course(c: AttendanceCourse, title: String? = null) {
        val tone = toneOf(c)
        val code = c.code + if (c.kind == ClassKind.LAB && c.code.isNotBlank()) " lab" else ""
        val label = code.ifBlank { c.name }.ifBlank { "Course" }
        // ERP's figure verbatim, computed labelled "est.", absent "–".
        val percent = percentLabel(c)
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(
                progress = { progressFraction(c) },
                modifier = Modifier.size(32.dp),
                color = tone.base,
                trackColor = tone.subtle,
                strokeWidth = 4.dp,
            )
            Spacer(Modifier.width(14.dp))
            Column(Modifier.weight(1f)) {
                Text(title ?: label, style = MaterialTheme.typography.titleSmallEmphasized, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val sub = if (title != null) "Lowest: $label · $percent" else listOf(c.name, code).firstOrNull { it.isNotBlank() && it != label }.orEmpty()
                if (sub.isNotEmpty()) Text(sub, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (title == null) {
                Spacer(Modifier.width(8.dp))
                Text(
                    listOfNotNull(percent, when {
                        c.debarred -> "debarred"
                        !skips || displayedPercent(c) == null -> null
                        !c.safe -> if (c.mustAttend > 0) "need ${c.mustAttend}" else "don't skip"
                        else -> "don't skip"
                    }).joinToString(" · "),
                    style = MaterialTheme.typography.labelLargeEmphasized.nums(),
                    color = tone.onSubtle,
                )
            }
        }
    }

    Column(Modifier.fillMaxWidth().testTag("timetable.watch")) {
        SectionTitle("Attendance", if (watch.isEmpty()) null else "${watch.size} to watch")
        Card(shape = AppTheme.shapes.extraLarge, colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow)) {
            Column(Modifier.fillMaxWidth().padding(16.dp)) {
                if (watch.isEmpty()) {
                    // A no-classes-yet course has no standing, so it must not hide
                    // behind an "all courses" claim it cannot support.
                    course(counted.first(), title = if (records.any { noClassesYet(it) }) "Counted courses at or above 75%" else "All courses at or above 75%")
                } else {
                    watch.take(MAX).forEachIndexed { i, c ->
                        if (i > 0) Spacer(Modifier.height(12.dp))
                        course(c)
                    }
                    // The header counts every course to watch; say when the card truncates.
                    if (watch.size > MAX) {
                        Spacer(Modifier.height(12.dp))
                        Text(
                            "+${watch.size - MAX} more to watch",
                            style = MaterialTheme.typography.labelLarge,
                            color = scheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}
