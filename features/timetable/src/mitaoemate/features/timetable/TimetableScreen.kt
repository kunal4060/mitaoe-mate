package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.DayClass
import mitaoemate.core.TimetableDay
import mitaoemate.data.istDay
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.connected
import mitaoemate.ui.is24Hour
import mitaoemate.ui.isoWeekday
import mitaoemate.ui.mondayOf
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow
import mitaoemate.ui.system.SurfaceRole

/**
 * The timetable as the Vitap Mate agenda, through the copied
 * [AgendaView] components already in this module: [WeekStrip] over
 * a paged single day ([DayHeading] + [DayBar], the 28dp-radius
 * FocusCard/DaySummary/FreeDayCard hero, then the rail/node class
 * rows with gap rows, per-row countdown and the animated live
 * progress fill). The bridge record is a weekly pattern, so the
 * adapter below lays it over this week and next — two weeks, so
 * Sunday evening can still page to Monday — and nothing further:
 * ERP prints no calendar, so no holiday/exam mark, no attendance,
 * no posted state and no last-class claim is invented
 * (insights are forced off in [AgendaView], which gates exactly
 * those surfaces). ERP also prints no room, faculty or
 * theory/lab kind: room/faculty stay blank (every copied surface
 * hides blank room/faculty) and the sheet is told not to print a
 * kind. Slots ERP gave no usable weekday/time cannot sit on the
 * rail without inventing a time, so they list verbatim under the
 * agenda instead of being dropped. "Now" is IST, as ERP prints
 * its times.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun TimetableScreen(record: TimetableRecord, demo: Boolean) {
    Column(Modifier.fillMaxSize().testTag("screen.timetable")) {
        if (demo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (record.slots.isEmpty()) {
            // Empty slots do not prove the student is unregistered or
            // ERP has no classes (ERP's Today's table can be empty
            // while its Class table is filled), so say only what came
            // back. Centred and scrollable, so the pull-to-refresh
            // the message promises actually engages.
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                EmptyView(
                    Lucide.CalendarX,
                    "No timetable yet",
                    Modifier.testTag("timetable.empty"),
                    message = "No classes came back from ERP for this semester yet. Pull down to check again.",
                )
            }
            return
        }
        // Minute tick: Now/Next roll over on the minute boundary and
        // at IST midnight, without a pull-to-refresh. The hero
        // countdown reaching zero bumps the refresh key so the
        // agenda flips state on the second, as in Vitap Mate.
        var nowRefresh by remember { mutableIntStateOf(0) }
        val now = rememberNow(refreshKey = nowRefresh)
        val today = istDay(now.value)
        val days = remember(record, today) { agendaDays(record, today) }
        val unplaced = remember(record) { record.slots.filter { !it.placeable() } }
        val h24 = is24Hour()
        var selectedDay by rememberSaveable { mutableIntStateOf(isoWeekday(today)) }
        var selectedWeek by rememberSaveable { mutableIntStateOf(0) }
        var sheet by remember { mutableStateOf<DayClass?>(null) }
        if (days.isEmpty()) {
            // Every slot is unplaceable: an agenda of empty days
            // would claim "No classes", so list what ERP printed.
            LazyColumn(
                Modifier.fillMaxSize().testTag("timetable.list"),
                contentPadding = PaddingValues(
                    start = Space.sm,
                    end = Space.sm,
                    top = Space.sm,
                    bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
                ),
            ) {
                item(key = "unplaced") { Column(Modifier.animateItem(placementSpec = null)) { UnplacedSection(unplaced) } }
            }
            return
        }
        AgendaView(
            days = days,
            attendance = emptyList(),
            selectedWeek = selectedWeek,
            selectedDay = selectedDay,
            onSelect = { week, day, _ ->
                selectedWeek = week
                selectedDay = day
            },
            onOpen = { c, _ -> sheet = c },
            now = now,
            h24 = h24,
            modifier = Modifier.weight(1f).testTag("timetable.agenda"),
            onBoundary = { nowRefresh++ },
            // No calendar/attendance/posted source in the bridge
            // record: keep every insights-gated claim off.
            insightsOverride = false,
        )
        if (unplaced.isNotEmpty()) {
            Column(
                Modifier
                    .fillMaxWidth()
                    .heightIn(max = 220.dp)
                    .verticalScroll(rememberScrollState())
                    .padding(horizontal = Space.sm),
            ) {
                UnplacedSection(unplaced)
                Spacer(Modifier.height(LocalContentPadding.current.calculateBottomPadding() + Space.md))
            }
        }
        sheet?.let { c ->
            ClassSheet(
                slot = c.slot,
                record = null,
                labFat = false,
                h24 = h24,
                showAttendance = false,
                // ERP prints no theory/lab kind; never label one.
                showKind = false,
                onDismiss = { sheet = null },
            )
        }
    }
}

/** A slot the agenda rail can place: a known weekday and a real span inside the day. */
internal fun TimetableSlotRecord.placeable(): Boolean {
    val start = startMin?.toInt() ?: return false
    val end = endMin?.toInt() ?: return false
    return weekdayIndex(weekday) in 1..7 && start in 0 until 24 * 60 && end in 1..24 * 60 && end > start
}

/**
 * Weekly bridge slots laid over the week containing [today] and
 * the next, as the [TimetableDay]s [AgendaView] pages through.
 * Empty when no slot is placeable. Absent stays absent: blank
 * room/block/faculty, no slot label dressed up as a slot code, no
 * credits, no calendar mark/title/papers, nothing posted.
 * [ClassKind.THEORY] is the model's required filler only — it is
 * never printed (sheet `showKind = false`, no kind chip in the
 * rows) and only picks the neutral accent tone.
 */
internal fun agendaDays(record: TimetableRecord, today: Int, weeks: Int = 2): List<TimetableDay> {
    val placed = record.slots.filter { it.placeable() }
    if (placed.isEmpty()) return emptyList()
    val monday = mondayOf(today)
    return (0 until weeks * 7).map { offset ->
        val date = monday + offset
        val iso = isoWeekday(date)
        val classes = placed
            .filter { weekdayIndex(it.weekday) == iso }
            .sortedBy { it.startMin!!.toInt() }
            .map { slot ->
                DayClass(
                    slot = ClassSlot(
                        day = iso - 1,
                        start = slot.startMin!!.toInt(),
                        end = slot.endMin!!.toInt(),
                        code = slot.courseCode,
                        name = slot.courseName.orEmpty(),
                        kind = ClassKind.THEORY,
                        room = "",
                        block = "",
                        slot = "",
                        faculty = "",
                        credits = null,
                    ),
                    state = ClassDay.HELD,
                    lastClass = false,
                    posted = null,
                )
            }
        TimetableDay(
            day = date,
            classes = classes,
            mark = null,
            title = null,
            named = false,
            isLabFat = false,
            holdsTheory = false,
            lastClassDay = false,
            papers = emptyList(),
            classDaysLeft = 0,
            upcomingExam = null,
        )
    }
}

/**
 * Slots ERP printed without a usable weekday/time, verbatim: the
 * weekday and slot label as printed over the course, in the same
 * connected rows (16sp titleSmallEmphasized title) as the agenda.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun UnplacedSection(slots: List<TimetableSlotRecord>) {
    if (slots.isEmpty()) return
    val scheme = MaterialTheme.colorScheme
    val design = AppTheme.design
    Column(Modifier.fillMaxWidth().testTag("timetable.unplaced")) {
        SectionTitle("No time from ERP", "${slots.size} ${if (slots.size == 1) "class" else "classes"}")
        Column(verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            slots.forEachIndexed { index, slot ->
                design.surface.Container(
                    role = SurfaceRole.Card,
                    modifier = Modifier.fillMaxWidth(),
                    shape = design.surface.containerShape(
                        SurfaceRole.Card,
                        connected(
                            index,
                            slots.size,
                            AppTheme.shapes.cornerRadius(22.dp),
                            AppTheme.shapes.cornerRadius(6.dp),
                            vertical = true,
                        ),
                    ),
                    fill = scheme.surfaceContainerLow,
                    borderColor = null,
                    onClick = null,
                    padding = PaddingValues(horizontal = Space.lg, vertical = Space.md),
                ) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(
                                slotTitle(slot),
                                style = MaterialTheme.typography.titleSmallEmphasized,
                                color = scheme.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            if (!slot.courseName.isNullOrBlank() && slot.courseCode.isNotBlank()) {
                                Spacer(Modifier.height(2.dp))
                                Text(
                                    slot.courseCode,
                                    style = MaterialTheme.typography.bodySmall.nums(),
                                    color = scheme.onSurfaceVariant,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        Spacer(Modifier.width(Space.sm))
                        Text(
                            listOf(slot.weekday, slot.slotLabel)
                                .map { it.trim() }
                                .filter { it.isNotEmpty() }
                                .distinct()
                                .joinToString(" · "),
                            style = MaterialTheme.typography.bodySmall.nums(),
                            color = scheme.onSurfaceVariant,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

private fun slotTitle(slot: TimetableSlotRecord): String =
    slot.courseName?.takeIf { it.isNotBlank() } ?: slot.courseCode

/**
 * Today/next over the weekly slots. A slot only places in the week
 * when its weekday label is one the bridge prints (`Mon`…`Sun`) and
 * it carries a start minute; unplaceable slots still list below but
 * never become a guessed Now/Next.
 */
internal data class TodayNext(
    val todaySlots: List<TimetableSlotRecord>,
    /** Under way right now (start ≤ now < end), earliest first. */
    val current: TimetableSlotRecord?,
    /** Next class to start, wrapping up to the same weekday next week. */
    val next: TimetableSlotRecord?,
    /** 0 = today, 1 = tomorrow, …, 7 = same weekday next week. */
    val nextDayOffset: Int,
    /** Every timed class today has ended. */
    val todayDone: Boolean,
)

internal fun todayAndNext(
    slots: List<TimetableSlotRecord>,
    todayIso: Int,
    minuteNow: Int,
): TodayNext {
    val placed = slots.filter { weekdayIndex(it.weekday) in 1..7 }
    val todaySlots = placed
        .filter { weekdayIndex(it.weekday) == todayIso }
        .sortedBy { it.startMin?.toInt() ?: Int.MAX_VALUE }
    val current = todaySlots
        .filter { slot ->
            val start = slot.startMin?.toInt()
            val end = slot.endMin?.toInt()
            start != null && end != null && start <= minuteNow && minuteNow < end
        }
        .minByOrNull { it.startMin!!.toInt() }
    var next: TimetableSlotRecord? = null
    var nextDayOffset = 0
    for (offset in 0..7) {
        val weekday = (todayIso - 1 + offset) % 7 + 1
        next = placed
            .filter { slot ->
                val start = slot.startMin?.toInt()
                weekdayIndex(slot.weekday) == weekday && start != null &&
                    (offset > 0 || start > minuteNow)
            }
            .minByOrNull { it.startMin!!.toInt() }
        if (next != null) {
            nextDayOffset = offset
            break
        }
    }
    val timedToday = todaySlots.filter { it.startMin != null }
    val todayDone = timedToday.isNotEmpty() && current == null &&
        timedToday.all { (it.endMin?.toInt() ?: it.startMin!!.toInt()) <= minuteNow }
    return TodayNext(todaySlots, current, next, nextDayOffset, todayDone)
}

/** `Mon`→1 … `Sun`→7 (ISO); anything else sorts after the week. */
internal fun weekdayIndex(weekday: String): Int = when (weekday.trim()) {
    "Mon" -> 1
    "Tue" -> 2
    "Wed" -> 3
    "Thu" -> 4
    "Fri" -> 5
    "Sat" -> 6
    "Sun" -> 7
    else -> 8
}

/** `09:00–10:00` from parsed minutes, else the ERP slot label verbatim. */
internal fun slotTime(slot: TimetableSlotRecord): String {
    val start = slot.startMin ?: return slot.slotLabel
    val end = slot.endMin ?: return clock(start)
    return "${clock(start)}–${clock(end)}"
}

private fun clock(minutes: UShort): String {
    val total = minutes.toInt()
    return "%02d:%02d".format(total / 60, total % 60)
}

