package mitaoemate.features.timetable

import androidx.compose.animation.core.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.drawscope.*
import mitaoemate.ui.Motion
import androidx.compose.ui.platform.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.background
import androidx.compose.material3.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.Lucide
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.ClassStatus
import mitaoemate.ui.AppTheme
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Tone
import mitaoemate.ui.clock
import mitaoemate.ui.compactMinutes
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.nums
import mitaoemate.ui.system.isReducedMotion

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun ClassItem(
    slot: ClassSlot,
    state: ClassState,
    shapes: ListItemShapes,
    record: AttendanceCourse?,
    minuteNow: Int?,
    labFat: Boolean,
    off: Boolean,
    lastClass: Boolean,
    clash: Boolean,
    note: String?,
    showPosted: Boolean,
    posted: ClassStatus?,
    first: Boolean,
    last: Boolean,
    h24: Boolean,
    onOpen: () -> Unit,
    gapAfter: Boolean = false,
    tag: String = classTag(slot),
    timeWidth: Dp = timeColumnWidth(h24),
) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val live = state == ClassState.Now
    val noteText = note?.takeIf { it.isNotBlank() }
    val muted = state == ClassState.Done && !showPosted || off || noteText != null
    val text = if (muted) scheme.onSurfaceVariant else scheme.onSurface
    val tone = if (labFat) tones.warning else if (slot.kind == ClassKind.LAB) tones.lab else tones.accentTone
    val rail = if (state == ClassState.Done) tones.accent else scheme.outlineVariant
    // Reduced motion: the elapsed fill steps with the minute instead of
    // animating, as the node below already does for its ping and pop.
    val reducedMotion = isReducedMotion()
    val throughFraction = if (live && minuteNow != null) {
        elapsedFraction(slot.start, slot.end, minuteNow)
    } else 0f
    val through = if (live && minuteNow != null && slot.end > slot.start && !reducedMotion) {
        animateFloatAsState(
            throughFraction,
            MaterialTheme.motionScheme.slowSpatialSpec(),
        ).value
    } else throughFraction
    val liveFill = tones.accentTone.subtle
    val liveProgress = tones.accent.copy(alpha = 0.16f)
    Row(
        Modifier
            .drawBehind {
                val top = if (first) NodeCentre.toPx() else 0f
                val bottom = if (last) NodeCentre.toPx() else size.height
                // Row mirrors in RTL (time column at the right); drawBehind x is physical.
                val railCentre = (timeWidth + RailGap + RailX).toPx()
                val railLeft = if (layoutDirection == LayoutDirection.Rtl) size.width - railCentre - 1.dp.toPx() else railCentre - 1.dp.toPx()
                drawRect(rail, Offset(railLeft, top), Size(2.dp.toPx(), (bottom - top).coerceAtLeast(0f)))
            }
            .then(if (gapAfter) Modifier.padding(bottom = ListItemDefaults.SegmentedGap) else Modifier),
    ) {
        Column(Modifier.width(timeWidth).padding(top = NodeTop)) {
            Text(clock(slot.start, h24), Modifier.fitDown(), maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelLargeEmphasized.nums(), color = text)
            Text(clock(slot.end, h24), Modifier.fitDown(), maxLines = 1, softWrap = false, style = MaterialTheme.typography.bodySmall.nums(), color = scheme.onSurfaceVariant)
            Countdown(state, slot, minuteNow, showPosted)
        }
        Node(state, Modifier.padding(start = RailGap, top = NodeTop, end = Rail - NodeSize + 6.dp))
        SegmentedListItem(
            onClick = onOpen,
            shapes = shapes,
            // Glow when the row's state rolls over (Next -> Now -> Done)
            // or attendance posts, instead of the fill swapping silently.
            modifier = Modifier.weight(1f)
                .flashOnChange(listOf(state, posted, showPosted), shapes.shape, tones.accent)
                .testTag(tag).then(
                if (live) Modifier.drawBehind {
                    val outline = shapes.shape.createOutline(size, layoutDirection, this)
                    drawOutline(outline, liveFill)
                    // Elapsed fill grows from the start edge (right in RTL).
                    if (layoutDirection == LayoutDirection.Rtl) {
                        clipRect(left = size.width * (1f - through)) { drawOutline(outline, liveProgress) }
                    } else {
                        clipRect(right = size.width * through) { drawOutline(outline, liveProgress) }
                    }
                } else Modifier,
            ),
            colors = ListItemDefaults.segmentedColors(containerColor = if (live) Color.Transparent else scheme.surfaceContainerLow),
            onLongClickLabel = null,
            supportingContent = {
                Column {
                    // The headline already carries the code when the name is blank (code-only ERP row).
                    if (slot.name.isNotBlank() && slot.code.isNotBlank()) {
                        Text(slot.code, maxLines = 1, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                    }
                    val attendance = record?.takeIf { !labFat }
                    if (attendance != null || showPosted || labFat || lastClass || clash || noteText != null) {
                        if (slot.name.isNotBlank() && slot.code.isNotBlank()) Spacer(Modifier.height(8.dp))
                        ClassTags(labFat = labFat, lastClass = lastClass, clash = clash, note = noteText) {
                            if (attendance != null) AttendancePill(attendance, Modifier.testTag("timetable.attendance"))
                            if (showPosted) when (posted) {
                                ClassStatus.PRESENT -> StatusChip("Present", tones.success)
                                ClassStatus.ON_DUTY -> StatusChip("On duty", tones.accentTone)
                                ClassStatus.ABSENT -> StatusChip("Absent", tones.danger)
                                ClassStatus.OTHER -> StatusChip("Marked", tones.accentTone)
                                null -> Text("Not posted", style = MaterialTheme.typography.labelMedium.nums(), color = scheme.onSurfaceVariant)
                            }
                        }
                    }
                }
            },
            trailingContent = if (slot.room.isBlank() && slot.block.isBlank()) null else ({ RoomBadge(slot.room, slot.block, tone, live, muted) }),
        ) {
            Text(slotTitle(slot), maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleSmallEmphasized, color = text)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun RoomBadge(room: String, block: String, tone: Tone, live: Boolean, muted: Boolean) {
    val scheme = MaterialTheme.colorScheme
    val ink = if (live) scheme.surface else if (muted) scheme.onSurfaceVariant else tone.onSubtle
    Column(
        Modifier
            .size(58.dp)
            .background(if (live) tone.base else if (muted) scheme.surfaceContainerHigh else tone.subtle, AppTheme.shapes.largeIncreased)
            .padding(horizontal = 5.dp)
            .testTag("timetable.location"),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (room.isNotBlank()) {
            Text(room, Modifier.fitDown(), maxLines = 1, softWrap = false, style = MaterialTheme.typography.titleSmallEmphasized.nums(fontWeight = FontWeight.W800), color = ink)
        }
        if (block.isNotBlank()) {
            Text(block, Modifier.fitDown(), maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelSmall, color = ink.copy(alpha = 0.85f))
        }
    }
}

private class NodeLatch(var last: ClassState) {
    var transitioned = false
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Node(state: ClassState, modifier: Modifier = Modifier) {
    val accent = AppTheme.tones.accent
    val onAccent = AppTheme.tones.onAccent
    val surface = MaterialTheme.colorScheme.surface
    val outline = MaterialTheme.colorScheme.outlineVariant
    // Reduced motion: static node, no infinite ping (as Skeleton does) and no pop either.
    val reduced = isReducedMotion()
    val ping = if (state == ClassState.Now && !reduced) {
        rememberInfiniteTransition("now").animateFloat(0f, 1f, infiniteRepeatable(tween(Motion.PULSE, easing = EaseOutQuint), RepeatMode.Restart), "ping").value
    } else 0f
    val latch = remember { NodeLatch(state) }
    if (reduced) {
        // Consume the transition silently so turning reduced motion off later
        // does not replay a stale pop.
        latch.last = state
        latch.transitioned = false
    } else if (state != latch.last) latch.transitioned = true
    val scaleMod = if (latch.transitioned && !reduced) {
        val pop = remember { Animatable(1f) }
        val spring = MaterialTheme.motionScheme.fastSpatialSpec<Float>()
        LaunchedEffect(state) {
            if (state == latch.last) return@LaunchedEffect
            latch.last = state
            pop.snapTo(0.4f)
            pop.animateTo(1f, spring)
        }
        Modifier.graphicsLayer { scaleX = pop.value; scaleY = pop.value }
    } else Modifier
    Box(
        modifier
            .size(NodeSize)
            .then(scaleMod)
            .then(if (state == ClassState.Now) Modifier.semantics { contentDescription = "Now" } else Modifier)
            .drawBehind {
                val r = size.minDimension / 2
                when (state) {
                    ClassState.Done -> drawCircle(accent, r)
                    ClassState.Now -> {
                        if (ping > 0f) drawCircle(accent.copy(alpha = 0.35f * (1f - ping)), r + 4.dp.toPx() + ping * 8.dp.toPx())
                        drawCircle(surface, r + 4.dp.toPx())
                        drawCircle(accent.copy(alpha = 0.28f), r + 4.dp.toPx())
                        drawCircle(accent, r)
                        drawCircle(onAccent, 3.dp.toPx())
                    }
                    ClassState.Next -> {
                        drawCircle(surface, r)
                        drawCircle(accent, r - 1.5.dp.toPx(), style = Stroke(3.dp.toPx()))
                    }
                    ClassState.Later -> {
                        drawCircle(surface, 6.dp.toPx())
                        drawCircle(outline, 5.dp.toPx(), style = Stroke(2.dp.toPx()))
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        if (state == ClassState.Done) Icon(Lucide.Check, "Done", Modifier.size(11.dp), tint = onAccent)
    }
}

@Composable
fun timeColumnWidth(h24: Boolean): Dp {
    val style = MaterialTheme.typography.labelLargeEmphasized.nums()
    val measurer = rememberTextMeasurer()
    return with(LocalDensity.current) { remember(h24, style, this) { measurer.measure(clock(23 * 60, h24), style).size.width.toDp() } }
}

internal val Rail = 22.dp
internal val RailGap = 6.dp
internal val RailX = 9.dp
private val NodeTop = 13.dp
private val NodeSize = 18.dp
private val NodeCentre = NodeTop + NodeSize / 2

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Countdown(state: ClassState, slot: ClassSlot, minuteNow: Int?, showPosted: Boolean) {
    val scheme = MaterialTheme.colorScheme
    // No space in "1h30m", so it shrinks less to the clock's width.
    fun span(m: Long) = compactMinutes(m.coerceIn(0, Int.MAX_VALUE.toLong()).toInt()).replace(" ", "")
    val (text, accent) = when {
        showPosted || state == ClassState.Done && minuteNow != null -> return
        state == ClassState.Now && minuteNow != null -> "${span(slot.end.toLong() - minuteNow)} left" to true
        state == ClassState.Next && minuteNow != null -> "in ${span(slot.start.toLong() - minuteNow)}" to true
        state == ClassState.Later && minuteNow != null -> "in ${span(slot.start.toLong() - minuteNow)}" to false
        slot.end <= slot.start -> return // no honest duration for a reversed/zero slot
        else -> span(slot.end.toLong() - slot.start) to false
    }
    Text(
        text,
        Modifier.padding(top = 4.dp).fitDown(),
        maxLines = 1,
        softWrap = false,
        style = (if (accent) MaterialTheme.typography.labelMediumEmphasized else MaterialTheme.typography.labelMedium).nums(),
        color = if (accent) scheme.primary else scheme.onSurfaceVariant,
    )
}

/**
 * Elapsed share of a slot at [minuteNow], 0..1. Float division:
 * the Long division this replaced truncated to 0 for the whole
 * class, so the live fill (and DayBar's) never moved.
 */
internal fun elapsedFraction(start: Int, end: Int, minuteNow: Int): Float =
    if (end > start) {
        ((minuteNow.toLong() - start).toFloat() / (end.toLong() - start).toFloat()).coerceIn(0f, 1f)
    } else {
        0f
    }
