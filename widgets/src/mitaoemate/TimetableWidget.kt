package mitaoemate

import android.content.Context
import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.*
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.LocalSize
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.lazy.itemsIndexed
import androidx.glance.appwidget.provideContent
import androidx.glance.layout.padding
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.ClassUp
import mitaoemate.data.clockMs
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.data.istSecond
import mitaoemate.observability.Log
import mitaoemate.ui.clock
import mitaoemate.ui.dayLabel

object TimetableWidget : GlanceAppWidget() {
    /** [day] is the IST epoch day [next]/[classes] belong to; [updatedAtMs] is when the timetable was fetched; [demo] labels fictional bundle/preview data. */
    private class Agenda(val classes: List<ClassSlot>, val next: ClassSlot?, val day: Int, val updatedAtMs: Long, val demo: Boolean, val owner: String?)

    override val sizeMode = SizeMode.Exact

    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(250.dp, 180.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadSettings(context)
        if (Widgets.redacted(context, id)) {
            provideContent { WidgetTheme { WidgetRedacted("timetable", "widget_calendar", "timetable") } }
            return
        }
        val agenda = load(context)?.takeIf { Widgets.ownerStillCurrent(context, "timetable", it.owner) }
        val h24 = DateFormat.is24HourFormat(context)
        // Re-read the clock at render: load and draw can straddle a class boundary.
        // istDay/istMinute take the raw clock and apply the debug shift themselves;
        // feeding them clockMs() would shift twice and disagree with the load.
        val raw = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(agenda, h24, istDay(raw), istMinute(raw), clockMs()) } }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadSettings(context)
        if (previewRedacted(widgetCategory)) {
            provideContent { WidgetTheme { WidgetRedacted("timetable", "widget_calendar", "timetable") } }
            return
        }
        fun slot(start: Int, name: String, room: String) = ClassSlot(0, start, start + 50, "", name, ClassKind.THEORY, room, "", "", "", null)
        val today = listOf(slot(540, "Data Structures", ""), slot(600, "Operating Systems", ""), slot(840, "Computer Networks", ""))
        val at = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(Agenda(today, today[0], day = 0, updatedAtMs = at - 5 * 60_000, demo = true, owner = WIDGET_DEMO_USERNAME), h24 = false, renderDay = 0, renderMinute = 545, renderMs = at) } }
    }

    private suspend fun load(context: Context): Agenda? {
        // `now` and the fetch stamp both read the clean bridge
        // timetable (envelope under the stored current term).
        val agenda = Widgets.cached(context, "timetable") { c, f, owner ->
            val demo = Widgets.demoData(owner)
            val at = clockMs()
            val now = c.now(f, at)
            // The fetch stamp is only the age label: its read failing must not
            // sink the agenda `now` already gave (age reads unknown instead).
            val updatedAtMs = widgetAttempt { c.cachedTimetable(f)?.fetchedAtUnix?.toLong()?.let(::widgetUpdatedAtMs) }.getOrNull() ?: 0L
            Log.info("widget", "timetable", f, mapOf("up" to now.classUp::class.simpleName.orEmpty()))
            when (val up = now.classUp) {
                ClassUp.NoTimetable -> null
                ClassUp.NoneAhead -> Agenda(emptyList(), null, now.today, updatedAtMs, demo, owner)
                // Rows and the next-class scan both assume start order; don't trust it.
                is ClassUp.Up -> Agenda(up.classes.sortedWith(compareBy({ it.start }, { it.end })), up.slot, up.day, updatedAtMs, demo, owner)
            }
        }
        // Retire "Now" at the class end (and flip "Next" to "Now" at its start), not
        // at the next periodic redraw. The boundary is resolved against the clock
        // at schedule time, not the slot the load picked: a load that straddled a
        // flip would otherwise schedule in the past and cancel, leaving the new
        // class labelled "Now" past its end. Raw clock again (ist* shift once);
        // with a debug shift the alarm is approximate, as the snapshot is simulated.
        // A null agenda (no timetable, or a transient cache/boot failure) leaves
        // any armed alarm alone: cancelling it would lose the redraw that
        // retries the load at the flip, and a genuinely empty timetable only
        // costs that one extra wake — the alarm is one-shot and the next load
        // that does answer with nothing ahead cancels it below.
        val raw = System.currentTimeMillis()
        agenda?.let {
            Widgets.scheduleBoundary(
                context, this, TimetableWidgetReceiver::class,
                it.takeIf { a -> a.next != null }?.let { a ->
                    timetableBoundaryInMs(a.classes, a.day, istDay(raw), istSecond(raw))
                },
            )
        }
        return agenda
    }

    @Composable
    private fun Widget(agenda: Agenda?, h24: Boolean, renderDay: Int, renderMinute: Int, renderMs: Long) {
        val age = agenda?.let { dataAge(it.updatedAtMs, renderMs) }
        // Never label a finished class "Now": re-resolve against the render clock and
        // advance to the next class of the same day; a stale day shows no class at all.
        val next = agenda?.let { resolveNext(it, renderDay, renderMinute) }
        if (agenda == null || next == null) {
            WidgetMessage(
                "timetable", "widget_calendar",
                if (agenda == null) "Open MITAOE Mate to load your timetable" else widgetDemoLabel(agenda.demo, "No classes coming up"),
                age,
            )
            return
        }
        val onNow = agenda.day == renderDay && next.start <= renderMinute && renderMinute < next.end
        val label = when {
            agenda.day > renderDay -> dayLabel(agenda.day, renderDay)
            onNow -> "Now"
            else -> "Next"
        }
        val range = "${clock(next.start, h24)} – ${clock(next.end, h24)}"
        val ends = listOfNotNull(if (onNow) "ends ${clock(next.end, h24)}" else null)
        if (!widgetTall()) {
            val (time, half) = clock(next.start, h24).split(" ").let { it[0] to it.getOrNull(1) }
            // Short-face chrome for the venue cap: root padding plus the cookie when shown.
            WidgetShort("timetable", widgetDemoLabel(agenda.demo, "$label · $range"), slotLabel(next), { BadgeText(time, half) }, age = age) {
                Chips(next.room, ends, 11.5.sp, chromeDp = if (widgetBadge()) 86f else 28f)
            }
            return
        }
        val c = GlanceTheme.colors
        val roomChars = rowTrailingChars(LocalSize.current.width.value, fixedDp = 66f, maxChars = 16, fontScale = widgetFontScale())
        // A future day's pill already names the day; repeating it as the
        // heading ("Tomorrow · Updated …") said nothing the pill had not.
        WidgetTall("timetable", widgetDemoLabel(agenda.demo, label), range, slotLabel(next), { Chips(next.room, ends, 12.sp) }, widgetDemoLabel(agenda.demo, if (agenda.day > renderDay) "" else "Today"), age = age) { open ->
            val rows = widgetRows(agenda.classes)
            // By position, not equality: two identical slots must not both read as current.
            val upAt = if (agenda.day > renderDay) 0 else rows.indexOfFirst { it.end > renderMinute }
            itemsIndexed(rows) { i, s ->
                val cur = i == upAt
                val past = agenda.day == renderDay && i < upAt
                WidgetRow(i, rows.size, cur, onClick = open) {
                    // Past rows stay readable: outline is a boundary colour (~1.5:1), not text (DESIGN-REVIEW P2 #18).
                    val muted = c.onSurfaceVariant
                    Text(clock(s.start, h24), GlanceModifier.width(66.dp), TextStyle(if (cur) c.primary else muted, 12.sp, if (cur) FontWeight.Bold else FontWeight.Medium), maxLines = 1)
                    Text(
                        slotLabel(s),
                        GlanceModifier.defaultWeight(),
                        TextStyle(if (past) c.onSurfaceVariant else c.onSurface, 13.5.sp, if (cur) FontWeight.Bold else if (past) FontWeight.Normal else FontWeight.Medium),
                        maxLines = 1,
                    )
                    if (s.room.isNotBlank() && roomChars > 0) {
                        Text(ellipsize(s.room.trim(), roomChars), GlanceModifier.padding(start = 10.dp), TextStyle(muted, 12.sp, if (cur) FontWeight.Bold else FontWeight.Normal), maxLines = 1)
                    }
                }
            }
        }
    }

    private fun resolveNext(agenda: Agenda, renderDay: Int, renderMinute: Int): ClassSlot? = when {
        agenda.next == null || agenda.day < renderDay -> null
        agenda.day > renderDay -> agenda.classes.firstOrNull() ?: agenda.next
        else -> agenda.classes.firstOrNull { it.end > renderMinute }
    }
}

/** A slot's display name: a code-only ERP row still names the class. Capped: see [widgetText]. */
internal fun slotLabel(slot: ClassSlot): String =
    widgetText(slot.name, 64).ifEmpty { widgetText(slot.code, 64) }.ifEmpty { "Class" }

/**
 * Milliseconds until the timetable snapshot flips, resolved at schedule time.
 * A day already over (or a stale agenda day) redraws almost immediately so the
 * next day loads instead of "No classes coming up" sitting until the periodic
 * redraw; a future day flips at its first class's start.
 */
internal fun timetableBoundaryInMs(classes: List<ClassSlot>, day: Int, today: Int, secondOfDay: Int): Long {
    if (day < today || classes.isEmpty()) return 2_000L
    if (day > today) return boundaryInMs(today, secondOfDay, day, classes.minOf { it.start })
    val minute = secondOfDay / 60
    val next = classes.filter { it.end > minute }.minWithOrNull(compareBy({ it.start }, { it.end }))
        ?: return 2_000L
    return boundaryInMs(today, secondOfDay, day, if (next.start > minute) next.start else next.end)
}

/** Registered in the app's manifest with res/xml/timetable_widget.xml; keeps its name so placed widgets carry on. */
class TimetableWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = TimetableWidget

    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        Widgets.cancelBoundary(context, TimetableWidgetReceiver::class)
    }
}
