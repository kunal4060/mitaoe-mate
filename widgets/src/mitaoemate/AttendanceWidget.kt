package mitaoemate

import android.content.Context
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
import kotlin.math.roundToInt
import mitaoemate.core.ErpAttendanceCourse
import mitaoemate.data.Settings
import mitaoemate.data.clockMs
import mitaoemate.observability.Log

object AttendanceWidget : GlanceAppWidget() {
    private class Line(val percent: String, val name: String, val isLab: Boolean, val code: String, val advice: String, val safe: Boolean) {
        val kind: String get() = if (isLab) "Lab" else "Theory"
    }

    override val sizeMode = SizeMode.Exact

    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(250.dp, 180.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadSettings(context)
        if (Widgets.redacted(context, id)) {
            provideContent { WidgetTheme { WidgetRedacted("attendance", "widget_user_check", "attendance") } }
            return
        }
        val data = load(context)?.takeIf { Widgets.ownerStillCurrent(context, "attendance", it.owner) }
        provideContent { WidgetTheme { Widget(data, clockMs()) } }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadSettings(context)
        if (previewRedacted(widgetCategory)) {
            provideContent { WidgetTheme { WidgetRedacted("attendance", "widget_user_check", "attendance") } }
            return
        }
        val lines = listOf(
            Line("71%", "Operating Systems", false, "CSE3003", "32 of 45", false),
            Line("78%", "Computer Networks", true, "CSE3001", "35 of 45", true),
            Line("84%", "Data Structures", false, "CSE2001", "38 of 45", true),
        )
        val at = System.currentTimeMillis()
        provideContent { WidgetTheme { Widget(Data(lines, at - 2 * 3_600_000L, demo = true, owner = WIDGET_DEMO_USERNAME), at) } }
    }

    /** [updatedAtMs] is when attendance was last fetched; [demo] labels fictional bundle/preview data. */
    private class Data(val lines: List<Line>, val updatedAtMs: Long, val demo: Boolean, val owner: String?)

    // The clean bridge record (docs/WIDGETS-REAL-DATA.md): the
    // seeded/cached envelope under the stored current term.
    private suspend fun load(context: Context): Data? = Widgets.cached(context, "attendance") { c, f, owner ->
        val demo = Widgets.demoData(owner)
        val attendance = c.cachedAttendance(f) ?: return@cached null
        val courses = attendance.courses
        val insights = Settings.current.calculatedInsights
        val skips = Settings.current.effectiveSkipAdvice()
        val ordered = attendanceWidgetOrder(courses)
        Log.info("widget", "attendance", f, mapOf("courses" to "${courses.size}", "insights" to "$insights"))
        ordered.map {
            // The figure is the ERP-printed percent at ERP precision
            // (see attendanceWidgetPercent); the computed percent
            // never stands in for it. No safe/at-risk colouring: the
            // threshold rule is unmeasured, so no verdict is derived.
            val percent = attendanceWidgetPercent(it)
            val label = attendanceWidgetLabel(it, insights, skips)
            // A code-only ERP row has no name; the code is the honest label (as in the app).
            // Capped: see widgetText.
            val name = widgetText(it.courseName, 64).ifEmpty { widgetText(it.courseCode, 32) }.ifEmpty { "Unnamed course" }
            Line(
                percent,
                name,
                it.courseType.equals("Lab", ignoreCase = true),
                widgetText(it.courseCode, 32),
                label,
                safe = true,
            )
        }.let { Data(it, widgetUpdatedAtMs(attendance.fetchedAtUnix.toLong()), demo, owner) }
    }

    @Composable
    private fun Widget(data: Data?, renderMs: Long) {
        val lines = data?.lines.orEmpty()
        val age = data?.let { dataAge(it.updatedAtMs, renderMs) }
        val top = lines.firstOrNull()
        if (top == null) {
            WidgetMessage("attendance", "widget_user_check", if (data == null) "Open MITAOE Mate to load your attendance" else widgetDemoLabel(data?.demo == true, "No attendance yet"), age)
            return
        }
        if (!widgetTall()) {
            WidgetShort("attendance", widgetDemoLabel(data?.demo == true, top.advice), top.name, { BadgeText(top.percent, top.kind, !top.safe) }, !top.safe, age = age)
            return
        }
        val c = GlanceTheme.colors
        // 52 dp: an ERP-precision figure ("89.23%", six chars at 12 sp)
        // needs more than the 44 dp a rounded "89%" fit in, with headroom
        // for a larger system font scale before it ellipsises.
        val adviceChars = rowTrailingChars(LocalSize.current.width.value, fixedDp = 52f, maxChars = 18, fontScale = widgetFontScale())
        WidgetTall("attendance", top.percent, top.advice, top.name, { Chips("", listOf(top.code.takeIf { it != top.name }.orEmpty(), top.kind), 12.sp) }, widgetDemoLabel(data?.demo == true, if (lines.size > 1) "Attendance" else ""), !top.safe, age = age) { open ->
            val rows = widgetRows(lines.drop(1))
            itemsIndexed(rows) { i, l ->
                val tone = if (l.safe) c.onSurfaceVariant else c.error
                WidgetRow(i, rows.size, edge = false, onClick = open) {
                    Text(l.percent, GlanceModifier.width(52.dp), TextStyle(tone, 12.sp, if (l.safe) FontWeight.Medium else FontWeight.Bold), maxLines = 1)
                    Text(
                        if (l.isLab) "${l.name} · Lab" else l.name,
                        GlanceModifier.defaultWeight(),
                        TextStyle(c.onSurface, 13.5.sp, FontWeight.Medium),
                        maxLines = 1,
                    )
                    if (adviceChars > 0) {
                        Text(ellipsize(l.advice, adviceChars), GlanceModifier.padding(start = 10.dp), TextStyle(tone, 12.sp, if (l.safe) FontWeight.Normal else FontWeight.Bold), maxLines = 1)
                    }
                }
            }
        }
    }
}

/**
 * A course's label as the widget prints it: the planner verdict
 * only when the record actually carries one (insights on), else
 * ERP's Present/Total counts. While MITAOE's threshold and OD
 * rule are unmeasured the verdict fields are null, so the counts
 * are the label — no skip/attend advice from a guessed target.
 */
internal fun attendanceWidgetLabel(c: ErpAttendanceCourse, insights: Boolean, skips: Boolean): String {
    if (c.classesTotal == 0u) return "No classes yet"
    if (insights) {
        val needed = c.classesNeeded
        val skippable = c.skippable
        when {
            needed != null && needed > 0u -> return "Attend $needed"
            skips && skippable != null && skippable > 0u -> return "Can skip $skippable"
            skips && skippable == 0u && needed == 0u -> return "Don't skip"
        }
    }
    return "${c.classesPresent}/${c.classesTotal}"
}

/**
 * A course's percent as the widget prints it: the ERP-printed
 * figure verbatim, insights on or off — the attendance screen's
 * rule. The app-computed percent never stands in for it: when ERP
 * printed no figure the widget shows "–", exactly like the
 * screen's badge.
 */
internal fun attendanceWidgetPercent(c: ErpAttendanceCourse): String =
    widgetErpPercentLabel(c.erpPercent?.toDouble())

/**
 * An ERP-printed percent at the ERP's own precision (89.23%, 71.05%),
 * never rounded to a whole number: the ERP's figure is the truth, and a
 * rounded "89%" beside it is a different number. Trailing zeros the ERP
 * did not print are not invented either (85.0 reads "85%"). A non-finite
 * figure (drifted core data) reads as no figure, as in the app:
 * `roundToInt` throws on NaN, and one such course must not blank the
 * whole widget. Out-of-range figures clamp to 0–100, as the app's
 * percent labels do. The attendance feature carries its own copy
 * (`erpPercentLabel`); widgets cannot depend on a feature, so this
 * is the same reading, kept in step.
 */
internal fun widgetErpPercentLabel(reported: Double?): String {
    val value = reported?.takeIf { it.isFinite() } ?: return "–"
    val hundredths = (value.coerceIn(0.0, 100.0) * 100).roundToInt()
    val whole = hundredths / 100
    val fraction = hundredths % 100
    return when {
        fraction == 0 -> "$whole%"
        fraction % 10 == 0 -> "$whole.${fraction / 10}%"
        else -> "$whole.${fraction.toString().padStart(2, '0')}%"
    }
}

/**
 * Unix seconds as milliseconds, saturating (all three widgets' fetch
 * stamps): a drifted stamp near Long.MAX_VALUE would wrap `* 1000`
 * to a small or negative stamp, which the age line would then read as a
 * plausible (wrong) fetch time instead of the corrupt far-future stamp
 * it is.
 */
internal fun widgetUpdatedAtMs(updatedAtSeconds: Long): Long =
    updatedAtSeconds.coerceIn(Long.MIN_VALUE / 1000, Long.MAX_VALUE / 1000) * 1000

/**
 * Widget order: lowest ERP-printed percent first (the widget's
 * stated job), none-held and unreported last. No at-risk ordering:
 * the threshold rule is unmeasured, so no course is ranked by a
 * verdict the app does not have. The insights setting does not
 * change the order; it only gates the label's verdict.
 */
internal fun attendanceWidgetOrder(
    courses: List<ErpAttendanceCourse>,
): List<ErpAttendanceCourse> =
    courses.sortedWith(
        compareBy(
            { it.classesTotal == 0u },
            { it.erpPercent?.takeIf { p -> p.isFinite() } == null },
            { it.erpPercent?.takeIf { p -> p.isFinite() } ?: Float.MAX_VALUE },
        ),
    )

class AttendanceWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = AttendanceWidget
}
