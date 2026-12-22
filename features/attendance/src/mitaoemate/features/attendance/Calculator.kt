package mitaoemate.features.attendance

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.material3.*
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.X
import com.composables.icons.lucide.Check
import mitaoemate.ui.connected
import mitaoemate.ui.formatDay
import androidx.compose.runtime.*
import mitaoemate.ui.Tone
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.geometry.*
import androidx.compose.foundation.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.ChevronUp
import mitaoemate.core.PlanDay
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.core.attendanceGoalSplit
import mitaoemate.core.attendanceThreshold
import mitaoemate.core.projectAttendance
import mitaoemate.observability.logAction
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.IconAction
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.system.IconActionKind

/**
 * A stepper count plus its marked-day classes, saturating. Each term
 * clamps at 0 first: a drifted negative saved stepper is no hypothetical
 * classes, never a subtraction that cancels marked days (attend -5 with
 * 3 marked attending days still attends those 3).
 */
internal fun hypothetical(stepper: Int, markedClasses: Int): Int =
    (stepper.coerceAtLeast(0).toLong() + markedClasses.coerceAtLeast(0))
        .coerceAtMost(Int.MAX_VALUE.toLong()).toInt()

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Calculator(course: AttendanceCourse, plans: List<AttendancePlan>, modifier: Modifier = Modifier) {
    val scope = rememberCoroutineScope()
    val tones = AppTheme.tones
    var attend by rememberSaveable(course.key) { mutableIntStateOf(0) }
    var skip by rememberSaveable(course.key) { mutableIntStateOf(0) }
    var od by rememberSaveable(course.key) { mutableIntStateOf(0) }
    var picked by rememberSaveable(course.key) { mutableStateOf(emptyList<Int>()) }
    var going by rememberSaveable(course.key) { mutableStateOf(emptyList<Int>()) }
    val threshold = remember { attendanceThreshold() }
    val goals = remember(threshold) { listOf(threshold, 80, 85, 90).distinct().sorted() }
    // The horizon by identity, not plan index: plans are [till exam?,
    // semester end], so an index silently changes meaning when the exam
    // plan appears or passes (0 flips between "till exam" and the end).
    // A fresh saveable key: the old saved value was an Int index.
    var semesterEnd by rememberSaveable(course.key, key = "calc.semesterEnd.${course.key}") { mutableStateOf(false) }
    var goal by rememberSaveable(course.key) { mutableIntStateOf(threshold) }
    var calendar by rememberSaveable(course.key) { mutableStateOf(false) }
    // A saved goal from before a threshold change is not among the
    // choices; fall back to the threshold rather than splitting at a
    // goal the picker cannot show as selected.
    val goalShown = if (goal in goals) goal else threshold
    // Sorted: MarkDays takes days.first() as the start of the "next 7
    // days" window, so a shuffled plan must not start the window late.
    // One entry per day: PlanDay is a per-day aggregate, so a duplicated
    // day is drift — it would double-count marked classes and crash
    // the week row's item keys.
    val days = plans.lastOrNull()?.days.orEmpty().sortedBy { it.day }.distinctBy { it.day }
    // Long sums of non-negative counts: the Int sumOf itself could wrap
    // negative before the saturating adds below ever see it, and a
    // drifted negative classes count must not subtract hypotheticals.
    val pickedClasses = days.filter { it.day in picked }
        .sumOf { it.classes.toLong().coerceAtLeast(0L) }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
    // Saturating (see hypothetical): the steppers are unbounded, and
    // Int.MAX_VALUE + marked classes must not wrap negative (the core
    // would clamp it to 0 and the projection would silently reset).
    val missing = hypothetical(skip, pickedClasses)
    val goingClasses = days.filter { it.day in going }
        .sumOf { it.classes.toLong().coerceAtLeast(0L) }.coerceAtMost(Int.MAX_VALUE.toLong()).toInt()
    val attending = hypothetical(attend, goingClasses)
    // OD pending can only convert absences that exist; a refresh that
    // posts some of them must not leave the stepper above the count.
    // Counted (clamped) sessions, as the core's projection caps OD:
    // a drifted negative attended must not offer OD above held.
    val absences = course.countedHeld - course.countedAttended
    val odShown = od.coerceIn(0, absences)
    // Clamp the saved state itself, not just what is shown: otherwise a
    // later refresh that posts new absences resurrects the old OD count,
    // and marked days that have left the plan linger invisibly (still
    // holding Reset on, or reappearing as "also marked later").
    LaunchedEffect(absences, od) { if (od !in 0..absences) od = od.coerceIn(0, absences) }
    // Same for a drifted negative saved stepper: the sums above already
    // ignore it, but the stepper itself must not sit at -5 with its
    // minus disabled and plus crawling back to 0.
    LaunchedEffect(attend, skip) {
        if (attend < 0) attend = 0
        if (skip < 0) skip = 0
    }
    LaunchedEffect(days) {
        // A drifted saved list can repeat a day or hold it in both
        // lists: the toggle's minus removes only the first copy (and
        // moving going -> picked would add a second), so a mark could
        // survive its own un-tap and print duplicate chips. Going
        // wins, as toneOf already reads it first.
        val cleanGoing = going.distinct()
        val cleanPicked = picked.distinct().filter { it !in cleanGoing }
        if (cleanGoing != going) going = cleanGoing
        if (cleanPicked != picked) picked = cleanPicked
        if (days.isNotEmpty()) {
            val valid = days.map { it.day }.toSet()
            if (picked.any { it !in valid }) picked = picked.filter { it in valid }
            if (going.any { it !in valid }) going = going.filter { it in valid }
        }
    }
    val log: (String, Map<String, String>) -> Unit = { what, fields ->
        scope.logAction("attendance.detail.calc", "ui.attendance", "calc $what ${course.key}", fields + ("course" to course.key))
    }
    val unit = if (course.isLab) "sessions" else "classes"
    LazyColumn(
        modifier.fillMaxSize().testTag("attendance.detail.calc"),
        contentPadding = PaddingValues(
            start = Space.lg,
            top = Space.lg,
            end = Space.lg,
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl,
        ),
        verticalArrangement = Arrangement.spacedBy(Space.lg),
    ) {
        item("demo_label") { DemoDataLabel() }
        item("whatif") {
            // Marked days count even when they hold no classes for this
            // course (a drifted 0-class day): Reset must be able to clear
            // marks the counts alone would leave stuck on.
            val reset = attending > 0 || missing > 0 || odShown > 0 || picked.isNotEmpty() || going.isNotEmpty()
            val projection = remember(course, attending, missing, odShown) { projectAttendance(course, attending, missing, odShown) }
            // Nothing held and nothing hypothetical: there is no
            // percentage yet, not a green 0%.
            val shown = if (projection.total == 0) "–" else projection.label
            val tone = when {
                projection.total == 0 -> Standing.NoClasses.tone()
                projection.safe -> tones.success
                else -> tones.danger
            }
            val card = AppTheme.colors.card
            val fill = if (reset) tone.subtle else card
            val ink = if (reset) tone.onSubtle else MaterialTheme.colorScheme.onSurface
            val attended = course.countedAttended
            val counted = course.countedHeld
            val unposted = course.sessionsUnposted.coerceAtLeast(0)
            Column(Modifier.fillMaxWidth().background(fill, AppTheme.shapes.dialog).padding(6.dp)) {
                Column(Modifier.padding(start = Space.md, end = Space.md, top = Space.xs, bottom = Space.lg)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("What if", Modifier.weight(1f), style = MaterialTheme.typography.titleMediumEmphasized, color = ink)
                        // Always there (disabled at zero), so the card doesn't jump when it turns on.
                        Button(
                            if (reset) ({ attend = 0; skip = 0; od = 0; picked = emptyList(); going = emptyList(); log("reset", emptyMap()) }) else null,
                            Modifier.testTag("attendance.detail.calc.reset"),
                            variant = ButtonVariant.Ghost,
                        ) { Text("Reset") }
                    }
                    Text(
                        "Using $attended of $counted $unit" + if (unposted > 0) " · $unposted not posted" else "",
                        Modifier.testTag("attendance.detail.calc.basis"),
                        style = MaterialTheme.typography.labelLarge.nums(),
                        color = ink.copy(alpha = 0.85f),
                    )
                    Row(Modifier.padding(top = 6.dp), verticalAlignment = Alignment.Bottom) {
                        Text(
                            buildAnnotatedString {
                                append(shown)
                                if (projection.total > 0) {
                                    withStyle(SpanStyle(fontSize = 30.sp, fontWeight = FontWeight.Bold, letterSpacing = (-0.6).sp)) { append("%") }
                                }
                            },
                            Modifier.testTag("attendance.detail.calc.result"),
                            style = MaterialTheme.typography.displayLargeEmphasized.nums(fontSize = 64.sp, lineHeight = 62.sp, letterSpacing = (-3.5).sp),
                            color = ink,
                            maxLines = 1,
                        )
                        projection.deltaLabel?.let { delta ->
                            Text(
                                delta,
                                Modifier.padding(start = Space.md, bottom = Space.sm)
                                    .background(tone.base, AppTheme.shapes.pill)
                                    .padding(horizontal = 10.dp, vertical = 3.dp)
                                    .testTag("attendance.detail.calc.delta"),
                                style = MaterialTheme.typography.labelLargeEmphasized.nums(fontWeight = FontWeight.W800),
                                color = tone.subtle,
                            )
                        }
                        Spacer(Modifier.weight(1f))
                        if (reset) {
                            Text(
                                "${projection.attended} of ${projection.total}",
                                Modifier.padding(bottom = Space.sm),
                                style = MaterialTheme.typography.titleSmallEmphasized.nums(),
                                color = ink,
                            )
                        }
                    }
                    AttendanceLine(
                        projection.percent,
                        tone.base,
                        Modifier.padding(top = Space.lg),
                        thickness = 14.dp,
                        // Marker at the calculator's exact base, not ERP's
                        // rounded reported figure the delta is not measured from.
                        from = if (reset && course.sessionsHeld > 0) projection.basePercent else null,
                        track = ink.copy(alpha = 0.14f),
                        halo = fill,
                    )
                }
                Column(Modifier.fillMaxWidth().background(card, AppTheme.shapes.card).padding(start = 14.dp, end = 14.dp, top = 6.dp, bottom = 14.dp)) {
                    val hairline = MaterialTheme.colorScheme.surfaceContainerHigh
                    Stepper("Attend", attend, { attend = it; log("attend", mapOf("attend" to "$it", "skip" to "$skip")) }, "attendance.detail.calc.attend", Modifier.padding(vertical = Space.sm))
                    HorizontalDivider(color = hairline)
                    Stepper("Skip", skip, { skip = it; log("skip", mapOf("attend" to "$attend", "skip" to "$it")) }, "attendance.detail.calc.skip", Modifier.padding(vertical = Space.sm))
                    // On duty already held but marked absent: ERP turns them present when the OD posts.
                    if (absences > 0) {
                        HorizontalDivider(color = hairline)
                        Stepper("OD pending", odShown, { od = it; log("od", mapOf("od" to "$it")) }, "attendance.detail.calc.od", Modifier.padding(vertical = Space.sm), max = absences)
                    }
                    if (days.isNotEmpty()) {
                        HorizontalDivider(color = hairline)
                        MarkDays(days, going, picked, goingClasses, pickedClasses, calendar, { calendar = it; log("calendar", mapOf("open" to "$it")) }) { d ->
                            val next = when (d) {
                                in going -> { going = going - d; picked = picked + d; "miss" }
                                in picked -> { picked = picked - d; "none" }
                                else -> { going = going + d; "attend" }
                            }
                            log("day", mapOf("day" to formatDay(d, "yyyy-MM-dd"), "mark" to next))
                        }
                    }
                }
            }
        }
        if (plans.isNotEmpty()) item("plan") {
            val shown = if (semesterEnd) plans.lastIndex else 0
            val plan = plans[shown]
            // "Left" is still to come; must-attend / can-miss split the open
            // classes (left + not posted), as in the outlook. See Outlook.kt.
            val left = plan.left.coerceAtLeast(0)
            val open = plan.open
            val split = remember(goalShown, plan.attended, plan.held, open) { attendanceGoalSplit(goalShown, plan.attended, plan.held, open) }
            val must = split.mustAttend
            val canMiss = split.canMiss
            SectionCard(Modifier.fillMaxWidth().testTag("attendance.detail.calc.plan"), title = "To finish at $goalShown%", shape = AppTheme.shapes.extraLargeIncreased) {
                ConnectedChoice(
                    goals,
                    goalShown,
                    { g -> goal = g; log("goal", mapOf("goal" to "$g")) },
                    tag = "attendance.detail.calc.goal",
                    key = { "$it" },
                    label = { "$it%" },
                    modifier = Modifier.padding(bottom = Space.md),
                )
                if (plans.size > 1) {
                    ConnectedChoice(
                        plans.indices.toList(),
                        shown,
                        { i -> semesterEnd = plans[i].until == null; log("target", mapOf("until" to (plans[i].until ?: "end"))) },
                        tag = "attendance.detail.calc.until",
                        key = { plans[it].until ?: "end" },
                        label = { plans[it].until?.let { exam -> "Till ${examDisplayName(exam)}" } ?: "Semester end" },
                        modifier = Modifier.padding(bottom = Space.lg),
                    )
                }
                val tone = when {
                    must == null -> tones.danger
                    // No open classes and the goal already met is not a warning.
                    canMiss == 0 && open > 0 -> tones.warning
                    else -> tones.success
                }
                if (open > 0) OpenStrip(open, must ?: open, tone, Modifier.padding(bottom = Space.lg))
                val outer = AppTheme.shapes.cornerRadius(22.dp)
                val inner = AppTheme.shapes.cornerRadius(8.dp)
                Row(Modifier.height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                    PlanCount(
                        if (must == null) "–" else "$must",
                        if (must == null) "can't reach $goalShown%" else "must attend",
                        if (must == null) tones.danger.base else MaterialTheme.colorScheme.onSurface,
                        MaterialTheme.colorScheme.onSurfaceVariant,
                        Modifier.weight(1f).fillMaxHeight().background(MaterialTheme.colorScheme.surfaceContainer, connected(0, 2, outer, inner)).testTag("attendance.detail.calc.must"),
                    )
                    PlanCount(
                        "$canMiss",
                        "can miss",
                        tone.onSubtle,
                        tone.onSubtle,
                        Modifier.weight(1f).fillMaxHeight().background(tone.subtle, connected(1, 2, outer, inner)).testTag("attendance.detail.calc.miss"),
                    )
                }
                Row(Modifier.padding(top = Space.md), verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        listOfNotNull(
                            // Must-attend + can-miss add up to open, not left,
                            // so name both whenever they differ.
                            if (plan.unposted > 0) "$open $unit open · $left left · ${plan.unposted} not posted"
                            else "$left $unit left",
                            // Exact integer best from the counts (see
                            // Outlook.kt); null when nothing held or open.
                            plan.bestLabel?.let { "best $it" },
                        ).joinToString(" · "),
                        Modifier.weight(1f).testTag("attendance.detail.calc.left"),
                        style = MaterialTheme.typography.bodySmall.nums(),
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    if (must != null && open > 0) {
                        Button(
                            { attend = must; skip = canMiss; od = 0; picked = emptyList(); going = emptyList(); log("try", mapOf("attend" to "$must", "skip" to "$canMiss", "goal" to "$goalShown")) },
                            Modifier.testTag("attendance.detail.calc.try"),
                            variant = ButtonVariant.Tonal,
                        ) { Text("Try it") }
                    }
                }
            }
        }
    }
}

@Composable
private fun OpenStrip(open: Int, must: Int, tone: Tone, modifier: Modifier = Modifier) {
    val outline = tone.base.copy(alpha = 0.55f)
    val radius = AppTheme.shapes.cornerRadius(6.dp)
    Canvas(
        modifier.fillMaxWidth().height(22.dp).testTag("attendance.detail.calc.strip")
            // Open includes not-posted classes already held, so these are
            // not all "remaining" or still attendable.
            .semantics { contentDescription = "$must of $open open classes must count as attended" },
    ) {
        val gap = 3.dp.toPx()
        val r = CornerRadius(radius.toPx())
        val cell = (size.width - gap * (open - 1)) / open
        if (cell >= 6.dp.toPx()) {
            for (i in 0 until open) {
                // Filled cells run from the start edge (right in RTL).
                val x = if (layoutDirection == LayoutDirection.Rtl) size.width - (i + 1) * cell - i * gap else i * (cell + gap)
                if (i < must) {
                    drawRoundRect(tone.base, Offset(x, 0f), Size(cell, size.height), r)
                } else {
                    drawRoundRect(tone.subtle, Offset(x, 0f), Size(cell, size.height), r)
                    drawRoundRect(outline, Offset(x, 0f), Size(cell, size.height), r, style = Stroke(1.5.dp.toPx()))
                }
            }
        } else {
            val split = size.width * must / open
            drawRoundRect(tone.subtle, Offset.Zero, size, r)
            drawRoundRect(outline, Offset.Zero, size, r, style = Stroke(1.5.dp.toPx()))
            if (split > 0f) {
                val left = if (layoutDirection == LayoutDirection.Rtl) size.width - split else 0f
                drawRoundRect(tone.base, Offset(left, 0f), Size(split, size.height), r)
            }
        }
    }
}

@Composable
private fun PlanCount(value: String, label: String, color: Color, labelColor: Color, modifier: Modifier = Modifier) = Column(modifier.padding(horizontal = 14.dp, vertical = Space.md)) {
    Text(value, style = MaterialTheme.typography.headlineLargeEmphasized.nums(fontSize = 34.sp, fontWeight = FontWeight.W800, lineHeight = 36.sp), color = color)
    Text(label, style = MaterialTheme.typography.bodyMedium, fontWeight = FontWeight.Medium, color = labelColor)
}

@Composable
private fun MarkDays(days: List<PlanDay>, going: List<Int>, picked: List<Int>, goingClasses: Int, pickedClasses: Int, calendar: Boolean, onCalendar: (Boolean) -> Unit, onToggle: (Int) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val classes = days.associate { it.day to it.classes }
    val tones = AppTheme.tones
    val toneOf = { d: Int -> if (d in going) tones.success else if (d in picked) tones.danger else null }
    val chip = @Composable { d: Int, label: String ->
        val tone = toneOf(d)
        ChoiceChip(
            selected = tone != null,
            onClick = { onToggle(d) },
            label = label + if ((classes[d] ?: 0) > 1) " ×${classes[d]}" else "",
            modifier = Modifier.testTag("attendance.detail.calc.day.$d"),
            icon = tone?.let { if (d in going) Lucide.Check else Lucide.X },
        )
    }
    Row(Modifier.padding(top = 10.dp, bottom = Space.sm), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(
                listOfNotNull("attending $goingClasses".takeIf { goingClasses > 0 }, "missing $pickedClasses".takeIf { pickedClasses > 0 })
                    .joinToString(", ").replaceFirstChar { it.uppercase() }
                    // Marks on 0-class days count no classes, but they are still marks.
                    .ifEmpty { if (going.isNotEmpty() || picked.isNotEmpty()) "Marked days" else "Days you'll attend or miss" },
                style = MaterialTheme.typography.titleSmall,
            )
            // The week window starts at the first class day, which after
            // a break is not within 7 days of today.
            Text((if (calendar) "Every class day" else "Next class week") + " · tap to attend, again to miss", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
        }
        IconAction(
            if (calendar) Lucide.ChevronUp else Lucide.CalendarDays,
            { onCalendar(!calendar) },
            if (calendar) "Week" else "Calendar",
            Modifier.testTag("attendance.detail.calc.calendar"),
            kind = IconActionKind.Tonal,
        )
    }
    val first = days.first().day
    if (calendar) {
        PlanCalendar(
            days.map { it.day }, "attendance.detail.calc.day", toneOf, onToggle,
            labelOf = { d ->
                val n = classes[d] ?: 0
                listOfNotNull(
                    when (d) {
                        in going -> "attending"
                        in picked -> "missing"
                        else -> null
                    },
                    "$n classes".takeIf { n > 1 },
                ).joinToString(", ").ifEmpty { null }
            },
        ) { d, tone ->
            val n = classes[d] ?: 0
            if (n > 1) {
                Text(
                    "×$n",
                    Modifier.align(Alignment.TopEnd).padding(top = 4.dp, end = 5.dp),
                    style = MaterialTheme.typography.labelSmall.nums(fontSize = 9.sp, fontWeight = FontWeight.Bold),
                    color = tone?.onSubtle ?: scheme.onSurfaceVariant,
                )
            }
        }
        return
    }
    LazyRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        // Long: first + 7 wraps at Int.MAX_VALUE.
        items(days.filter { it.day.toLong() < first.toLong() + 7 }, key = { it.day }) { d -> chip(d.day, formatDay(d.day, "EEE d")) }
    }
    val later = (going + picked).distinct().filter { it.toLong() >= first.toLong() + 7 }.sorted()
    if (later.isNotEmpty()) {
        FlowRow(Modifier.padding(top = Space.sm), horizontalArrangement = Arrangement.spacedBy(6.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            Text("Also marked later:", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
            for (d in later) chip(d, formatDay(d, "EEE d MMM"))
        }
    }
}
