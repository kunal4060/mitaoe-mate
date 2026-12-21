package mitaoemate

import android.content.Context
import android.text.format.DateFormat
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.*
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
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
    /** [day] is the IST epoch day [next]/[classes] belong to; [updatedAtMs] is when the timetable was fetched. */
    private class Agenda(val classes: List<ClassSlot>, val next: ClassSlot?, val day: Int, val updatedAtMs: Long)

    override val sizeMode = SizeMode.Exact

    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(250.dp, 180.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadSettings(context)
        val agenda = load(context)
        val h24 = DateFormat.is24HourFormat(context)
        // Re-read the clock at render: load and draw can straddle a class boundary.
        val at = clockMs()
        provideContent { WidgetTheme { Widget(agenda, h24, istDay(at), istMinute(at), at) } }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadSettings(context)
        fun slot(start: Int, name: String, room: String) = ClassSlot(0, start, start + 50, "", name, ClassKind.THEORY, room, "", "", "", null)
        val today = listOf(slot(540, "Data Structures", "AB1 204"), slot(600, "Operating Systems", "CB 312"), slot(840, "Computer Networks", "AB2 107"))
        val at = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(Agenda(today, today[0], day = 0, updatedAtMs = at - 5 * 60_000), h24 = false, renderDay = 0, renderMinute = 545, renderMs = at) } }
    }

    private suspend fun load(context: Context): Agenda? {
        val agenda = Widgets.cached(context, "timetable") { c, f ->
            val at = clockMs()
            val now = c.now(f, at)
            val updatedAtMs = c.cachedTimetable(f)?.updatedAt?.times(1000) ?: 0L
            Log.info("widget", "timetable", f, mapOf("up" to now.classUp::class.simpleName.orEmpty()))
            when (val up = now.classUp) {
                ClassUp.NoTimetable -> null
                ClassUp.NoneAhead -> Agenda(emptyList(), null, now.today, updatedAtMs)
                is ClassUp.Up -> Agenda(up.classes, up.slot, up.day, updatedAtMs)
            }
        }
        // Retire "Now" at the class end (and flip "Next" to "Now" at its start), not at the next periodic redraw.
        val next = agenda?.next
        val at = clockMs()
        Widgets.scheduleBoundary(
            context, this, TimetableWidgetReceiver::class,
            next?.let {
                val boundary = if (agenda.day == istDay(at) && it.start <= istMinute(at)) it.end else it.start
                boundaryInMs(istDay(at), istMinute(at), istSecond(at), agenda.day, boundary)
            },
        )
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
                if (agenda == null) "Open MITAOE Mate to load your timetable" else "No classes coming up",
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
            WidgetShort("timetable", "$label · $range", next.name, { BadgeText(time, half) }, age = age) { Chips(next.room, ends, 11.5.sp) }
            return
        }
        val c = GlanceTheme.colors
        WidgetTall("timetable", label, range, next.name, { Chips(next.room, ends, 12.sp) }, if (agenda.day > renderDay) label else "Today", age = age) { open ->
            val rows = agenda.classes
            val upAt = rows.indexOf(next)
            itemsIndexed(rows) { i, s ->
                val cur = s == next
                val past = agenda.day == renderDay && i < upAt
                WidgetRow(i, rows.size, cur, onClick = open) {
                    val muted = if (past) c.outline else c.onSurfaceVariant
                    Text(clock(s.start, h24), GlanceModifier.width(66.dp), TextStyle(if (cur) c.primary else muted, 12.sp, if (cur) FontWeight.Bold else FontWeight.Medium), maxLines = 1)
                    Text(
                        s.name,
                        GlanceModifier.defaultWeight(),
                        TextStyle(if (past) c.outline else c.onSurface, 13.5.sp, if (cur) FontWeight.Bold else if (past) FontWeight.Normal else FontWeight.Medium),
                        maxLines = 1,
                    )
                    if (s.room.isNotEmpty()) Text(s.room, GlanceModifier.padding(start = 10.dp), TextStyle(muted, 12.sp, if (cur) FontWeight.Bold else FontWeight.Normal), maxLines = 1)
                }
            }
        }
    }

    private fun resolveNext(agenda: Agenda, renderDay: Int, renderMinute: Int): ClassSlot? = when {
        agenda.next == null || agenda.day < renderDay -> null
        agenda.day > renderDay -> agenda.next
        else -> agenda.classes.firstOrNull { it.end > renderMinute }
    }
}

/** Registered in the app's manifest with res/xml/timetable_widget.xml; keeps its name so placed widgets carry on. */
class TimetableWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = TimetableWidget
}
