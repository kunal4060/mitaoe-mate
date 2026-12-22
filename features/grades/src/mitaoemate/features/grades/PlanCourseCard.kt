package mitaoemate.features.grades

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Minus
import com.composables.icons.lucide.Plus
import com.composables.icons.lucide.X
import mitaoemate.ui.AppTheme
import mitaoemate.ui.IconButton
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.connected
import mitaoemate.ui.nums
import mitaoemate.ui.rememberHaptics

/** Grades the planner offers (N carries no points and is left out). */
private val PICKER = listOf("S", "A", "B", "C", "D", "E", "F")

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PlanCourseCard(
    index: Int,
    row: PlanRow,
    canRemove: Boolean,
    onCredits: (Double) -> Unit,
    onGrade: (String) -> Unit,
    onRemove: () -> Unit,
    modifier: Modifier = Modifier,
    shape: Shape = AppTheme.shapes.large,
) {
    val scheme = MaterialTheme.colorScheme
    // Whitespace-only is no name (as in HistoryCourseCard's ifBlank):
    // ifEmpty would title the row blank and name its controls blank.
    val displayName = row.name.trim().ifEmpty { "Course ${index + 1}" }
    val controlName = row.name.trim().ifEmpty { "course ${index + 1}" }
    SectionCard(modifier.fillMaxWidth().testTag("grades.plan.row.$index"), shape = shape) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(displayName, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (canRemove) IconButton(Lucide.X, onRemove, "Remove $controlName", Modifier.testTag("grades.plan.row.$index.remove"))
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(row.code.trim(), Modifier.weight(1f), style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
            // No upper coercion on the way down and no plus at the
            // cap: a loaded course over 30 credits must step down
            // by 0.5, not jump to 30, and plus must never reduce it.
            // A non-finite credit count recovers to the cap on minus
            // instead of leaving both steppers dead, as does a finite
            // one so large that subtracting 0.5 is a floating-point
            // no-op (a saturated f64::MAX sum); a negative one
            // recovers to the floor on plus instead of stepping up
            // through negative weights the plan silently excludes.
            StepButton(
                Lucide.Minus,
                if (!row.credits.isFinite() || row.credits > 0.5) ({ onCredits(if (row.credits.isFinite() && row.credits - 0.5 != row.credits) maxOf(0.5, row.credits - 0.5) else Planner.MAX_CREDITS) }) else null,
                "Fewer credits for $controlName",
                Modifier.testTag("grades.plan.row.$index.less"),
            )
            Text("${row.credits.creditsLabel()} cr", Modifier.width(58.dp), style = MaterialTheme.typography.titleSmall.nums(fontWeight = FontWeight.Bold), textAlign = TextAlign.Center, maxLines = 1, overflow = TextOverflow.Ellipsis)
            StepButton(Lucide.Plus, if (row.credits < 30.0) ({ onCredits(maxOf(0.5, minOf(30.0, row.credits + 0.5))) }) else null, "More credits for $controlName", Modifier.testTag("grades.plan.row.$index.more"))
        }
        Spacer(Modifier.height(Space.md))
        val haptics = rememberHaptics()
        val onFill = AppTheme.colors.background
        val shapes = AppTheme.shapes
        val outer = shapes.cornerRadius(20.dp)
        val inner = shapes.cornerRadius(8.dp)
        val pressedOuter = shapes.cornerRadius(12.dp)
        val pressedInner = shapes.cornerRadius(4.dp)
        val checkedShape = RoundedCornerShape(outer)
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(3.dp)) {
            PICKER.forEachIndexed { i, grade ->
                // Normalised, as grade_points is: a restored "a" weighed
                // 9 points while the picker showed nothing selected.
                val on = grade == row.grade.trim().uppercase()
                val tone = gradeTone(grade)
                val weight by animateFloatAsState(if (on) 1.5f else 1f, MaterialTheme.motionScheme.fastSpatialSpec(), label = "grade.weight")
                ToggleButton(
                    checked = on,
                    // Radio semantics: re-tapping the selected grade
                    // must not re-fire (haptic + log) as a toggle would.
                    onCheckedChange = { if (!on) { haptics.tick(); onGrade(grade) } },
                    modifier = Modifier.weight(weight).height(48.dp).semantics {
                        // RadioButton role alone announces no state;
                        // selected carries it (as in ConnectedChoice).
                        // The course name keeps each row's picker
                        // distinguishable.
                        role = Role.RadioButton
                        selected = on
                        contentDescription = "Grade $grade for $controlName"
                    }.testTag("grades.plan.row.$index.grade.$grade"),
                    shapes = ToggleButtonShapes(connected(i, PICKER.size, outer, inner), connected(i, PICKER.size, pressedOuter, pressedInner), checkedShape),
                    colors = ToggleButtonDefaults.colors(
                        containerColor = scheme.surfaceContainerHigh,
                        contentColor = scheme.onSurfaceVariant,
                        checkedContainerColor = tone.base,
                        checkedContentColor = onFill,
                    ),
                    contentPadding = PaddingValues(0.dp),
                ) {
                    Text(grade, maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLarge, fontWeight = if (on) FontWeight.ExtraBold else FontWeight.SemiBold)
                }
            }
        }
    }
}
