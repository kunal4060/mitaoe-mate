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
import mitaoemate.data.clockMs
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.data.istSecond
import mitaoemate.observability.Log
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay

/**
 * One exam paper as the widget draws it. [startMinute]/[endMinute] are IST
 * minutes of day when known; [time] is their formatted/session label.
 */
internal class WidgetPaper(
    val exam: String,
    val name: String,
    val day: Int,
    val time: String,
    val venue: String,
    val seat: String,
    val startMinute: Int?,
    val endMinute: Int?,
) {
    /** A start inside the day; a corrupt one reads as untimed, as in the core. */
    val validStartMinute: Int?
        get() = startMinute?.takeIf { it in 0..1440 }

    /**
     * When the paper stops being "next": its end, else its start, else day's
     * end (the core's rule). An end at or before the start is ERP noise, not
     * a sitting that finishes before it begins: it falls back to the start,
     * so the paper is never dropped before it starts. The same goes for a
     * corrupt end of 0 or less with no start to compare against (which the
     * core's end filter lets through for an untimed paper): it dropped the
     * paper for its whole exam day. An end past midnight is not discarded
     * the same way, though: discarding it fell back to the start, so a
     * 22:00-01:00 paper vanished at 22:00 and no boundary alarm was armed
     * at all. It clamps to midnight instead, when its day becomes
     * yesterday and the render filter drops it.
     */
    val effectiveEndMinute: Int
        get() {
            val start = validStartMinute
            return endMinute?.takeIf { it >= 1 && (start == null || it > start) }?.coerceAtMost(1440) ?: start ?: 1440
        }
}

/** Papers still ahead at render time, soonest first; untimed papers sort after timed ones that day. */
internal fun papersAheadAt(papers: List<WidgetPaper>, renderDay: Int, renderMinute: Int): List<WidgetPaper> =
    papers
        .filter { it.day > renderDay || (it.day == renderDay && it.effectiveEndMinute > renderMinute) }
        .sortedWith(compareBy({ it.day }, { it.validStartMinute == null }, { it.validStartMinute ?: Int.MAX_VALUE }, { it.effectiveEndMinute }))

/**
 * Milliseconds until the exams snapshot flips: the earliest of today's
 * papers stopping being ahead (its end, or its start when no end is known),
 * else midnight, when "tomorrow" becomes "today". Earliest end, not the
 * header paper's: an untimed paper sorts after timed ones yet can end
 * first, and its row must drop then, not at the header paper's end. Null
 * when nothing is ahead, which cancels the alarm.
 */
internal fun examsBoundaryInMs(papers: List<WidgetPaper>, today: Int, secondOfDay: Int): Long? {
    val ahead = papersAheadAt(papers, today, secondOfDay / 60)
    if (ahead.isEmpty()) return null
    // Capped at midnight: a paper ending past it still leaves the snapshot
    // at midnight, when its day becomes yesterday and the render filter
    // drops it.
    val minute = (ahead.filter { it.day == today }.minOfOrNull { it.effectiveEndMinute } ?: 1440).coerceAtMost(1440)
    return boundaryInMs(today, secondOfDay, today, minute)
}

/**
 * "today" / "tomorrow" / "in N days" for a paper [days] from the render
 * day. Long: a drifted far-future paper day must not wrap the caller's
 * subtraction into a negative "in -2147483647 days".
 */
internal fun examsCountdown(days: Long): String = when (days) {
    0L -> "today"
    1L -> "tomorrow"
    else -> "in $days days"
}

object ExamsWidget : GlanceAppWidget() {
    /** [updatedAtMs] is when the exam schedule was last fetched; [demo] labels fictional bundle/preview data. */
    private class Schedule(val papers: List<WidgetPaper>, val updatedAtMs: Long, val demo: Boolean, val owner: String?)

    override val sizeMode = SizeMode.Exact

    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(250.dp, 180.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadSettings(context)
        if (Widgets.redacted(context, id)) {
            provideContent { WidgetTheme { WidgetRedacted("exams", "widget_calendar", "exams") } }
            return
        }
        val schedule = load(context)?.takeIf { Widgets.ownerStillCurrent(context, "exams", it.owner) }
        // Raw clock: istDay/istMinute apply the debug shift themselves (see TimetableWidget).
        val raw = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(schedule, istDay(raw), istMinute(raw), clockMs()) } }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadSettings(context)
        if (previewRedacted(widgetCategory)) {
            provideContent { WidgetTheme { WidgetRedacted("exams", "widget_calendar", "exams") } }
            return
        }
        val today = istDay(System.currentTimeMillis())
        val papers = listOf(
            WidgetPaper("Exam", "Operating Systems", today + 4, "9:30 AM", "", "", 570, null),
            WidgetPaper("Exam", "Computer Networks", today + 5, "2:00 PM", "", "", 840, null),
            WidgetPaper("Exam", "Data Structures", today + 7, "9:30 AM", "", "", 570, null),
        )
        val at = System.currentTimeMillis()
        // A fresh-looking preview: a stale banner in the picker reads as a broken app.
        provideContent { WidgetTheme { Widget(Schedule(papers, at - 2 * 3_600_000L, demo = true, owner = WIDGET_DEMO_USERNAME), today, 0, at) } }
    }

    private suspend fun load(context: Context): Schedule? {
        // `now` and the fetch stamp both read the clean bridge exam
        // schedule (docs/WIDGETS-REAL-DATA.md); WidgetPaper/render stay.
        val schedule = Widgets.cached(context, "exams") { c, f, owner ->
            val demo = Widgets.demoData(owner)
            val now = c.now(f, clockMs())
            // Read the 24-hour preference at mapping time, not before the
            // load: a change during the cache read must not strand this
            // snapshot in the old format (the timetable widget reads it
            // after its load for the same reason).
            val h24 = DateFormat.is24HourFormat(context)
            val papers = now.papersAhead?.map { np ->
                val p = np.paper
                val seat = p.seat?.trim()?.ifEmpty { null } ?: p.seatNo?.trim()?.ifEmpty { null }?.let { "Seat $it" }
                WidgetPaper(
                    // Capped: see widgetText.
                    exam = widgetText(np.exam, 48).ifEmpty { "Exam" },
                    // A code-only paper still names itself.
                    name = widgetText(p.name, 64).ifEmpty { widgetText(p.code, 64) }.ifEmpty { "Exam paper" },
                    day = np.day,
                    time = p.start?.let { clock(it, h24) } ?: widgetText(p.session.orEmpty(), 32),
                    venue = widgetText(p.venue.orEmpty(), 64),
                    seat = widgetText(seat.orEmpty(), 32),
                    startMinute = p.start,
                    endMinute = np.end,
                )
            } ?: return@cached null
            Log.info("widget", "exams", f, mapOf("coming" to "${papers.size}", "next_in_days" to "${papers.firstOrNull()?.let { it.day.toLong() - now.today }}"))
            // The fetch stamp is only the age label: its read failing must not
            // sink the papers `now` already gave (age reads unknown instead).
            val updatedAtMs = widgetAttempt { c.cachedExams(f)?.fetchedAtUnix?.let { widgetUpdatedAtMs(it.toLong()) } }.getOrNull() ?: 0L
            Schedule(papers, updatedAtMs, demo, owner)
        }
        // Flip at the paper's end and at midnight instead of waiting out the
        // 30-minute period with yesterday's countdown. A null schedule (no
        // exams cache, or a transient failure) leaves any armed alarm alone
        // for the same reason as the timetable widget: it is the redraw that
        // retries the load, and a schedule that answers with nothing ahead
        // cancels it via examsBoundaryInMs returning null.
        val raw = System.currentTimeMillis()
        schedule?.let {
            Widgets.scheduleBoundary(
                context, this, ExamsWidgetReceiver::class,
                examsBoundaryInMs(it.papers, istDay(raw), istSecond(raw)),
            )
        }
        return schedule
    }

    @Composable
    private fun Widget(schedule: Schedule?, renderDay: Int, renderMinute: Int, renderMs: Long) {
        val age = schedule?.let { dataAge(it.updatedAtMs, renderMs) }
        // Drop papers already finished at render time; the countdown is from the render day.
        val papers = schedule?.let { papersAheadAt(it.papers, renderDay, renderMinute) }.orEmpty()
        val next = papers.firstOrNull()
        if (next == null) {
            WidgetMessage("exams", "widget_calendar", if (schedule == null) "Open MITAOE Mate to load your exams" else widgetDemoLabel(schedule?.demo == true, "No exams coming up"), age)
            return
        }
        val inDays = examsCountdown(next.day.toLong() - renderDay)
        if (!widgetTall()) {
            val label = listOf("${next.exam} $inDays", next.time).filter { it.isNotEmpty() }.joinToString(" · ")
            WidgetShort("exams", widgetDemoLabel(schedule?.demo == true, label), next.name, { BadgeText(formatDay(next.day, "d"), formatDay(next.day, "MMM")) }, age = age) {
                Chips(next.venue, listOf(next.seat), 11.5.sp, chromeDp = if (widgetBadge()) 86f else 28f)
            }
            return
        }
        val c = GlanceTheme.colors
        val timeChars = rowTrailingChars(LocalSize.current.width.value, fixedDp = 66f, maxChars = 16, fontScale = widgetFontScale())
        val range = "$inDays · ${formatDay(next.day, "EEE d MMM")}"
        WidgetTall("exams", widgetDemoLabel(schedule?.demo == true, next.exam), range, next.name, { Chips(next.venue, listOf(next.time, next.seat), 12.sp) }, widgetDemoLabel(schedule?.demo == true, if (papers.size > 1) "Coming up" else ""), age = age) { open ->
            val rows = widgetRows(papers.drop(1))
            itemsIndexed(rows) { i, p ->
                WidgetRow(i, rows.size, edge = false, onClick = open) {
                    Text(formatDay(p.day, "EEE d"), GlanceModifier.width(66.dp), TextStyle(c.onSurfaceVariant, 12.sp, FontWeight.Medium), maxLines = 1)
                    Text(p.name, GlanceModifier.defaultWeight(), TextStyle(c.onSurface, 13.5.sp, FontWeight.Medium), maxLines = 1)
                    if (p.time.isNotEmpty() && timeChars > 0) {
                        Text(ellipsize(p.time, timeChars), GlanceModifier.padding(start = 10.dp), TextStyle(c.onSurfaceVariant, 12.sp), maxLines = 1)
                    }
                }
            }
        }
    }
}

class ExamsWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = ExamsWidget

    override fun onDisabled(context: Context) {
        super.onDisabled(context)
        Widgets.cancelBoundary(context, ExamsWidgetReceiver::class)
    }
}
