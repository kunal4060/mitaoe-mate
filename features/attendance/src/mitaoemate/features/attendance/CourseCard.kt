package mitaoemate.features.attendance

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.center
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import androidx.graphics.shapes.Morph
import androidx.graphics.shapes.RoundedPolygon
import com.composables.icons.lucide.Ban
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.Lucide
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.ui.AppTheme
import mitaoemate.ui.KindChip
import mitaoemate.ui.RollingText
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.Tone
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.EXPRESSIVE_ID
import mitaoemate.ui.tappable

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CourseCard(
    course: AttendanceCourse,
    plan: AttendancePlan?,
    insights: Boolean,
    showSkipAdvice: Boolean,
    // ERP's Absent/OD columns for this course, from the bridge
    // seam (AttendanceSummary.kt); null until the FFI record lands
    // or when no row matches, and then no columns render — absent
    // is never derived from attended/total here.
    absentOd: CourseAbsentOdRecord? = null,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    // The card's primary numbers are ERP's own in both modes (printed
    // percent, attended/total), so only ERP's total decides "no
    // classes yet" here; calculated surfaces keep their own
    // no-counted-class reading (Standing.noClassesYet).
    val noClasses = course.total <= 0
    val standing = when {
        insights -> course.standing
        course.debarred -> Standing.Debarred
        noClasses -> Standing.NoClasses
        else -> Standing.Safe
    }
    val tone = when {
        insights -> standing.tone()
        course.debarred -> AppTheme.tones.danger
        noClasses -> Standing.NoClasses.tone()
        else -> AppTheme.tones.accentTone
    }
    val danger = course.debarred
    // The chip is what ERP's count allows right now; the outlook counts till the exam or the end.
    // With no classes left this semester there is nothing to skip or attend, so no chip.
    val advice = if (insights && plan?.semesterOver != true) course.advice(showSkipAdvice) else null
    val name = course.displayName
    // ERP's attended/total are the primary count in both modes; the
    // app's counted sessions (labs halved, unposted excluded) are a
    // labelled extra beside them, never a replacement figure.
    val attended = course.attended.coerceAtLeast(0)
    val held = course.total.coerceAtLeast(0)
    // The plan also counts classes held since ERP's last update; ERP's own gap until it loads.
    val unposted = if (insights) (plan?.unposted ?: course.sessionsUnposted).coerceAtLeast(0) else 0
    val percentLabel = course.percentLabel
    // The bar fills to the ERP-printed percent; no printed figure is
    // an empty bar under the "–", never a computed fill.
    val barPercent = course.reportedPercent ?: 0.0
    // The core's debar line names legacy exams ("Debarred for CAT-II");
    // map those names, but leave ERP's verbatim status exactly as printed.
    val debarLine = if (insights) course.debarLine?.let { examDisplayName(it) } else course.verbatimDebar
    // The Debarred pill replaces the advice pill below; the TalkBack
    // description must mirror that, not announce skip/attend advice
    // the card itself is not showing.
    val debarPill = danger && (insights || !debarLine.equals("Debarred", ignoreCase = true))
    val shape = AppTheme.shapes.extraLargeIncreased
    SectionCard(
        modifier.fillMaxWidth()
            .flashOnChange(attended to held, shape, tone.base)
            .tappable(onClick, name, Role.Button, pressedScale = 0.98f)
            .testTag("attendance.course.${course.key}")
            .semantics {
                contentDescription = listOfNotNull(
                    name,
                    // ERP can still report a percent beside a zero
                    // total: the badge shows it, so say it too instead
                    // of only "no classes yet".
                    when {
                        !noClasses -> "$percentLabel, $attended of $held attended"
                        percentLabel != "–" -> percentLabel
                        unposted == 0 -> "no classes yet"
                        else -> null
                    },
                    "$unposted not posted".takeIf { unposted > 0 },
                    // The Absent/OD columns below, said the same way:
                    // an unprinted OD is "not printed", never zero.
                    absentOd?.let { absentOdDescription(it) },
                    debarLine,
                    advice.takeUnless { debarPill },
                ).joinToString(", ")
            },
        shape = shape,
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(Space.md), verticalAlignment = Alignment.CenterVertically) {
            StandingBadge(standing, percentLabel, tone)
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                Text(name, style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis)
                Row(horizontalArrangement = Arrangement.spacedBy(Space.sm), verticalAlignment = Alignment.CenterVertically) {
                    KindChip(course.isLab)
                    // When the name join missed, the heading already is the code; don't repeat it.
                    course.code.trim().takeIf { it.isNotEmpty() && it != name }?.let {
                        Text(it, style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1)
                    }
                }
            }
        }
        AttendanceLine(barPercent, tone.base, Modifier.padding(top = Space.md, bottom = Space.sm), showThreshold = insights)
        Row(verticalAlignment = Alignment.CenterVertically) {
            val countStyle = MaterialTheme.typography.bodyMedium.nums()
            if (noClasses) {
                Text(if (unposted > 0) "$unposted not posted" else "No classes yet", Modifier.weight(1f), style = countStyle, color = scheme.onSurfaceVariant)
            } else {
                Row(Modifier.weight(1f)) {
                    RollingText("$attended", style = countStyle.copy(fontWeight = FontWeight.Bold), color = scheme.onSurface)
                    RollingText("/$held", style = countStyle, color = scheme.onSurfaceVariant)
                    // Labelled extras beside ERP's count: the app's
                    // counted lab sessions, and classes held but not
                    // posted yet (beside the count they belong with,
                    // not in the outlook).
                    // No counted session yet is no sessions figure, not "0/0 sessions".
                    val sessions = if (insights && course.isLab && course.countedHeld > 0) " · ${course.countedAttended}/${course.countedHeld} sessions" else ""
                    val rest = "$sessions${if (unposted > 0) " · $unposted not posted" else ""}"
                    if (rest.isNotEmpty()) Text(rest, style = countStyle, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (debarPill) AdvicePill("Debarred", tone, solid = true)
            // "Don't skip" on a safe course is a nudge, not an alarm: only the chip goes neutral.
            else advice?.let { AdvicePill(it, if (standing == Standing.Edge) Standing.NoClasses.tone() else tone) }
        }
        // ERP's Absent/OD columns verbatim under ERP's count, when
        // the bridge seam matched a row; OD unprinted reads "–".
        absentOd?.let { AbsentOdColumns(it, Modifier.padding(top = Space.md)) }
        debarLine?.let {
            Row(
                Modifier.padding(top = Space.md).fillMaxWidth().background(tone.subtle, AppTheme.shapes.tile).padding(horizontal = Space.md, vertical = 9.dp),
                horizontalArrangement = Arrangement.spacedBy(Space.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(if (course.debarred) Lucide.Ban else Lucide.Info, null, Modifier.size(16.dp), tint = tone.base)
                Text(it, style = MaterialTheme.typography.labelLarge.nums(), color = tone.onSubtle, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (insights) plan?.let { OutlookLine(course, it, showSkipAdvice, tone, Modifier.padding(top = Space.md)) }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun AdvicePill(label: String, tone: Tone, solid: Boolean = false) {
    val ink = if (solid) AppTheme.colors.card else tone.onSubtle
    Row(
        Modifier.background(if (solid) tone.base else tone.subtle, AppTheme.shapes.pill).padding(horizontal = Space.md, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (solid) {
            Icon(Lucide.Ban, null, Modifier.size(14.dp), tint = ink)
            Spacer(Modifier.width(Space.xs))
        }
        Text(label, style = MaterialTheme.typography.labelLargeEmphasized.nums(), color = ink, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

private class BadgeLatch(val polygon: RoundedPolygon, val label: String, val solid: Boolean) {
    var animated = false
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun StandingBadge(standing: Standing, label: String, tone: Tone) {
    val solid = standing == Standing.Debarred
    val targetFill = if (solid) tone.base else tone.subtle
    val targetInk = if (solid) AppTheme.colors.card else tone.onSubtle
    val design = AppTheme.design
    if (design.surface.id != EXPRESSIVE_ID) {
        val fill by animateColorAsState(targetFill, MaterialTheme.motionScheme.slowEffectsSpec())
        val ink by animateColorAsState(targetInk, MaterialTheme.motionScheme.slowEffectsSpec())
        val variant = when (standing) {
            Standing.Safe -> 0
            Standing.Edge -> 1
            Standing.Below, Standing.Debarred -> 2
            Standing.NoClasses -> 3
        }
        ThemeBadge(BadgeRole.Status, fill, Modifier.size(62.dp), variant = variant) {
            val style = MaterialTheme.typography.titleLargeEmphasized.nums(
                fontSize = when { label.length > 5 -> 13.sp; label.length > 3 -> 16.sp; else -> 19.sp },
                fontWeight = FontWeight.W800,
                letterSpacing = (-0.5).sp,
            )
            RollingText(label, style = style, color = ink)
        }
        return
    }
    val polygon = when (standing) {
        Standing.Safe -> MaterialShapes.Cookie9Sided
        Standing.Edge -> MaterialShapes.Sunny
        Standing.Below, Standing.Debarred -> MaterialShapes.Burst
        Standing.NoClasses -> MaterialShapes.Circle
    }
    val latch = remember { BadgeLatch(polygon, label, solid) }
    if (polygon != latch.polygon || label != latch.label || solid != latch.solid) latch.animated = true
    val fill: Color
    val ink: Color
    val badgeModifier: Modifier
    if (!latch.animated) {
        fill = targetFill
        ink = targetInk
        // drawWithCache takes only the cache-building lambda; fill and
        // polygon are captured by it, so a theme/tone change recomposes
        // with a new lambda and rebuilds the cached path in the new colour.
        badgeModifier = Modifier.size(62.dp).drawWithCache {
            val path = polygon.toComposePath().apply {
                transform(Matrix().apply { scale(size.width, size.height) })
                translate(size.center - getBounds().center)
            }
            onDrawBehind { drawPath(path, fill) }
        }
    } else {
        var morph by remember { mutableStateOf(Morph(latch.polygon, latch.polygon)) }
        var shown by remember { mutableStateOf(latch.polygon) }
        val progress = remember { Animatable(1f) }
        val spec = MaterialTheme.motionScheme.slowSpatialSpec<Float>()
        LaunchedEffect(polygon) {
            if (polygon == shown) return@LaunchedEffect
            morph = Morph(shown, polygon)
            shown = polygon
            progress.snapTo(0f)
            progress.animateTo(1f, spec)
        }
        val turn = remember { Animatable(0f) }
        val lastLabel = remember { arrayOf(latch.label) }
        LaunchedEffect(label) {
            if (label == lastLabel[0]) return@LaunchedEffect
            lastLabel[0] = label
            if (polygon != MaterialShapes.Cookie9Sided) return@LaunchedEffect
            turn.snapTo(-COOKIE_LOBE)
            turn.animateTo(0f, spec)
        }
        fill = animateColorAsState(targetFill, MaterialTheme.motionScheme.slowEffectsSpec()).value
        ink = animateColorAsState(targetInk, MaterialTheme.motionScheme.slowEffectsSpec()).value
        // As above, the lambda captures the current morph and animated
        // fill; recomposition with either changed rebuilds the cache,
        // while progress/turn are read in the draw phase below.
        badgeModifier = Modifier.size(62.dp).drawWithCache {
            val path = Path()
            val scale = Matrix().apply { scale(size.width, size.height) }
            onDrawBehind {
                morph.toComposePath(progress.value.coerceIn(0f, 1f), path)
                path.transform(scale)
                path.translate(size.center - path.getBounds().center)
                rotate(turn.value) { drawPath(path, fill) }
            }
        }
    }
    Box(badgeModifier, Alignment.Center) {
        val style = MaterialTheme.typography.titleLargeEmphasized.nums(fontSize = when { label.length > 5 -> 13.sp; label.length > 3 -> 16.sp; else -> 19.sp }, fontWeight = FontWeight.W800, letterSpacing = (-0.5).sp)
        RollingText(label, style = style, color = ink)
    }
}

/** One lobe of [MaterialShapes.Cookie9Sided]: turning by it lands on the same outline. */
private const val COOKIE_LOBE = 360f / 9

private fun RoundedPolygon.toComposePath(path: Path = Path()): Path {
    path.rewind()
    val cubics = this.cubics
    if (cubics.isNotEmpty()) {
        path.moveTo(cubics[0].anchor0X, cubics[0].anchor0Y)
        for (i in cubics.indices) {
            val c = cubics[i]
            path.cubicTo(c.control0X, c.control0Y, c.control1X, c.control1Y, c.anchor1X, c.anchor1Y)
        }
        path.close()
    }
    return path
}

private fun Morph.toComposePath(progress: Float, path: Path = Path()): Path {
    path.rewind()
    var first = true
    forEachCubic(progress) { cubic ->
        if (first) {
            path.moveTo(cubic.anchor0X, cubic.anchor0Y)
            first = false
        }
        path.cubicTo(
            cubic.control0X,
            cubic.control0Y,
            cubic.control1X,
            cubic.control1Y,
            cubic.anchor1X,
            cubic.anchor1Y,
        )
    }
    if (!first) path.close()
    return path
}
