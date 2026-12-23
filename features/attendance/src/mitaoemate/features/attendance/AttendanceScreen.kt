package mitaoemate.features.attendance

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Matrix
import androidx.compose.ui.graphics.Outline
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.graphics.shapes.Morph
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.KindChip
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.RollingText
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.EXPRESSIVE_ID
import mitaoemate.ui.system.isReducedMotion
import mitaoemate.ui.tappable

/**
 * The attendance screen on the clean bridge record: ERP's overall
 * summary boxes verbatim above the course rows, each row showing
 * the ERP-printed percent as the badge figure, Present/Total and
 * Absent/OD exactly as printed (unprinted OD is "–", never 0).
 *
 * No standing, skip or attend verdict is derived here: MITAOE's
 * attendance threshold and OD-counting rule are unmeasured, so
 * the record's planner verdicts are null and the screen says so
 * once, instead of planning against an assumed target. When a
 * verdict does arrive it renders as-is. The Vitap cookie badge
 * and progress line therefore carry no standing colour, shape
 * change or threshold tick either: accent for a printed percent,
 * neutral circle when ERP printed none — colouring against an
 * unconfirmed line would be the same guessed verdict in paint.
 */
@Composable
internal fun AttendanceScreen(record: AttendanceRecord, demo: Boolean) {
    val bridge = record.toBridgeRecord()
    Column(Modifier.fillMaxSize().testTag("screen.attendance")) {
        if (demo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (record.courses.isEmpty() && record.summaryTotal == 0u) {
            // Scrollable like PageScaffold's own empty state, so the
            // pull-to-refresh the message promises actually engages
            // (a non-scrollable child gives the pull nothing to pull).
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                // The per-page semester row rides even the empty
                // state: "no attendance yet" is about the current
                // semester, and the disabled selector says so.
                AttendanceSemesterRow(
                    attendanceSemesterChoice(record, demo),
                    Modifier.padding(start = Space.sm, end = Space.sm, bottom = Space.md),
                )
                EmptyView(
                    Lucide.ClipboardList,
                    "No attendance yet",
                    Modifier.testTag("attendance.empty"),
                    message = "No attendance came back from ERP for this semester yet. Pull down to check again.",
                )
            }
            return
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("attendance.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                top = Space.xs,
                end = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            item("semester") {
                // Per-page semester choice, where the ERP has it:
                // current-only and disabled until the Attendance
                // Details dropdown request is captured
                // (AttendanceSemester.kt) — never a global picker.
                AttendanceSemesterRow(
                    attendanceSemesterChoice(record, demo),
                    Modifier.animateItem(placementSpec = null),
                )
            }
            item("summary") {
                OverallSummaryCard(bridge.summary, Modifier.animateItem(placementSpec = null))
            }
            if (record.courses.any { it.skippable == null && it.classesNeeded == null }) {
                item("planner-unknown") {
                    Text(
                        "Skip/attend advice isn't shown: MITAOE's attendance threshold and OD counting rule aren't confirmed yet, so the app won't plan against a guessed target. The figures above are ERP's own.",
                        Modifier
                            .animateItem(placementSpec = null)
                            .fillMaxWidth()
                            .padding(horizontal = Space.xs)
                            .testTag("attendance.planner_unknown"),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
            }
            // Index in the key: ERP can print two rows sharing code,
            // type and component (Shape B has no component at all),
            // and duplicate LazyColumn keys crash the screen.
            itemsIndexed(
                record.courses,
                key = { index, course ->
                    "$index-${course.courseCode}-${course.courseType}-${course.component.orEmpty()}"
                },
            ) { _, course ->
                CourseRow(course, Modifier.animateItem(placementSpec = null))
            }
            item("updated") { UpdatedFooter(Modifier.animateItem(placementSpec = null)) }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun CourseRow(course: AttendanceCourseRecord, modifier: Modifier = Modifier) {
    val openDetail = LocalOpenDetail.current
    // The detail item is the raw ERP course code, no prefix: it is
    // the ATTENDANCE_DETAIL watch key. A blank code has no history
    // to open, so that row is not clickable and shows no chevron.
    val tappable = course.courseCode.isNotBlank()
    // The badge figure is always the ERP-printed percent; absent
    // (or drifted out of range) reads "–", never the computed
    // figure in its place.
    val percent = course.erpPercent?.toDouble()?.takeIf { it.isFinite() && it in 0.0..100.0 }
    SectionCard(
        modifier
            .fillMaxWidth()
            // Vitap course card (§4.1): outline glow when the counts move,
            // press scale 0.98 with haptic. SectionCard(onClick) is a raw
            // clickable (ripple only), so the press rides tappable like
            // MarksCard, at Vitap CourseCard's pressedScale 0.98.
            .flashOnChange(
                listOf(course.classesPresent, course.classesTotal, course.classesAbsent, course.classesOd, percent),
                AppTheme.shapes.extraLargeIncreased,
                AppTheme.tones.accentTone.base,
            )
            .tappable(
                if (tappable) ({ openDetail.open(course.courseCode, course.courseName) }) else null,
                course.courseName.ifBlank { course.courseCode },
                Role.Button,
                haptic = true,
                pressedScale = 0.98f,
            )
            .testTag("attendance.course.${course.courseCode}"),
        shape = AppTheme.shapes.extraLargeIncreased,
    ) {
        Row(
            Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(Space.md),
            verticalAlignment = Alignment.Top,
        ) {
            PercentBadge(course.courseCode, percent)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                Row(verticalAlignment = Alignment.Top) {
                    Text(
                        course.courseName.ifBlank { course.courseCode },
                        Modifier.weight(1f),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (tappable) {
                        Icon(
                            Lucide.ChevronRight.autoMirrored(),
                            null,
                            Modifier
                                .padding(start = Space.xs, top = 2.dp)
                                .size(20.dp)
                                .testTag("attendance.course.${course.courseCode}.chevron"),
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                KindAndMetaRow(course)
                AttendanceLine(percent)
                CountsRow(course)
            }
        }
        if (!course.countsAddUp) {
            Text(
                "ERP's counts for this course don't add up — shown as printed.",
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.mismatch"),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        plannerLine(course)?.let { line ->
            StatusChip(
                line,
                AppTheme.tones.accentTone,
                Modifier.padding(top = Space.sm).testTag("attendance.course.${course.courseCode}.planner"),
            )
        }
    }
}

/**
 * The Vitap signature (DESIGN-AUDIT §4.1): a 62dp cookie badge
 * (BadgeRole.Status) holding the ERP percent, tone.subtle fill
 * with tone.onSubtle ink, titleLargeEmphasized W800 at 19sp —
 * 16sp once the label passes 3 chars, as Vitap does for "100%".
 * ERP prints two decimals where Vitap prints integers, so a
 * 7-char label ("100.00%") steps down once more to stay inside
 * the cookie instead of spilling over its edge. No standing
 * variant or success/warning/danger tone: MITAOE's threshold is
 * unconfirmed, so a printed percent is accent Cookie9 (variant
 * 0) and an unprinted one the neutral Circle (variant 3) — the
 * NoClasses silhouette, saying "no figure", not "below the line".
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PercentBadge(courseCode: String, percent: Double?) {
    val tone = if (percent == null) neutralTone else AppTheme.tones.accentTone
    val label = erpPercentLabel(percent)
    val motion = MaterialTheme.motionScheme
    // Vitap badge motion (§4.1): fill/ink ease with slowEffects instead of
    // snapping when a percent appears or clears.
    val fill by animateColorAsState(tone.subtle, motion.slowEffectsSpec(), label = "badge.fill")
    val ink by animateColorAsState(tone.onSubtle, motion.slowEffectsSpec(), label = "badge.ink")
    val text: @Composable () -> Unit = {
        RollingText(
            label,
            style = MaterialTheme.typography.titleLargeEmphasized.nums(
                fontSize = when {
                    label.length <= 3 -> 19.sp
                    label.length <= 6 -> 16.sp
                    else -> 13.sp
                },
                fontWeight = FontWeight.W800,
                letterSpacing = (-0.5).sp,
            ),
            color = ink,
        )
    }
    val design = AppTheme.design
    // Polygon morph is the Expressive silhouette's motion; themed packs
    // draw their own badge (pixel, glass, …) and keep it. A near-zero
    // corner scale asked for square badges, so it keeps ThemeBadge too.
    if (design.surface.id != EXPRESSIVE_ID || design.config.cornerScale <= 0.05f) {
        ThemeBadge(
            role = BadgeRole.Status,
            fill = fill,
            modifier = Modifier.size(62.dp).testTag("attendance.course.$courseCode.badge"),
            variant = if (percent == null) 3 else 0,
        ) { text() }
        return
    }
    // Morph Circle <-> Cookie9 on slowSpatial when the figure appears or
    // clears; while it stays a cookie, a label change rotates the badge
    // one lobe (40°) under the still text, as Vitap does.
    val reduced = isReducedMotion()
    val morphProgress by animateFloatAsState(
        if (percent == null) 0f else 1f,
        motion.slowSpatialSpec(),
        label = "badge.morph",
    )
    var lobe by remember { mutableFloatStateOf(0f) }
    var lastLabel by remember { mutableStateOf(label) }
    LaunchedEffect(label, percent == null, reduced) {
        if (label != lastLabel && percent != null && !reduced) lobe += 40f
        lastLabel = label
    }
    val rotation by animateFloatAsState(lobe, motion.slowSpatialSpec(), label = "badge.lobe")
    Box(
        Modifier.size(62.dp).testTag("attendance.course.$courseCode.badge"),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            Modifier
                .size(62.dp)
                .graphicsLayer { rotationZ = rotation }
                .background(fill, BadgeMorphShape(morphProgress)),
        )
        text()
    }
}

/** Circle (no figure) to Cookie9 (printed percent), the §4.1 badge pair. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
private val badgeMorph by lazy { Morph(MaterialShapes.Circle, MaterialShapes.Cookie9Sided) }

private class BadgeMorphShape(private val progress: Float) : Shape {
    override fun createOutline(size: Size, layoutDirection: LayoutDirection, density: Density): Outline {
        // The spatial spring overshoots 0..1; Morph is only defined inside
        // it, so clamp instead of extrapolating the polygon.
        val path = Path()
        var first = true
        badgeMorph.forEachCubic(progress.coerceIn(0f, 1f)) { cubic ->
            if (first) {
                path.moveTo(cubic.anchor0X, cubic.anchor0Y)
                first = false
            }
            path.cubicTo(
                cubic.control0X, cubic.control0Y,
                cubic.control1X, cubic.control1Y,
                cubic.anchor1X, cubic.anchor1Y,
            )
        }
        if (!first) path.close()
        path.transform(Matrix().apply { scale(size.width, size.height) })
        return Outline.Generic(path)
    }
}

/**
 * KindChip + code, as on the Vitap card. The chip is only the
 * Theory/Lab pair KindChip can say; any other ERP course type
 * rides verbatim on a neutral chip rather than being renamed
 * "Theory". Component and faculty follow the code where ERP
 * printed them, one ellipsised line as before.
 */
@Composable
private fun KindAndMetaRow(course: AttendanceCourseRecord) {
    val type = course.courseType.trim()
    val meta = listOfNotNull(
        course.courseCode.takeIf { it.isNotBlank() && it != course.courseName },
        course.component?.takeIf { it.isNotBlank() },
        course.facultyName?.takeIf { it.isNotBlank() },
    ).joinToString(" · ")
    if (type.isEmpty() && meta.isEmpty()) return
    Row(
        horizontalArrangement = Arrangement.spacedBy(Space.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        when {
            type.contains("lab", ignoreCase = true) -> KindChip(lab = true)
            type.contains("theory", ignoreCase = true) -> KindChip(lab = false)
            type.isNotEmpty() -> StatusChip(type, neutralTone)
        }
        if (meta.isNotEmpty()) {
            Text(
                meta,
                Modifier.weight(1f),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

/**
 * The attendance progress line under the title: the ERP percent
 * as a filled track in the badge's accent, empty when ERP
 * printed no percent. No threshold tick — Vitap's 75% tick
 * marks a confirmed rule, and MITAOE's is not confirmed yet.
 * Decorative next to the badge figure, so it carries no
 * semantics of its own (an unprinted percent must not read
 * back as 0% progress).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AttendanceLine(percent: Double?) {
    // The fill eases to a refreshed percent (slowSpatial, as MarksBar
    // grows) instead of snapping while the badge digits roll.
    val progress by animateFloatAsState(
        percent?.let { (it / 100.0).toFloat() } ?: 0f,
        MaterialTheme.motionScheme.slowSpatialSpec(),
        label = "attendance.line",
    )
    AppTheme.design.controls.ProgressTrack(
        progress = progress,
        color = AppTheme.tones.accentTone.base,
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 2.dp)
            .clearAndSetSemantics { },
        height = 8.dp,
        trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
        haloColor = AppTheme.colors.card,
    )
}

/**
 * Attended/held and Absent/OD on one compact line, figures
 * exactly as ERP printed them — Absent is ERP's column, never
 * total − present, and an unprinted OD stays "–", never 0.
 * FlowRow so a large font scale wraps the Absent/OD half to a
 * second line instead of ellipsising a figure away. The
 * Absent/OD half keeps the old columns' testTag and TalkBack
 * line (the dash said out loud as unprinted).
 */
@Composable
private fun CountsRow(course: AttendanceCourseRecord) {
    val absentOd = CourseAbsentOdRecord(
        courseCode = course.courseCode,
        courseType = course.courseType,
        absent = course.classesAbsent.coerceAtMost(Int.MAX_VALUE.toUInt()).toInt(),
        od = course.classesOd?.coerceAtMost(Int.MAX_VALUE.toUInt())?.toInt(),
    )
    FlowRow(
        Modifier.fillMaxWidth().padding(top = 2.dp),
        horizontalArrangement = Arrangement.spacedBy(Space.xs),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        itemVerticalAlignment = Alignment.CenterVertically,
    ) {
        // Trailing separator on the first half, so the line reads
        // "18/24 present · Absent 4 · OD –" and a wrap leaves the
        // dot at the end of the first line, never leading the next.
        Row(verticalAlignment = Alignment.CenterVertically) {
            RollingText(
                "${course.classesPresent}",
                style = MaterialTheme.typography.bodySmall.nums(fontWeight = FontWeight.Bold),
                color = MaterialTheme.colorScheme.onSurface,
            )
            RollingText(
                "/${course.classesTotal} present ·",
                style = MaterialTheme.typography.bodySmall.nums(),
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Text(
            absentOdCells(absentOd).joinToString(" · ") { "${it.label} ${it.value}" },
            Modifier
                .testTag("attendance.course.absent_od")
                .clearAndSetSemantics { contentDescription = absentOdDescription(absentOd) },
            style = MaterialTheme.typography.bodySmall.nums(fontWeight = FontWeight.SemiBold),
            color = MaterialTheme.colorScheme.onSurface,
            maxLines = 1,
        )
    }
}

/**
 * The planner verdict line, only when the record actually carries
 * one. Null verdicts (unmeasured rule) render nothing here — the
 * screen's one planner-unknown note covers them.
 */
internal fun plannerLine(course: AttendanceCourseRecord): String? = when {
    course.classesNeeded != null && course.classesNeeded > 0u ->
        "Attend ${course.classesNeeded} in a row to reach the threshold"
    course.skippable != null && course.skippable > 0u ->
        "Can skip ${course.skippable}"
    course.skippable == 0u && course.classesNeeded == 0u -> "Don't skip"
    else -> null
}
