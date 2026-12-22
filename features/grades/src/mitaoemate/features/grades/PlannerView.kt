package mitaoemate.features.grades

import androidx.compose.animation.*
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.InputTransformation
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.delete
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
import androidx.compose.ui.text.style.TextOverflow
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
    // A failed courses fetch must not dead-end "Current semester"
    // silently for the whole session (button greyed, no error, no
    // retry until the selection or account changes): remember the
    // failure so the button can offer a retry (reset per pick
    // in the effect below; the selection itself is nullable).
    var fetchFailed by remember(planner) { mutableStateOf(false) }
    var retry by remember(planner) { mutableIntStateOf(0) }
    // Keyed on the planner too: it is recreated per account, and with the
    // selection unchanged an unkeyed effect would never fetch the new
    // account's semester courses, leaving "Current semester" dead.
    LaunchedEffect(SemesterChoice.selected, planner, retry) {
        val pick = SemesterChoice.selected
        // Courses belong to the pick they were fetched for: after the
        // selection changes they must not stay on offer as the new
        // semester's while the fetch runs, or if it fails.
        if (planner.semesterFor != pick) {
            planner.semester = emptyList()
            planner.semesterFor = pick
            fetchFailed = false
        }
        // Clear any prior failure while this fetch runs: leaving it set
        // kept "Retry courses" tappable mid-fetch, so repeat taps each
        // cancelled and restarted the ERP fetch (and logged a retry).
        // With it cleared the button disables until the outcome lands.
        fetchFailed = false
        // A failure is in the log already; it also arms the retry above.
        val fetched = attempt { planner.semester = coreFlow("grades.plan.courses", Core::plannerCourses) }
        fetchFailed = fetched.isFailure
        if (fetched.isSuccess && !planner.autoLoaded && planner.untouched && planner.semester.isNotEmpty()) {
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
                val coursesFailed = fetchFailed && planner.semester.isEmpty()
                Button(
                    when {
                        planner.semester.isNotEmpty() -> ({ planner.loadSemester(); act("load", mapOf("by" to "button")) })
                        coursesFailed -> ({ retry++; act("retry") })
                        else -> null
                    },
                    Modifier.testTag("grades.plan.semester"),
                    variant = ButtonVariant.Ghost,
                    size = ButtonSize.Sm,
                    prefix = Lucide.CalendarDays,
                ) { Text(if (coursesFailed) "Retry courses" else "Current semester") }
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
    // A non-finite or out-of-scale GPA is drift, not a figure to ring
    // or count up to (as on the semester summary card): coerceIn
    // passes NaN through and the indicator would draw NaN, and a
    // drift-scale value would print in scientific form as the GPA.
    val semesterGpa = plan.semesterGpa.takeIf { it.isFinite() && it in 0.0..10.0 }
    val ringTarget = ((semesterGpa ?: 0.0) / 10).toFloat()
    val current = plan.current?.takeIf { it.isFinite() && it in 0.0..10.0 }
    val projected = plan.projected?.takeIf { it.isFinite() && it in 0.0..10.0 }
    val ring by animateFloatAsState(ringTarget, ringSpec)
    AccentBlock(Modifier.fillMaxWidth().testTag("grades.plan.summary"), attached(0, if (joined) 2 else 1)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(104.dp), Alignment.Center) {
                CircularWavyProgressIndicator(progress = { ring.coerceIn(0f, 1f) }, Modifier.size(104.dp), color = tone.base, trackColor = tone.base.copy(alpha = 0.35f))
                if (semesterGpa == null) Text("—", Modifier.testTag("grades.plan.gpa"), style = MaterialTheme.typography.headlineSmallEmphasized.nums(), color = muted)
                else CountUp(semesterGpa, MaterialTheme.typography.headlineSmallEmphasized.nums(), Modifier.testTag("grades.plan.gpa"))
            }
            Spacer(Modifier.width(Space.lg))
            Column(Modifier.weight(1f)) {
                Text("Semester GPA", style = label, color = muted)
                Text("$count ${if (count == 1) "course" else "courses"} · ${plan.credits.creditsLabel()} credits", style = MaterialTheme.typography.bodyMedium)
                Spacer(Modifier.height(Space.md))
                Text("Projected CGPA", style = label, color = muted)
                if (current == null || projected == null) {
                    Text("—", style = MaterialTheme.typography.titleLarge, color = muted)
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(current.fixed2(), style = MaterialTheme.typography.bodyLarge.nums(), color = muted)
                        Icon(Lucide.ArrowRight.autoMirrored(), null, Modifier.padding(horizontal = Space.xs).size(14.dp), tint = muted)
                        CountUp(projected, MaterialTheme.typography.titleLargeEmphasized.nums(), Modifier.testTag("grades.plan.projected"))
                        if (plan.delta.isFinite() && abs(plan.delta) in 0.005..10.0) {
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
        LaunchedEffect(current == null) { if (current == null) planner.editBase = true }
        val baseOpen = planner.editBase || current == null
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .tappable(if (current == null) null else ({ planner.editBase = !planner.editBase }), "Edit current CGPA and credits", Role.Button)
                // Only on the tappable row: a bare stateDescription
                // node would be an unlabelled TalkBack stop.
                .then(if (current == null) Modifier else Modifier.semantics { stateDescription = if (baseOpen) "expanded" else "collapsed" })
                .testTag("grades.plan.base"),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Lucide.History.autoMirrored(), null, Modifier.size(14.dp), tint = muted)
            Spacer(Modifier.width(6.dp))
            Text(
                // current.fixed2(), not the raw field text: the label must
                // state the CGPA the projection actually used, not a
                // "+8.35 " / 16-digit spelling of it.
                if (current == null) "Current CGPA and credits" else "CGPA ${current.fixed2()} over ${planner.completed.ifEmpty { "0" }} credits",
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelMedium,
                color = muted,
                // Completed credits can be a 320-character drift
                // prefill; the collapsed label must not wrap it whole.
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            // No "Done" while forced open: the row is not tappable
            // then, so the label would promise a close that cannot happen.
            if (current != null) Text(if (baseOpen) "Done" else "Edit", style = MaterialTheme.typography.labelMediumSemiBold, color = AppTheme.tones.accent)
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
                    // The cap is an inputTransformation, not a take() in
                    // onValueChange: SyncedTextFieldState displays its own
                    // text, so truncating only the planner copy left the
                    // field showing characters the calculation never saw
                    // (typing past the cap left planner.cgpa unchanged, so
                    // no resync ever fired and the divergence stuck).
                    mitaoemate.ui.rememberSyncedTextFieldState(planner.cgpa) { planner.cgpa = it },
                    Modifier.weight(1f).testTag("grades.plan.cgpa"),
                    inputTransformation = maxLengthTransformation(16),
                    label = { Text("Current CGPA") },
                    placeholder = { Text("8.35") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                    lineLimits = TextFieldLineLimits.SingleLine,
                )
                OutlinedTextField(
                    // 320: editing beside a drift-scale prefill must
                    // not truncate it into a different denominator.
                    mitaoemate.ui.rememberSyncedTextFieldState(planner.completed) { planner.completed = it },
                    Modifier.weight(1f).testTag("grades.plan.completed"),
                    inputTransformation = maxLengthTransformation(320),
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
    // Drift-scale/non-finite target: fixed2 would expand it into a
    // 300-digit label and the minus step would compute Infinity.
    // Clamp to the CGPA scale, as the planner itself does.
    val target = plan.target.takeIf { it.isFinite() }?.coerceIn(0.0, 10.0) ?: 0.0
    SectionCard(modifier.fillMaxWidth().testTag("grades.plan.target"), shape = attached(1, 2)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Target CGPA", Modifier.weight(1f), style = MaterialTheme.typography.labelMediumSemiBold, color = scheme.onSurfaceVariant)
            // Steps land on exact hundredths (no float drift), and
            // the floor is 0, not 5: a default target under 5 must
            // be reachable again after raising past it.
            StepButton(Lucide.Minus, if (target > 0.001) ({ onTarget(maxOf(0.0, round((target - 0.05) * 100) / 100)) }) else null, "Lower target", Modifier.testTag("grades.plan.target.less"))
            Text(target.fixed2(), Modifier.width(64.dp), style = MaterialTheme.typography.titleLargeEmphasized.nums(), textAlign = TextAlign.Center)
            StepButton(Lucide.Plus, if (target < 9.995) ({ onTarget(minOf(10.0, round((target + 0.05) * 100) / 100)) }) else null, "Raise target", Modifier.testTag("grades.plan.target.more"))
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

/**
 * Caps user input at [max] characters inside the field's own text, so what
 * is displayed is always exactly what the planner calculates from. A cap
 * that lands inside a surrogate pair drops the lone high surrogate too:
 * it is not a character the student typed or a parser can read.
 */
private fun maxLengthTransformation(max: Int) = InputTransformation {
    if (length > max) delete(max, length)
    if (length == max && max > 0 && charAt(max - 1).isHighSurrogate()) delete(max - 1, max)
}
