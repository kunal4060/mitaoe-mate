package mitaoemate.features.timetable

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.layout.*
import androidx.compose.ui.platform.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.*
import mitaoemate.observability.trace
import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.TriangleAlert
import kotlin.math.floor
import mitaoemate.core.CalendarMark
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.DayClass
import mitaoemate.core.TimetableDay
import mitaoemate.data.Settings
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.ui.AppTheme
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.PressScale
import mitaoemate.ui.clock
import mitaoemate.ui.dayOfMonth
import mitaoemate.ui.isoWeekday
import mitaoemate.ui.nums

private val GUTTER = 32.dp
private val HEADER = 60.dp
private val NOTE = 14.dp
private val HOUR = 80.dp
private val MIN_DAY = 108.dp
private val GRID_TOP = 10.dp
private val MIN_BLOCK = 30.dp
private val DAY_NAMES = listOf("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")

/** Minutes a block visually occupies at minimum: [MIN_BLOCK] at [HOUR] per hour is 22.5. */
internal const val MIN_OCCUPANCY_MINUTES = 23

/** Geometry never trusts ERP minutes outside a day; block text still shows the raw times. */
private fun gridMinute(minute: Int): Int = minute.coerceIn(0, 24 * 60)

// entry is the class as it falls on the displayed date (null for a bare weekly-template slot),
// so a tap opens that date's class, not the same weekday in another week.
internal class Block(val slot: ClassSlot, val column: Int, val entry: DayClass?) {
    val labFat: Boolean get() = entry?.state == ClassDay.LAB_FAT
    val off: Boolean get() = entry?.state == ClassDay.OFF
}

/**
 * The blocks for each displayed column. A column with a date shows that date's classes
 * exactly as the agenda lists them: a date that follows another weekday's order shows
 * that weekday's classes in its own column, a date whose order has no classes at all
 * (a working Saturday following a class-free Monday) shows none, and a class the date
 * does not list never reappears from the template as if it met. Mapping the date's own
 * entries also keeps identical duplicate slots apart, where matching template slots
 * back to the first equal entry gave every duplicate the first one's state. With no
 * date for a column (a short window) the bare weekly template shows.
 */
internal fun weeklyBlocks(slots: List<ClassSlot>, days: List<Int>, dates: List<TimetableDay>?): List<Block> =
    days.flatMapIndexed { col, day ->
        val classes = dates?.getOrNull(day - 1)?.classes
        if (classes != null) {
            classes.map { Block(it.slot, col, it) }
        } else {
            slots.filter { it.day + 1 == day }.map { Block(it, col, null) }
        }
    }

/**
 * The grid's hour range: whole hours covering every displayed block, so a block outside
 * the weekly template's hours (a shifted or make-up class) is never clipped above the
 * first hour line. Falls back to the template when nothing is displayed, then to 9-10.
 */
internal fun weeklyGridRange(displayed: List<ClassSlot>, fallback: List<ClassSlot>): Pair<Int, Int> {
    val ranged = displayed.ifEmpty { fallback }
    val start = gridMinute(ranged.minOfOrNull { it.start } ?: 9 * 60).coerceAtMost(23 * 60) / 60 * 60
    val end = maxOf(start + 60, (gridMinute(ranged.maxOfOrNull { it.end } ?: start + 60) + 59) / 60 * 60)
    return start to end
}

/**
 * A day header's note and whether it is an exam note: an exam day whose calendar
 * title is missing or blank still says "Exam" (it used to show no note at all, or
 * a blank note row), and the header colours exam notes as warnings, not success.
 */
internal fun weeklyDayNote(mark: CalendarMark?, title: String?): Pair<String, Boolean>? = when (mark) {
    CalendarMark.HOLIDAY -> "Holiday" to false
    CalendarMark.NO_CLASSES -> "No class" to false
    CalendarMark.EXAM -> (title?.takeIf { it.isNotBlank() } ?: "Exam") to true
    else -> null
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WeeklyGrid(
    classDays: List<Int>,
    slots: List<ClassSlot>,
    window: List<TimetableDay>?,
    now: State<Long>,
    h24: Boolean,
    onOpen: (DayClass) -> Unit,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    // The clash badge is a calculated insight, gated as in the agenda and focus card;
    // clashing classes still split into lanes either way, so none hides another.
    val insights = Settings.current.calculatedInsights
    // Keyed on [now]: a caller swapping the state object must not leave today (and the
    // live set below) reading the old one while the now line reads the new one.
    val today by remember(now) { derivedStateOf { istDay(now.value) } }
    // On Sundays the grid shows the coming week, since the current one is over. A short window
    // (fewer than 7 days, or no coming week yet on a Sunday) just leaves the missing dates null.
    val dates = window?.drop(if (isoWeekday(today) == 7) 7 else 0)?.take(7)
    // Today only has a column when the displayed week contains it: on a Sunday that week is
    // next week's, so its Sunday column is next Sunday, not today (0 = no today column).
    val weekday = weeklyTodayWeekday(today, dates?.map { it.day })
    // A working day that follows another day's order (a Saturday on Monday's timetable) gets a
    // column of its own, with that day's classes.
    val days = remember(classDays, dates) {
        (classDays.filter { it in 1..7 } + dates?.mapIndexedNotNull { i, d -> if (d.classes.any { it.slot.day != i }) i + 1 else null }.orEmpty()).distinct().sorted()
    }.ifEmpty { listOf(if (weekday in 1..7) weekday else 1) }
    val todayIndex = days.indexOf(weekday)
    val blocks = remember(slots, days, dates) { weeklyBlocks(slots, days, dates) }
    // The displayed blocks set the hour range, not just the template: a shifted day's
    // classes are not necessarily among this column's own slots.
    val (start, end) = remember(blocks, slots) { weeklyGridRange(blocks.map { it.slot }, slots) }
    val gridHeight = HOUR * (maxOf(60, end - start) / 60f)
    fun yOf(minute: Int): Dp = HOUR * ((gridMinute(minute) - start) / 60f)
    // ERP allows clashing classes (same day and start), so column+start is not a unique key and
    // Compose crashes on the duplicate. Key on the whole slot, with an occurrence count for
    // slots that are identical in every field.
    val blockKeys = remember(blocks) {
        val seen = mutableMapOf<List<Any?>, Int>()
        blocks.map { b ->
            val identity = listOf<Any?>(
                b.column, b.slot.day, b.slot.start, b.slot.end, b.slot.code, b.slot.name,
                b.slot.room, b.slot.block, b.slot.faculty, b.slot.kind, b.slot.slot,
            )
            val occurrence = seen.getOrElse(identity) { 0 }
            seen[identity] = occurrence + 1
            identity + occurrence
        }
    }
    // Clashing classes split their column into side-by-side lanes instead of stacking
    // full-width, where the later block would hide the earlier one and swallow its taps.
    val spans = remember(blocks) {
        // Geometry clamps to the day; the clash test keeps the raw ERP times, as the agenda's does.
        blocks.map { WeeklySpan(it.column, gridMinute(it.slot.start), gridMinute(it.slot.end), off = it.off, rawStart = it.slot.start, rawEnd = it.slot.end) }
    }
    val lanes = remember(spans) { weeklyLanes(spans) }
    // A minimum-height block ending at the grid's last hour hangs below it; reserve exactly
    // that much scroll room so it is not clipped at maximum scroll.
    val bottomSlack = remember(spans, end) { weeklyGridSlackDp(spans, end) }
    // The class under way changes a few times a day; only then do blocks recompose. Live is
    // tracked by block index, not slot equality: an identical slot on another day is not live,
    // and every clashing class under way now is. A class that does not meet on the displayed
    // date (holiday, exam, theory on a Lab FAT day) is never live, as in the agenda.
    val liveBlocks: Set<Int> by remember(blocks, todayIndex, now) {
        derivedStateOf<Set<Int>> {
            val m = istMinute(now.value)
            if (todayIndex < 0) {
                emptySet<Int>()
            } else {
                blocks.indices.filterTo(mutableSetOf<Int>()) {
                    blocks[it].column == todayIndex && !blocks[it].off && blocks[it].slot.start <= m && blocks[it].slot.end > m
                }
            }
        }
    }
    val notes = if (dates == null) emptyMap() else days.associateWith { d ->
        dates.getOrNull(d - 1)?.let { date -> weeklyDayNote(date.mark, date.title) }
    }.filterValues { it != null }
    val headerHeight = HEADER + if (notes.isEmpty()) 0.dp else NOTE
    val bottom = LocalContentPadding.current.calculateBottomPadding()

    val topRadius = AppTheme.shapes.cornerRadius(24.dp)
    Card(
        modifier.fillMaxSize().padding(start = 4.dp, top = 4.dp, end = 4.dp),
        shape = RoundedCornerShape(topStart = topRadius, topEnd = topRadius, bottomStart = 0.dp, bottomEnd = 0.dp),
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerLow),
    ) {
        BoxWithConstraints(Modifier.fillMaxSize().padding(end = 4.dp)) {
            // A many-way clash widens every column (the grid scrolls) so lanes stay tappable
            // instead of shrinking to slivers inside a fixed 108.dp column.
            val maxLanes = lanes.maxOfOrNull { it.lanes } ?: 1
            val dayWidth = max(weeklyMinDayWidth(maxLanes), (maxWidth - GUTTER) / days.size)
            val gridWidth = dayWidth * days.size
            val viewport = maxWidth - GUTTER
            val density = LocalDensity.current
            val horizontal = rememberScrollState(
                with(density) {
                    if (todayIndex < 0) 0 else (dayWidth * todayIndex - (viewport - dayWidth) / 2).coerceIn(0.dp, max(0.dp, gridWidth - viewport)).roundToPx()
                },
            )
            val vertical = rememberScrollState(
                with(density) {
                    // Read without snapshot observation so the grid doesn't recompose every minute.
                    val m = istMinute(Snapshot.withoutReadObservation { now.value })
                    if (todayIndex >= 0 && m in start..end) max(0.dp, yOf(m) - HOUR).roundToPx() else 0
                },
            )
            val line = scheme.outlineVariant
            // ScrollState value is px from the start edge (right in RTL) and the
            // header row anchors at Alignment.Start, so mirroring the grid means
            // the header shifts physically right as value grows, not left.
            val rtl = LocalLayoutDirection.current == LayoutDirection.Rtl
            Column(Modifier.fillMaxSize()) {
                Row(Modifier.fillMaxWidth().height(headerHeight)) {
                    Spacer(Modifier.width(GUTTER))
                    Box(Modifier.weight(1f).fillMaxHeight().clipToBounds()) {
                        Row(
                            Modifier
                                .wrapContentWidth(Alignment.Start, unbounded = true)
                                .width(gridWidth)
                                .fillMaxHeight()
                                .offset { IntOffset(if (rtl) horizontal.value else -horizontal.value, 0) },
                        ) {
                            for (day in days) {
                                DayHeader(
                                    name = DAY_NAMES[day - 1],
                                    date = dates?.getOrNull(day - 1)?.day,
                                    isToday = day == weekday,
                                    // Only classes that meet on that date count; a holiday
                                    // column still shows the template, but holds none.
                                    count = blocks.count { it.column == days.indexOf(day) && !it.off },
                                    // An empty note keeps every header aligned when one day has a note.
                                    note = if (notes.isEmpty()) null else notes[day]?.first ?: "",
                                    noteExam = notes[day]?.second == true,
                                    modifier = Modifier.width(dayWidth).fillMaxHeight(),
                                )
                            }
                        }
                    }
                }
                Box(Modifier.fillMaxWidth().height(1.dp).background(line))
                Row(Modifier.fillMaxWidth().weight(1f).verticalScroll(vertical).padding(top = GRID_TOP, bottom = bottom + 12.dp)) {
                    HourLabels(start, end, h24, ::yOf, if (todayIndex >= 0) now else null, Modifier.width(GUTTER).height(gridHeight + bottomSlack))
                    val todayRadius = AppTheme.shapes.cornerRadius(12.dp)
                    Box(Modifier.weight(1f).horizontalScroll(horizontal)) {
                        Layout(
                            content = {
                                blocks.forEachIndexed { i, b ->
                                    key(blockKeys[i]) {
                                        // Column+lane in the tag: a clash shares day+start, and a shifted
                                        // day repeats another column's slot, so classTag alone collides.
                                        GridBlock(b.slot, b.labFat, live = i in liveBlocks, clash = insights && lanes[i].clash, off = b.off, narrow = lanes[i].lanes > 1, height = blockHeight(b.slot, ::yOf), h24 = h24, dayLabel = DAY_NAMES[days[b.column] - 1] + (dates?.getOrNull(days[b.column] - 1)?.day?.let { " ${dayOfMonth(it)}" } ?: ""), tag = "${classTag(b.slot)}.${b.column}.${lanes[i].lane}") {
                                            onOpen(b.entry ?: DayClass(b.slot, ClassDay.HELD, false, null))
                                        }
                                    }
                                }
                            },
                            modifier = Modifier
                                .size(gridWidth, gridHeight + bottomSlack)
                                .drawBehind {
                                    trace("timetable.weekly.draw") {
                                        if (todayIndex >= 0) {
                                            // Canvas x is physical; the header Row mirrors in RTL
                                            // (Monday at the right), so the column must too.
                                            drawRoundRect(
                                                scheme.surfaceContainerHigh,
                                                Offset(weeklyPhysicalLeft(dayWidth * todayIndex, dayWidth, gridWidth, rtl).toPx(), 0f),
                                                Size(dayWidth.toPx(), gridHeight.toPx()),
                                                CornerRadius(todayRadius.toPx()),
                                            )
                                        }
                                        for (m in start..end step 60) drawRect(line, Offset(0f, yOf(m).toPx()), Size(size.width, 1.dp.toPx()))
                                        val m = istMinute(now.value)
                                        if (todayIndex >= 0 && m in start..end) drawRect(scheme.outline, Offset(0f, yOf(m).toPx() - 0.5.dp.toPx()), Size(size.width, 1.dp.toPx()))
                                    }
                                }
                                .drawWithContent {
                                    drawContent()
                                    val m = istMinute(now.value)
                                    if (todayIndex < 0 || m !in start..end) return@drawWithContent
                                    val y = yOf(m).toPx()
                                    val x = weeklyPhysicalLeft(dayWidth * todayIndex, dayWidth, gridWidth, rtl).toPx()
                                    val dot = 8.dp.toPx()
                                    // The dot sits on the column's start edge: left in LTR,
                                    // right in RTL, with the line running from it across.
                                    val dotCentre = if (rtl) x + dayWidth.toPx() - dot / 2 else x + dot / 2
                                    drawCircle(scheme.primary, dot / 2, Offset(dotCentre, y))
                                    drawRoundRect(scheme.primary, Offset(if (rtl) x else x + dot / 2, y - 1.dp.toPx()), Size(dayWidth.toPx() - dot / 2, 2.dp.toPx()), CornerRadius(1.dp.toPx()))
                                },
                        ) { measurables, constraints ->
                            trace("timetable.weekly.layout") {
                                // One lane is the old full column width; clashing lanes share it
                                // with a 2.dp gutter, so every block stays visible and tappable.
                                val placeables = measurables.mapIndexed { i, m ->
                                    m.measure(Constraints.fixed(weeklyLaneWidth(dayWidth, lanes[i].lanes).roundToPx(), blockHeight(blocks[i].slot, ::yOf).roundToPx()))
                                }
                                layout(constraints.maxWidth, constraints.maxHeight) {
                                    placeables.forEachIndexed { i, p ->
                                        val b = blocks[i]
                                        val lane = lanes[i]
                                        val width = weeklyLaneWidth(dayWidth, lane.lanes)
                                        // Beyond the widening cap lanes pile at the column edge
                                        // rather than spilling into the next day.
                                        val logicalX = (dayWidth * b.column + 2.dp + (width + 2.dp) * lane.lane)
                                            .coerceAtMost(dayWidth * (b.column + 1) - 2.dp - width)
                                        // place() is physical, the header Row is not: mirror
                                        // in RTL or Monday's blocks sit under Sunday's header.
                                        val x = weeklyPhysicalLeft(logicalX, width, gridWidth, rtl)
                                        p.place(x.roundToPx(), (yOf(b.slot.start) + 1.5.dp).roundToPx())
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun blockHeight(slot: ClassSlot, yOf: (Int) -> Dp): Dp = max(MIN_BLOCK, yOf(slot.end) - yOf(slot.start) - 3.dp)

/**
 * Narrowest column that keeps lanes near 36.dp, widening only up to six lanes; a wider
 * pile-up than that shrinks inside the capped column instead of scrolling without bound.
 */
internal fun weeklyMinDayWidth(maxLanes: Int): Dp =
    max(MIN_DAY, 38.dp * maxLanes.coerceIn(1, 6) + 2.dp)

/** Lane width inside [dayWidth], floored at 1.dp so an extreme pile-up cannot measure negative. */
internal fun weeklyLaneWidth(dayWidth: Dp, lanes: Int): Dp =
    max(1.dp, (dayWidth - 4.dp - 2.dp * (lanes.coerceAtLeast(1) - 1)) / lanes.coerceAtLeast(1))

/**
 * Physical left edge of a block/highlight whose logical (start-relative) left is
 * [logicalLeft]: unchanged in LTR, mirrored inside [gridWidth] in RTL, where the
 * header Row lays Monday at the right but `place()` and canvas x stay physical.
 */
internal fun weeklyPhysicalLeft(logicalLeft: Dp, width: Dp, gridWidth: Dp, rtl: Boolean): Dp =
    if (rtl) gridWidth - logicalLeft - width else logicalLeft

/** Which text lines a grid block shows; see [gridBlockLines]. */
internal data class GridBlockLines(val room: Boolean, val time: Boolean, val nameLines: Int)

/**
 * The lines that fit a block of [height] at [fontScale], in priority order code, time,
 * room, name. Line heights are the styles' (code 12sp at 1.35, room 11.5sp at 1.35,
 * time 10sp at 1.3, name 10sp at 12sp leading) plus 9.dp of vertical padding. Without
 * this a short class (30.dp minimum height) or a large font scale measured the room
 * and time lines into the space left under the code and sliced them mid-glyph, and
 * the name lines were budgeted at fontScale 1 whatever the system setting. A hidden
 * room also suppresses the name: the room is the actionable line.
 */
internal fun gridBlockLines(height: Dp, fontScale: Float, hasRoom: Boolean): GridBlockLines {
    val fs = if (fontScale.isFinite() && fontScale > 0f) fontScale else 1f
    val available = height.value - 9f
    val code = 16.2f * fs
    val roomLine = 15.5f * fs
    val timeLine = 13f * fs
    val room = hasRoom && code + roomLine + timeLine <= available
    val time = code + timeLine <= available
    val used = code + (if (room) roomLine else 0f) + (if (time) timeLine else 0f)
    val nameLines = if (hasRoom && !room) {
        0
    } else {
        floor((available - used - 2f) / (12f * fs)).toInt().coerceAtLeast(0)
    }
    return GridBlockLines(room, time, nameLines)
}

/**
 * What TalkBack reads for one block. The merged clickable swallows the visible text,
 * so the label itself must carry the day (headers are separate nodes), the end time,
 * lab/Lab FAT and live state, not just the name, start and room.
 */
internal fun gridBlockSemanticsLabel(dayLabel: String, slot: ClassSlot, labFat: Boolean, live: Boolean, clash: Boolean, off: Boolean, h24: Boolean): String =
    listOfNotNull(
        dayLabel.takeIf { it.isNotBlank() },
        // ERP rows can be code-only: a blank name must not leave the label nameless.
        slot.name.ifBlank { slot.code }.takeIf { it.isNotBlank() },
        when {
            labFat -> "lab fat"
            slot.kind == ClassKind.LAB -> "lab"
            else -> null
        },
        "${clock(slot.start, h24)} to ${clock(slot.end, h24)}",
        // A block-only location is still the location: say it, as the agenda does.
        slot.room.takeIf { it.isNotBlank() }?.let { "room $it" }
            ?: slot.block.takeIf { it.isNotBlank() },
        "now".takeIf { live },
        "clash".takeIf { clash },
        "not held".takeIf { off },
    ).joinToString(", ")

/**
 * Scroll room below the last hour line: the usual 8.dp, or however far a minimum-height
 * block ending at [gridEnd] hangs past it (31.5.dp for a zero-length span there).
 */
internal fun weeklyGridSlackDp(spans: List<WeeklySpan>, gridEnd: Int): Dp =
    spans.fold(8.dp) { slack, span ->
        val height = max(MIN_BLOCK, HOUR * ((span.end - span.start) / 60f) - 3.dp)
        max(slack, HOUR * ((span.start - gridEnd) / 60f) + 1.5.dp + height)
    }

/**
 * A block's column and time span, the input to [weeklyLanes]. [start]/[end] are clamped
 * to the day for geometry; [rawStart]/[rawEnd] are the ERP minutes the clash test uses,
 * so an out-of-day time badges exactly as the agenda's raw-time test badges it instead
 * of collapsing onto midnight. [off] is a class that does not meet on the displayed
 * date: it still takes a lane (the template stays readable), but it cannot clash,
 * matching the agenda, which only tests classes that meet.
 */
internal data class WeeklySpan(
    val column: Int,
    val start: Int,
    val end: Int,
    val off: Boolean = false,
    val rawStart: Int = start,
    val rawEnd: Int = end,
)

/** Where a block sits across its column: [lane] of [lanes] side-by-side lanes. */
internal data class WeeklyLane(val lane: Int, val lanes: Int, val clash: Boolean)

/**
 * Splits clashing classes into side-by-side lanes within each column, in input order.
 * Lane occupancy runs to at least [MIN_OCCUPANCY_MINUTES] past the start, because a
 * shorter (or zero-length) class still renders [MIN_BLOCK] tall and would otherwise
 * overlap the next full-width block and swallow its taps. The clash flag itself matches
 * the agenda's raw-time test over classes that meet, so merely touching or short classes
 * split lanes without being badged as a clash, and an off class (holiday, Lab FAT theory)
 * never clashes with a class that does meet. A lane is reused once its occupancy ends, and a chain of
 * overlaps (A clashes B, B clashes C) shares one lane count even where A and C only touch.
 */
internal fun weeklyLanes(spans: List<WeeklySpan>): List<WeeklyLane> {
    fun occupancyEnd(span: WeeklySpan): Int = maxOf(span.end, span.start + MIN_OCCUPANCY_MINUTES)
    val laneOf = IntArray(spans.size)
    val lanesOf = IntArray(spans.size) { 1 }
    spans.indices.groupBy { spans[it].column }.values.forEach { column ->
        // Longer class first at the same start, so it takes the left lane.
        val sorted = column.sortedWith(compareBy({ spans[it].start }, { -occupancyEnd(spans[it]) }, { it }))
        var cluster = mutableListOf<Int>()
        var clusterEnd = Int.MIN_VALUE
        val laneEnds = mutableListOf<Int>()
        fun flush() {
            cluster.forEach { lanesOf[it] = laneEnds.size }
            cluster = mutableListOf()
            laneEnds.clear()
            clusterEnd = Int.MIN_VALUE
        }
        for (i in sorted) {
            val span = spans[i]
            val occupiedUntil = occupancyEnd(span)
            if (cluster.isNotEmpty() && span.start >= clusterEnd) flush()
            val free = laneEnds.indexOfFirst { it <= span.start }
            val lane = if (free >= 0) free else laneEnds.size
            if (lane == laneEnds.size) laneEnds.add(occupiedUntil) else laneEnds[lane] = occupiedUntil
            laneOf[i] = lane
            cluster.add(i)
            clusterEnd = maxOf(clusterEnd, occupiedUntil)
        }
        flush()
    }
    return spans.mapIndexed { i, span ->
        WeeklyLane(
            lane = laneOf[i],
            lanes = lanesOf[i],
            clash = !span.off && spans.indices.any { j ->
                j != i && !spans[j].off && spans[j].column == span.column &&
                    span.rawStart < spans[j].rawEnd && spans[j].rawStart < span.rawEnd
            },
        )
    }
}

/**
 * Weekday (1 = Monday .. 7 = Sunday) of today's column in the displayed week, or 0 when today
 * is not in that week — on a Sunday the grid displays the coming week, whose Sunday column is
 * next Sunday, not today.
 */
internal fun weeklyTodayWeekday(today: Int, displayedDays: List<Int>?): Int =
    if (displayedDays?.contains(today) == true) isoWeekday(today) else 0

@Composable
private fun HourLabels(start: Int, end: Int, h24: Boolean, yOf: (Int) -> Dp, now: State<Long>?, modifier: Modifier) = Box(modifier) {
    val style = MaterialTheme.typography.labelSmall.nums()
    val color = MaterialTheme.colorScheme.onSurfaceVariant
    for (m in start..end step 60) {
        val h = if (h24) m / 60 else (m / 60 % 12).let { if (it == 0) 12 else it }
        Text("$h", Modifier.width(GUTTER - 8.dp).offset(y = yOf(m) - 7.dp), textAlign = TextAlign.End, style = style, color = color)
    }
    if (now != null) NowTime(now, start, end, h24, yOf)
}

/** "10:26" in a primary pill at the now line. Recomposes alone, once a minute, not the grid. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun NowTime(now: State<Long>, start: Int, end: Int, h24: Boolean, yOf: (Int) -> Dp) {
    val minute by remember(now) { derivedStateOf { istMinute(now.value) } }
    if (minute !in start..end) return
    val scheme = MaterialTheme.colorScheme
    Box(
        Modifier.width(GUTTER - 2.dp).layout { measurable, constraints ->
            val p = measurable.measure(constraints)
            layout(p.width, p.height) { p.place(0, yOf(minute).roundToPx() - p.height / 2) }
        },
        contentAlignment = Alignment.CenterEnd,
    ) {
        Text(
            clock(minute, h24).substringBefore(' '),
            Modifier.background(scheme.primary, AppTheme.shapes.pill).padding(horizontal = 3.dp, vertical = 1.dp).fitDown(),
            maxLines = 1,
            softWrap = false,
            style = MaterialTheme.typography.labelSmallEmphasized.nums(fontSize = 9.5.sp),
            color = scheme.onPrimary,
        )
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DayHeader(name: String, date: Int?, isToday: Boolean, count: Int, note: String?, noteExam: Boolean, modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    Column(
        modifier.clearAndSetSemantics {
            // Today is a filled pill visually; say it, or TalkBack cannot tell which
            // column is today.
            val classes = if (count == 1) "1 class" else "$count classes"
            contentDescription = "$name${date?.let { " ${dayOfMonth(it)}" }.orEmpty()}${if (isToday) ", today" else ""}, ${if (note.isNullOrEmpty()) classes else note}"
        },
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(name, style = MaterialTheme.typography.labelMedium, color = if (isToday) scheme.primary else scheme.onSurfaceVariant)
        if (date != null) {
            Spacer(Modifier.height(2.dp))
            Box(Modifier.size(30.dp).then(if (isToday) Modifier.background(scheme.primary, AppTheme.shapes.pill) else Modifier), Alignment.Center) {
                Text("${dayOfMonth(date)}", style = MaterialTheme.typography.titleSmallEmphasized.nums(), color = if (isToday) scheme.onPrimary else scheme.onSurface)
            }
        }
        if (note != null) {
            // An exam note is a warning, not a success: it used to render in the
            // same green as "Holiday".
            val noteColor = if (noteExam) AppTheme.tones.warning.onSubtle else AppTheme.tones.success.onSubtle
            Text(note, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelSmall, color = noteColor)
        }
    }
}

/**
 * One class in the grid: the kind's quiet fill (opaque, so grid lines don't show through),
 * solid while live. A class that does not meet on the displayed date is washed out and
 * muted, as in the agenda, so it never reads as held at a glance.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun GridBlock(slot: ClassSlot, labFat: Boolean, live: Boolean, clash: Boolean, off: Boolean, narrow: Boolean, height: Dp, h24: Boolean, dayLabel: String, tag: String, onPress: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val isLab = slot.kind == ClassKind.LAB
    val tone = if (labFat) tones.warning else if (isLab) tones.lab else tones.accentTone
    val fill = if (live) tone.base else if (off) tone.subtle.copy(alpha = 0.45f) else tone.subtle
    val ink = if (live) scheme.surface else if (off) scheme.onSurfaceVariant else scheme.onSurface
    val accent = if (live) scheme.surface else if (off) scheme.onSurfaceVariant else tone.onSubtle
    val muted = if (live) scheme.surface else scheme.onSurfaceVariant
    // A block-only location takes the room line, as in the agenda's badge.
    val location = slot.room.ifBlank { slot.block }
    val lines = gridBlockLines(height, LocalDensity.current.fontScale, location.isNotBlank())
    fun short(m: Int) = clock(m, h24).substringBefore(' ')
    val blockRadius = AppTheme.shapes.cornerRadius(14.dp)
    PressScale(
        onPress,
        Modifier.fillMaxSize().testTag(tag),
        semanticsLabel = gridBlockSemanticsLabel(dayLabel, slot, labFat, live, clash, off, h24),
        scale = 0.95f,
    ) {
        Box(
            Modifier
                .fillMaxSize()
                .drawBehind { drawRoundRect(fill, cornerRadius = CornerRadius(blockRadius.toPx())) },
        ) {
            Column(
                Modifier
                    .fillMaxSize()
                    // A lane-narrow block (clash or short class) tightens its start padding.
                    .padding(start = if (narrow) 6.dp else 9.dp, top = 5.dp, end = 4.dp, bottom = 4.dp),
            ) {
                val small = MaterialTheme.typography.labelSmall.nums(fontSize = 10.sp)
                // A blank code must not leave the block nameless: the name (or
                // "Class") takes the headline, as slotTitle reads elsewhere, and
                // the name line below then stays off instead of repeating it.
                val headline = slot.code.ifBlank { slotTitle(slot) }
                // End room on the code line only, so it never runs under the clash badge.
                Text(headline, Modifier.then(if (clash) Modifier.padding(end = 12.dp) else Modifier).fitDown(), maxLines = 1, softWrap = false, style = MaterialTheme.typography.labelMediumEmphasized.nums(fontSize = 12.sp), color = ink)
                if (lines.room) {
                    Text(location, maxLines = 1, overflow = TextOverflow.Clip, style = MaterialTheme.typography.labelMediumEmphasized.nums(fontSize = 11.5.sp), color = accent)
                }
                if (lines.time) {
                    Row(Modifier.fitDown(), verticalAlignment = Alignment.CenterVertically) {
                        if (labFat) {
                            Text("LAB FAT ", style = small, color = accent)
                        } else if (isLab) {
                            Icon(Lucide.FlaskConical, null, Modifier.size(10.dp), tint = if (live) scheme.surface else if (off) scheme.onSurfaceVariant else tone.base)
                            Spacer(Modifier.width(2.dp))
                        }
                        Text("${short(slot.start)}–${short(slot.end)}", style = small, color = muted)
                    }
                }
                if (lines.nameLines > 0 && slot.code.isNotBlank() && slot.name.isNotBlank()) {
                    Spacer(Modifier.height(2.dp))
                    Text(slot.name, maxLines = lines.nameLines, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelSmall.copy(fontSize = 10.sp, lineHeight = 12.sp), color = muted)
                }
            }
            // Same danger alert as the agenda's Clash chip, shrunk to a corner badge: a full
            // chip would not fit a lane. The semantics label above carries the word.
            if (clash) {
                Icon(
                    Lucide.TriangleAlert,
                    null,
                    Modifier.align(Alignment.TopEnd).padding(top = 4.dp, end = 4.dp).size(12.dp),
                    tint = if (live) scheme.surface else tones.danger.base,
                )
            }
        }
    }
}
