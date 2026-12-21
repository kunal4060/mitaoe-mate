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
import mitaoemate.core.Meal
import mitaoemate.core.MealWindow
import mitaoemate.core.MessPhase
import mitaoemate.core.MessSource
import mitaoemate.core.MessToday
import mitaoemate.data.MessTimings
import mitaoemate.data.clockMs
import mitaoemate.data.istDay
import mitaoemate.data.istMinute
import mitaoemate.data.istSecond
import mitaoemate.data.messToday
import mitaoemate.observability.Log
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay
import mitaoemate.ui.monthName

object MessWidget : GlanceAppWidget() {
    private class Line(val meal: Meal, val window: MealWindow, val items: String)

    /** [day] is the IST epoch day the menu lines belong to; [addedAtMs] is when the menu file was added. */
    private class Menu(val meals: List<Line>, val next: Meal, val day: Int, val addedAtMs: Long)

    override val sizeMode = SizeMode.Exact

    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(250.dp, 180.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadSettings(context)
        val menu = load(context)
        val h24 = DateFormat.is24HourFormat(context)
        // Re-read the clock at render: load and draw can straddle a meal boundary.
        val at = clockMs()
        provideContent { WidgetTheme { Widget(menu, h24, istDay(at), istMinute(at), at) } }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadSettings(context)
        val items = mapOf(Meal.BREAKFAST to "Idli, Sambar, Coconut Chutney", Meal.LUNCH to "Jeera Rice, Dal Tadka, Paneer Butter Masala", Meal.SNACKS to "Samosa, Tea", Meal.DINNER to "Chapati, Veg Kurma, Curd Rice")
        val lines = Meal.entries.map { Line(it, MessTimings.windows[it.ordinal], items.getValue(it)) }
        val at = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(Result.success(Menu(lines, Meal.LUNCH, day = 0, addedAtMs = at - 2 * 86_400_000L)), h24 = false, renderDay = 0, renderMinute = 12 * 60 + 30, renderMs = at) } }
    }

    private suspend fun load(context: Context): Result<Menu>? {
        val result = Widgets.cached(context, "mess") { c, f ->
            val set = messToday(c, f, clockMs()) as? MessToday.Set ?: return@cached null
            val table = set.source as? MessSource.Table ?: return@cached Result.failure(IllegalStateException("Tap to see your mess menu"))
            when (val phase = set.phase) {
                is MessPhase.Ended -> return@cached Result.failure(IllegalStateException("${monthName(phase.menuMonth % 12 + 1)} menu not added · Tap to add"))
                is MessPhase.NotStarted -> return@cached Result.failure(IllegalStateException("Mess menu starts on ${formatDay(phase.startsDay, "d MMMM")}"))
                else -> Unit
            }
            val at = c.now(f, clockMs())
            val now = at.meal
            val day = now.day
            val menu = table.menu
            val sheet = menu.sheets[table.sheet.toInt().coerceIn(0, menu.sheets.lastIndex)]
            // Tomorrow's breakfast may fall in the next month, which this menu doesn't list.
            val dom = formatDay(day, "d").toInt().takeIf { menu.month == null || menu.month == formatDay(day, "M").toInt() }
            Log.info("widget", "mess", f, mapOf("sheets" to "${menu.sheets.size}", "in_month" to "${dom != null}", "meal" to "${now.meal}"))
            val lines = Meal.entries.map { m -> Line(m, now.windows[m.ordinal], dom?.let { sheet.itemsFor(it, m) }.orEmpty().joinToString(", ") { it.name }) }
            Result.success(Menu(lines, now.meal, day, set.doc.addedAt))
        }
        // Retire "Now" at the meal's end (and flip "Next" to "Now" at its start), not at the next periodic redraw.
        val menu = result?.getOrNull()
        val at = clockMs()
        Widgets.scheduleBoundary(
            context, this, MessWidgetReceiver::class,
            menu?.let {
                val window = it.meals.first { line -> line.meal == it.next }.window
                val boundary = if (it.day == istDay(at) && window.start <= istMinute(at)) window.end else window.start
                boundaryInMs(istDay(at), istMinute(at), istSecond(at), it.day, boundary)
            },
        )
        return result
    }

    @Composable
    private fun Widget(result: Result<Menu>?, h24: Boolean, renderDay: Int, renderMinute: Int, renderMs: Long) {
        val menu = result?.getOrNull()
        val age = menu?.let { dataAge(it.addedAtMs, renderMs, verb = "Menu added") }
        // Never label a finished meal "Now": re-resolve against the render clock. Within
        // the same day advance to the next meal; a stale day (or a day whose meals are
        // all over) shows no meal rather than yesterday's/today's finished one.
        val next = menu?.let { resolveNext(it, renderDay, renderMinute) }
        if (menu == null || next == null) {
            val text = when {
                menu != null -> "No meal on now · Tap to open"
                else -> result?.exceptionOrNull()?.message ?: "No mess menu yet · Tap to add"
            }
            WidgetMessage("mess", "widget_utensils", text, age)
            return
        }
        val tomorrow = menu.day > renderDay
        val now = !tomorrow && next.window.start <= renderMinute && renderMinute < next.window.end
        val label = if (tomorrow) "Tomorrow" else if (now) "Now" else "Next"
        val range = "${clock(next.window.start, h24)} – ${clock(next.window.end, h24)}"
        val items = next.items.ifEmpty { "Not on the menu" }
        if (!widgetTall()) {
            val (time, half) = clock(next.window.start, h24).split(" ").let { it[0] to it.getOrNull(1) }
            WidgetShort("mess", "${next.meal.label()} · $label", items, { BadgeText(time, half) }, age = age) {
                Chips("", listOfNotNull(if (now) "ends ${clock(next.window.end, h24)}" else null), 11.5.sp)
            }
            return
        }
        val c = GlanceTheme.colors
        val whatsOn: @Composable () -> Unit = { Text(items, GlanceModifier.padding(top = 3.dp), TextStyle(c.onPrimary, 13.sp), maxLines = 2) }
        WidgetTall("mess", label, range, next.meal.label(), whatsOn, if (tomorrow) "Tomorrow" else "Today", age = age) { open ->
            itemsIndexed(menu.meals) { i, l ->
                val cur = l.meal == next.meal
                val past = !tomorrow && l.meal.ordinal < next.meal.ordinal
                WidgetRow(i, menu.meals.size, cur, onClick = open) {
                    val muted = if (past) c.outline else c.onSurfaceVariant
                    Text(clock(l.window.start, h24), GlanceModifier.width(66.dp), TextStyle(if (cur) c.primary else muted, 12.sp, if (cur) FontWeight.Bold else FontWeight.Medium), maxLines = 1)
                    Text(l.meal.label(), GlanceModifier.width(72.dp), TextStyle(if (past) c.outline else c.onSurface, 13.5.sp, if (cur) FontWeight.Bold else FontWeight.Medium), maxLines = 1)
                    Text(l.items, GlanceModifier.defaultWeight(), TextStyle(muted, 12.sp), maxLines = 1)
                }
            }
        }
    }

    private fun resolveNext(menu: Menu, renderDay: Int, renderMinute: Int): Line? = when {
        menu.day < renderDay -> null
        menu.day > renderDay -> menu.meals.firstOrNull { it.meal == menu.next }
        else -> menu.meals.firstOrNull { it.window.end > renderMinute }
    }
}

class MessWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = MessWidget
}
