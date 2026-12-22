package mitaoemate.features.grades

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt
import mitaoemate.core.GradeCourse
import mitaoemate.core.SemesterSummary
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.connected
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import mitaoemate.ui.labelMediumSemiBold
import mitaoemate.ui.system.isReducedMotion

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun SemesterSummaryCard(courses: List<GradeCourse>, summary: SemesterSummary, onCourse: (Int) -> Unit, modifier: Modifier = Modifier) {
    val muted = AppTheme.tones.accentTone.onSubtle
    val side = MaterialTheme.typography.labelLarge.nums()
    // As on the CGPA card: a non-finite or out-of-scale GPA is drift, not
    // a figure to count up to (1e308 would animate through Float Infinity
    // and land as a 300-digit label).
    val gpa = summary.gpa?.takeIf { it.isFinite() && it in 0.0..10.0 }
    AccentBlock(modifier.fillMaxWidth().testTag("grades.summary")) {
        Row(verticalAlignment = Alignment.Bottom) {
            Column(Modifier.weight(1f)) {
                Text("Semester GPA", style = MaterialTheme.typography.labelMediumSemiBold, color = muted)
                val big = MaterialTheme.typography.displayLargeEmphasized.nums()
                if (gpa == null) Text("—", Modifier.testTag("grades.gpa"), style = big, color = muted)
                else CountUp(gpa, big, Modifier.testTag("grades.gpa"))
            }
            Column(Modifier.padding(bottom = 8.dp), horizontalAlignment = Alignment.End) {
                // A negative/non-finite credit total is drift, not
                // "-5 credits" beside a real GPA.
                if (gpa != null && summary.credits.isFinite() && summary.credits >= 0.0) Text("${summary.credits.creditsLabel()} ${if (summary.credits == 1.0) "credit" else "credits"}", style = side, fontWeight = FontWeight.SemiBold, color = muted)
                Text("${courses.size} ${if (courses.size == 1) "course" else "courses"}", style = side, fontWeight = FontWeight.SemiBold, color = muted)
            }
        }
        Spacer(Modifier.height(Space.sm))
        // Hoisted: isReducedMotion() is @Composable, so it cannot run
        // inside remember's non-composable calculation; only its first
        // value seeds `shown` (reduced motion starts already shown).
        val reduced = isReducedMotion()
        var shown by remember { mutableStateOf(reduced) }
        LaunchedEffect(Unit) { shown = true }
        val fade = animateFloatAsState(if (shown) 1f else 0f, MaterialTheme.motionScheme.slowEffectsSpec())
        val letter = MaterialTheme.typography.labelLargeEmphasized
        val onFill = AppTheme.colors.background
        val outer = AppTheme.shapes.cornerRadius(15.dp)
        val inner = AppTheme.shapes.cornerRadius(9.dp)
        Row(
            Modifier.fillMaxWidth().graphicsLayer { alpha = fade.value },
            horizontalArrangement = Arrangement.spacedBy(3.dp),
        ) {
            courses.forEachIndexed { i, course ->
                // Non-credit courses still get a sliver. A non-finite credit
                // count must not reach roundToInt (it throws on NaN), and
                // the weight is capped: one drift-scale credit count
                // (1e308) otherwise takes the whole row and every other
                // segment shrinks to an untappable hairline.
                val credits = summary.courseCredits.getOrNull(i)?.takeIf { it.isFinite() }?.coerceIn(0.0, 40.0) ?: 0.0
                val flex = maxOf(5, (credits * 10).roundToInt())
                // Bounded: a drift-length grade/title must not become a
                // megabyte TalkBack label or segment text.
                val gradeLabel = course.grade.trim().take(16).takeIf { it.isNotEmpty() && it != "-" } ?: "none"
                Box(
                    Modifier.weight(flex.toFloat())
                        .tappable({ onCourse(i) }, "${(course.title.ifBlank { course.code }.ifBlank { "Course" }).take(200)}, grade $gradeLabel", Role.Button, pressedScale = 0.9f)
                        // 9+30+9 = 48dp: the segment is a button and
                        // needs the minimum touch target height.
                        .padding(vertical = 9.dp)
                        .testTag("grades.summary.course.$i"),
                ) {
                    BoxWithConstraints(
                        Modifier.fillMaxWidth().height(30.dp).background(gradeTone(course.grade).base, connected(i, courses.size, outer, inner)),
                        contentAlignment = Alignment.Center,
                    ) {
                        val grade = course.grade.trim().take(16).uppercase()
                        // "-" is core's "no grade yet", not a grade to label the segment with.
                        // Width-capped with ellipsis: a multi-character
                        // grade in a narrow segment must not spill over
                        // its neighbours.
                        if (grade.isNotEmpty() && grade != "-" && maxWidth >= 16.dp) Text(grade, Modifier.widthIn(max = maxWidth), style = letter, color = onFill, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
        if (summary.counts.isNotEmpty()) {
            Spacer(Modifier.height(Space.xs))
            GradeLegend(summary.counts)
        }
    }
}
