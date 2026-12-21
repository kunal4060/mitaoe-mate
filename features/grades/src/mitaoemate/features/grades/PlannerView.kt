package mitaoemate.features.grades

import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowRight
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.History
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Minus
import com.composables.icons.lucide.Plus
import kotlin.math.abs
import kotlin.math.round
import mitaoemate.core.Core
import mitaoemate.core.GpaPlan
import mitaoemate.core.GradeHistory
import mitaoemate.core.PlannedCourse
import mitaoemate.core.TargetOutlook
import mitaoemate.core.planGpa
import mitaoemate.data.SemesterChoice
import mitaoemate.data.coreFlow
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.SectionHeader
import mitaoemate.ui.Space
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.nums
import mitaoemate.ui.tappable
import mitaoemate.data.attempt
import mitaoemate.ui.labelMediumSemiBold
import mitaoemate.ui.system.isReducedMotion
import androidx.compose.animation.core.tween

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PlannerView(planner: Planner, history: GradeHistory?, list: LazyListState) {
    val scope = rememberCoroutineScope()
    fun act(what: String, fields: Map<String, String> = emptyMap()) {
        scope.logAction("grades.plan.$what", "ui.grades", "plan $what", fields + ("rows" to "${planner.rows.size}"))
    }
    // Keyed on the planner too (as the semester fetch below): it is
    // recreated per account, and an equal history value for the new
    // account would not refire a history-only effect, leaving the
    // fresh planner unprefilled.
    LaunchedEffect(history, planner) {
        if (history == null) return@LaunchedEffect
        if (history.cgpa.isNotBlank() &&
            ((planner.cgpa.isEmpty() && planner.prefilledCgpa == null) || planner.cgpa == planner.prefilledCgpa)
        ) {
            // Bounded like the field: a drift-length history string
            // must not become planner state and saved-state bytes.
            planner.cgpa = history.cgpa.take(16)
            planner.prefilledCgpa = planner.cgpa
        }
        if (history.completedCredits.isNotBlank() &&
            ((planner.completed.isEmpty() && planner.prefilledCompleted == null) ||
                planner.completed == planner.prefilledCompleted)
        ) {
            planner.completed = history.completedCredits.take(320)
            planner.prefilledCompleted = planner.completed
        }
    }
    // Keyed on the planner too: it is recreated per account, and with the
    // selection unchanged an unkeyed effect would never fetch the new
    // account's semester courses, leaving "Current semester" dead.
    LaunchedEffect(SemesterChoice.selected, planner) {
        // Courses belong to the pick they were fetched for: after the
        // selection changes they must not stay on offer as the new
        // semester's while the fetch runs, or if it fails.
        if (planner.semesterFor != SemesterChoice.selected) {
            planner.semester = emptyList()
            planner.semesterFor = SemesterChoice.selected
        }
        // A failure is in the log already.
        attempt { planner.semester = coreFlow("grades.plan.courses", Core::plannerCourses) }
        if (!planner.autoLoaded && planner.untouched && planner.semester.isNotEmpty()) {
            planner.autoLoaded = true
            planner.loadSemester()
            act("load", mapOf("by" to "open"))
        }
    }
    val rows = planner.rows.toList()
    val plan = remember(rows, planner.cgpa, planner.completed, planner.target) {
        planGpa(rows.map { PlannedCourse(it.credits, it.grade) }, planner.cgpa, planner.completed, planner.target)
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("grades.list.planner"),
        list,
        contentPadding = PaddingValues(
            start = Space.sm,
            top = Space.xs,
            end = Space.sm,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        item("summary") { PlanSummary(planner, plan, rows.size, joined = plan.needed != null) }
        if (plan.needed != null) {
            item("target") {
                TargetCard(plan, Modifier.animateItem()) { target ->
                    planner.target = target
                    act("target", mapOf("target" to target.fixed2()))
                }
            }
        }
        item("courses") {
            SectionHeader("Courses", trailing = {
                Button(
                    if (planner.semester.isNotEmpty()) ({ planner.loadSemester(); act("load", mapOf("by" to "button")) }) else null,
                    Modifier.testTag("grades.plan.semester"),
                    variant = ButtonVariant.Ghost,
                    size = ButtonSize.Sm,
                    prefix = Lucide.CalendarDays,
                ) { Text("Current semester") }
            })
        }
        itemsIndexed(rows, key = { _, row -> row.id }) { i, row ->
            PlanCourseCard(
                i,
                row,
                canRemove = rows.size > 1,
                onCredits = { c -> planner.update(row.id) { it.copy(credits = c) }; act("credits", mapOf("credits" to c.creditsLabel())) },
                onGrade = { g -> planner.update(row.id) { it.copy(grade = g) }; act("grade", mapOf("grade" to g)) },
                onRemove = { planner.rows.removeAll { it.id == row.id }; act("remove") },
                Modifier.animateItem(),
                shape = segment(i, rows.size),
            )
        }
        item("add") {
            Button(
                if (rows.size < Planner.MAX_ROWS) ({ planner.add(); act("add") }) else null,
                Modifier.padding(top = Space.sm).fillMaxWidth().height(52.dp).testTag("grades.plan.add"),
                ButtonVariant.Outline,
                prefix = Lucide.Plus,
            ) { Text(if (rows.size < Planner.MAX_ROWS) "Add course" else "Course limit reached") }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PlanSummary(planner: Planner, plan: GpaPlan, count: Int, joined: Boolean) {
    val muted = AppTheme.tones.accentTone.onSubtle
    val tone = gradeTone(plan.letter)
    val label = MaterialTheme.typography.labelMediumSemiBold
    val ringSpec = if (isReducedMotion()) tween<Float>(1) else MaterialTheme.motionScheme.defaultSpatialSpec()
    // A non-finite GPA must not reach the animatable/progress ring:
    // coerceIn passes NaN through and the indicator would draw NaN.
    val ringTarget = (plan.semesterGpa / 10).toFloat().takeIf { it.isFinite() } ?: 0f
    val ring by animateFloatAsState(ringTarget, ringSpec)
    AccentBlock(Modifier.fillMaxWidth().testTag("grades.plan.summary"), attached(0, if (joined) 2 else 1)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(104.dp), Alignment.Center) {
                CircularWavyProgressIndicator(progress = { ring.coerceIn(0f, 1f) }, Modifier.size(104.dp), color = tone.base, trackColor = tone.base.copy(alpha = 0.35f))
                CountUp(plan.semesterGpa, MaterialTheme.typography.headlineSmallEmphasized.nums(), Modifier.testTag("grades.plan.gpa"))
            }
            Spacer(Modifier.width(Space.lg))
            Column(Modifier.weight(1f)) {
                Text("Semester GPA", style = label, color = muted)
                Text("$count ${if (count == 1) "course" else "courses"} · ${plan.credits.creditsLabel()} credits", style = MaterialTheme.typography.bodyMedium)
                Spacer(Modifier.height(Space.md))
                Text("Projected CGPA", style = label, color = muted)
                val current = plan.current?.takeIf { it.isFinite() }
                val projected = plan.projected?.takeIf { it.isFinite() }
                if (current == null || projected == null) {
                    Text("—", style = MaterialTheme.typography.titleLarge, color = muted)
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(current.fixed2(), style = MaterialTheme.typography.bodyLarge.nums(), color = muted)
                        Icon(Lucide.ArrowRight.autoMirrored(), null, Modifier.padding(horizontal = Space.xs).size(14.dp), tint = muted)
                        CountUp(projected, MaterialTheme.typography.titleLargeEmphasized.nums(), Modifier.testTag("grades.plan.projected"))
                        if (abs(plan.delta) >= 0.005) {
                            Spacer(Modifier.width(Space.sm))
                            val up = plan.delta > 0
                            ToneBadge("${if (up) "+" else "−"}${abs(plan.delta).fixed2()}", tone = if (up) AppTheme.tones.success else AppTheme.tones.danger)
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(Space.md))
        // No valid base yet: the fields below are forced open, so latch
        // editBase on — otherwise typing the first valid CGPA digit
        // made current non-null and the fields collapsed mid-entry,
        // before completed credits could be typed. While forced open
        // the row is not tappable: "Done" could not close it anyway.
        LaunchedEffect(plan.current == null) { if (plan.current == null) planner.editBase = true }
        val baseOpen = planner.editBase || plan.current == null
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .tappable(if (plan.current == null) null else ({ planner.editBase = !planner.editBase }), "Edit current CGPA and credits", Role.Button)
                // Only on the tappable row: a bare stateDescription
                // node would be an unlabelled TalkBack stop.
                .then(if (plan.current == null) Modifier else Modifier.semantics { stateDescription = if (baseOpen) "expanded" else "collapsed" })
                .testTag("grades.plan.base"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Lucide.History.autoMirrored(), null, Modifier.size(14.dp), tint = muted)
            Spacer(Modifier.width(6.dp))
            Text(
                if (plan.current == null) "Current CGPA and credits" else "CGPA ${planner.cgpa} over ${planner.completed.ifEmpty { "0" }} credits",
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelMedium,
                color = muted,
            )
            Text(if (baseOpen) "Done" else "Edit", style = MaterialTheme.typography.labelMediumSemiBold, color = AppTheme.tones.accent)
        }
        val motion = MaterialTheme.motionScheme
        AnimatedVisibility(
            baseOpen,
            enter = expandVertically(motion.defaultSpatialSpec()) + fadeIn(motion.defaultEffectsSpec()),
            exit = shrinkVertically(motion.fastSpatialSpec()) + fadeOut(motion.fastEffectsSpec()),
        ) {
            Row(Modifier.padding(top = Space.md), horizontalArrangement = Arrangement.spacedBy(Space.sm)) {
                OutlinedTextField(
                    // Bounded input: a pasted megabyte must not become
                    // planner state, saved state and a parse on each frame.
                    mitaoemate.ui.rememberSyncedTextFieldState(planner.cgpa) { planner.cgpa = it.take(16) },
                    Modifier.weight(1f).testTag("grades.plan.cgpa"),
                    label = { Text("Current CGPA") },
                    placeholder = { Text("8.35") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                    lineLimits = TextFieldLineLimits.SingleLine,
                )
                OutlinedTextField(
                    // 320: editing beside a drift-scale prefill must
                    // not truncate it into a different denominator.
                    mitaoemate.ui.rememberSyncedTextFieldState(planner.completed) { planner.completed = it.take(320) },
                    Modifier.weight(1f).testTag("grades.plan.completed"),
                    label = { Text("Completed credits") },
                    placeholder = { Text("54") },
                    // Decimal, not Number: completed credits can be
                    // fractional (10.5), as the prefill itself shows.
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                    lineLimits = TextFieldLineLimits.SingleLine,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun TargetCard(plan: GpaPlan, modifier: Modifier, onTarget: (Double) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val needed = plan.needed ?: return
    SectionCard(modifier.fillMaxWidth().testTag("grades.plan.target"), shape = attached(1, 2)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Target CGPA", Modifier.weight(1f), style = MaterialTheme.typography.labelMediumSemiBold, color = scheme.onSurfaceVariant)
            // Steps land on exact hundredths (no float drift), and
            // the floor is 0, not 5: a default target under 5 must
            // be reachable again after raising past it.
            StepButton(Lucide.Minus, if (plan.target > 0.001) ({ onTarget(maxOf(0.0, ((plan.target - 0.05) * 100).round() / 100)) }) else null, "Lower target", Modifier.testTag("grades.plan.target.less"))
            Text(plan.target.fixed2(), Modifier.width(64.dp), style = MaterialTheme.typography.titleLargeEmphasized.nums(), textAlign = TextAlign.Center)
            StepButton(Lucide.Plus, if (plan.target < 9.995) ({ onTarget(minOf(10.0, ((plan.target + 0.05) * 100).round() / 100)) }) else null, "Raise target", Modifier.testTag("grades.plan.target.more"))
        }
        Spacer(Modifier.height(6.dp))
        val style = MaterialTheme.typography.bodyMedium.nums()
        when (plan.outlook) {
            TargetOutlook.REACHED -> Text("Already there, whatever you score", style = style, color = tones.success.onSubtle)
            TargetOutlook.ON_TRACK -> Text("Your plan gets you there", style = style, color = tones.success.onSubtle)
            TargetOutlook.OUT_OF_REACH -> Text("Out of reach this semester (needs ${needed.neededLabel()})", style = style, color = tones.danger.onSubtle)
            else -> Text(
                buildAnnotatedString {
                    append("Needs a ")
                    withStyle(SpanStyle(fontWeight = FontWeight.Bold, color = scheme.onSurface)) { append(needed.neededLabel()) }
                    append(" semester GPA")
                },
                Modifier.testTag("grades.plan.needed"),
                style = style,
                color = scheme.onSurfaceVariant,
            )
        }
    }
}
