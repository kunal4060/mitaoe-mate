package mitaoemate.features.timetable

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarX
import com.composables.icons.lucide.Lucide
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.connected
import mitaoemate.ui.heroCookie
import mitaoemate.ui.isoWeekday
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow
import mitaoemate.ui.system.SurfaceRole

/**
 * The timetable on the clean bridge record, laid out as the Vitap
 * Mate agenda (docs/DESIGN-AUDIT.md §5, §4.4, §2.4): a hero
 * Today card (accent-subtle fill, extraLarge 24dp corners,
 * heroCookie watermark — the FocusCard pattern) over the weekly
 * slots grouped by weekday Mon→Sun, each day a SectionTitle over
 * connected class-row cards with a tabular time column. The rich
 * legacy components (FocusCard, ClassItem, WeekStrip, DayHeading)
 * take the legacy `ClassSlot`/`AgendaDay` model — room, block,
 * faculty, theory/lab kind, attendance, dated pager state — none
 * of which the bridge record carries, so they cannot be reused
 * here without inventing that data; RoomTile/ClassTags likewise
 * stay absent. ERP prints no room and no kind, and absent stays
 * absent: a row shows the course name when the Course Registered
 * join filled it, else the course code as printed. "Now" is IST,
 * as ERP prints its times.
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
            // back.
            Column(Modifier.testTag("timetable.empty")) {
                EmptyView(
                    Lucide.CalendarX,
                    "No timetable yet",
                    message = "No classes came back from ERP for this semester yet. Pull down to check again.",
                )
            }
            return
        }
        // Minute tick: Now/Next roll over on the minute boundary and
        // at IST midnight, without a pull-to-refresh.
        val nowMs by rememberNow()
        val todayIso = isoWeekday(istDay(nowMs))
        val minuteNow = istMinute(nowMs)
        val todayNext = todayAndNext(record.slots, todayIso, minuteNow)
        val byWeekday = record.slots
            .sortedWith(compareBy({ weekdayIndex(it.weekday) }, { it.startMin?.toInt() ?: Int.MAX_VALUE }))
            .groupBy { it.weekday }
        LazyColumn(
            // §2.4: lists pad Space.sm (8dp) horizontally, item gap
            // Space.md (12dp); bottom clears the floating nav bar.
            contentPadding = PaddingValues(
                start = Space.sm,
                end = Space.sm,
                top = Space.sm,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
            verticalArrangement = Arrangement.spacedBy(Space.md),
        ) {
            item(key = "today") { TodayCard(todayIso, minuteNow, todayNext) }
            for ((weekday, slots) in byWeekday) {
                // One item per day: the heading plus its connected
                // row group (hairline SegmentedGap between rows, as
                // ClassItem groups them), so the 12dp list gap falls
                // between day sections, not inside a group. The day
                // key is unique — groupBy collapses duplicate
                // weekdays — and rows are not lazy items, so ERP
                // printing the same slot+course twice cannot crash
                // the list on a duplicate content key.
                item(key = "day-$weekday") {
                    Column {
                        SectionTitle(
                            if (weekdayIndex(weekday) == todayIso) {
                                "${weekdayName(weekday)} · Today"
                            } else {
                                weekdayName(weekday)
                            },
                            when (slots.size) {
                                1 -> "1 class"
                                else -> "${slots.size} classes"
                            },
                        )
                        Column(
                            verticalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap),
                        ) {
                            slots.forEachIndexed { index, slot ->
                                SlotRow(
                                    slot = slot,
                                    index = index,
                                    count = slots.size,
                                    state = slotState(slot, todayIso, minuteNow, todayNext),
                                )
                            }
                        }
                    }
                }
            }
        }
    }
}

/** Where a row sits against now: live, the next to start, done today, or plain. */
private enum class SlotState { Now, Next, Done, Later }

/**
 * Row state from the same today/next judgement the hero card
 * prints. Current/next are matched by identity — [todayAndNext]
 * filters the very instances listed here, so a duplicated slot
 * printed twice by ERP marks only the instance it picked. A next
 * class a full week out (offset 7) still marks its row: that row
 * is its next occurrence.
 */
private fun slotState(
    slot: TimetableSlotRecord,
    todayIso: Int,
    minuteNow: Int,
    todayNext: TodayNext,
): SlotState = when {
    slot === todayNext.current -> SlotState.Now
    slot === todayNext.next -> SlotState.Next
    weekdayIndex(slot.weekday) == todayIso &&
        (slot.endMin?.toInt() ?: slot.startMin?.toInt())?.let { it <= minuteNow } == true ->
        SlotState.Done
    else -> SlotState.Later
}

/**
 * Today at a glance, as the agenda hero (§4.4): accent-subtle
 * fill, extraLarge (24dp) corners, heroCookie watermark, 20dp
 * padding and a solid status chip, after FocusCard. Count, the
 * class under way, and the next to start ride an inset tile so
 * the now/next lines read as the focus, not flat text.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun TodayCard(todayIso: Int, minuteNow: Int, todayNext: TodayNext) {
    val tone = AppTheme.tones.accentTone
    val design = AppTheme.design
    design.surface.Container(
        role = SurfaceRole.Card,
        modifier = Modifier.fillMaxWidth().testTag("timetable.today"),
        shape = design.surface.containerShape(SurfaceRole.Card, AppTheme.shapes.extraLarge),
        fill = tone.subtle,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(20.dp),
    ) {
        Column(Modifier.fillMaxWidth().heroCookie()) {
            StatusChip(
                if (todayNext.current != null) "Now" else "Today",
                tone,
                solid = true,
            )
            Spacer(Modifier.height(10.dp))
            Text(
                "Today · ${weekdayName(weekdayLabel(todayIso))}",
                style = MaterialTheme.typography.headlineSmallEmphasized,
                color = tone.onSubtle,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(Space.xs))
            Text(
                when (val count = todayNext.todaySlots.size) {
                    0 -> "No classes today"
                    1 -> "1 class today"
                    else -> "$count classes today"
                } + if (todayNext.todayDone) " · done for today" else "",
                style = MaterialTheme.typography.bodyMedium.nums(),
                color = tone.onSubtle.copy(alpha = 0.82f),
            )
            Spacer(Modifier.height(Space.lg))
            Column(
                Modifier
                    .fillMaxWidth()
                    .clip(AppTheme.shapes.largeIncreased)
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.55f))
                    .padding(horizontal = 14.dp, vertical = Space.md),
                verticalArrangement = Arrangement.spacedBy(Space.xs),
            ) {
                todayNext.current?.let { slot ->
                    Text(
                        "Now: ${slotTitle(slot)} · ${slotTime(slot)}",
                        style = MaterialTheme.typography.bodyLarge.nums(),
                        fontWeight = FontWeight.SemiBold,
                        color = tone.onSubtle,
                        modifier = Modifier.testTag("timetable.now"),
                    )
                }
                Text(
                    nextLine(todayNext, minuteNow),
                    style = MaterialTheme.typography.bodyMedium.nums(),
                    color = tone.onSubtle,
                    modifier = Modifier.testTag("timetable.next"),
                )
            }
        }
    }
}

private fun nextLine(todayNext: TodayNext, minuteNow: Int): String {
    val next = todayNext.next
        // Slots exist (the empty week is the screen's empty state) but
        // none carries a usable weekday+time, so no next class can be
        // worked out — say that instead of inventing one.
        ?: return "Next class can't be worked out — ERP slots carry no times."
    val whenLabel = when (todayNext.nextDayOffset) {
        0 -> "today"
        1 -> "tomorrow"
        7 -> "next ${weekdayName(next.weekday)}"
        else -> weekdayName(next.weekday)
    }
    val startsIn = if (todayNext.nextDayOffset == 0) {
        next.startMin?.let { " · in ${spanText(it.toInt() - minuteNow)}" }.orEmpty()
    } else {
        ""
    }
    return "Next: ${slotTitle(next)} · $whenLabel · ${slotTime(next)}$startsIn"
}

private fun slotTitle(slot: TimetableSlotRecord): String =
    slot.courseName?.takeIf { it.isNotBlank() } ?: slot.courseCode

private fun spanText(minutes: Int): String = when {
    minutes < 60 -> "${minutes.coerceAtLeast(0)}m"
    minutes % 60 == 0 -> "${minutes / 60}h"
    else -> "${minutes / 60}h ${minutes % 60}m"
}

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

private fun weekdayLabel(iso: Int): String = when (iso) {
    1 -> "Mon"
    2 -> "Tue"
    3 -> "Wed"
    4 -> "Thu"
    5 -> "Fri"
    6 -> "Sat"
    else -> "Sun"
}

/**
 * One class as a connected agenda row, after ClassItem: a tabular
 * time column (start emphasised, end muted) beside a card in the
 * day's connected group — outer corners 22dp, inner 6dp, the
 * AgendaView group shape — padded 16dp × 12dp, title titleMedium
 * SemiBold over the course code in bodySmall muted. The live row
 * takes the accent-subtle fill and a solid Now chip, the next to
 * start a Next chip, and a class already done today mutes, as
 * ClassItem states do. No room tile and no theory/lab kind chip:
 * the bridge record carries neither, so neither is drawn.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SlotRow(slot: TimetableSlotRecord, index: Int, count: Int, state: SlotState) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val design = AppTheme.design
    val live = state == SlotState.Now
    val muted = state == SlotState.Done
    val titleColor = if (muted) scheme.onSurfaceVariant else scheme.onSurface
    Row(Modifier.fillMaxWidth()) {
        Column(Modifier.width(52.dp).padding(top = Space.md)) {
            val start = slot.startMin
            if (start != null) {
                Text(
                    clock(start),
                    Modifier.fitDown(),
                    maxLines = 1,
                    softWrap = false,
                    style = MaterialTheme.typography.labelLargeEmphasized.nums(),
                    color = if (live) tones.accentTone.onSubtle else titleColor,
                )
                slot.endMin?.let { end ->
                    Text(
                        clock(end),
                        Modifier.fitDown(),
                        maxLines = 1,
                        softWrap = false,
                        style = MaterialTheme.typography.bodySmall.nums(),
                        color = scheme.onSurfaceVariant,
                    )
                }
            } else if (slot.slotLabel.isNotBlank()) {
                // No parsed time: the ERP slot label verbatim, as
                // slotTime has always printed it, never a guessed
                // clock time in the column.
                Text(
                    slot.slotLabel,
                    style = MaterialTheme.typography.bodySmall.nums(),
                    color = scheme.onSurfaceVariant,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        Spacer(Modifier.width(Space.sm))
        design.surface.Container(
            role = SurfaceRole.Card,
            modifier = Modifier.weight(1f),
            shape = design.surface.containerShape(
                SurfaceRole.Card,
                connected(
                    index,
                    count,
                    AppTheme.shapes.cornerRadius(22.dp),
                    AppTheme.shapes.cornerRadius(6.dp),
                    vertical = true,
                ),
            ),
            fill = if (live) tones.accentTone.subtle else scheme.surfaceContainerLow,
            borderColor = null,
            onClick = null,
            padding = PaddingValues(horizontal = Space.lg, vertical = Space.md),
        ) {
            Row(
                Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        slotTitle(slot),
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = titleColor,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    // The headline already carries the code when the
                    // name is blank (code-only ERP row).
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
                when (state) {
                    SlotState.Now -> {
                        Spacer(Modifier.width(Space.sm))
                        StatusChip("Now", tones.accentTone, solid = true)
                    }
                    SlotState.Next -> {
                        Spacer(Modifier.width(Space.sm))
                        StatusChip("Next", tones.accentTone)
                    }
                    SlotState.Done, SlotState.Later -> Unit
                }
            }
        }
    }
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

private fun weekdayName(weekday: String): String = when (weekday.trim()) {
    "Mon" -> "Monday"
    "Tue" -> "Tuesday"
    "Wed" -> "Wednesday"
    "Thu" -> "Thursday"
    "Fri" -> "Friday"
    "Sat" -> "Saturday"
    "Sun" -> "Sunday"
    else -> weekday
}
