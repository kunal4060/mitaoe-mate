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
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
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
        val data = load(context)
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
        provideContent { WidgetTheme { Widget(Data(lines, at - 2 * 3_600_000L, demo = true), at) } }
    }

    /** [updatedAtMs] is when attendance was last fetched; [demo] labels fictional bundle/preview data. */
    private class Data(val lines: List<Line>, val updatedAtMs: Long, val demo: Boolean)

    // Real-data seam (docs/WIDGETS-REAL-DATA.md): only this load swaps to
    // the erp_bridge record once it crosses FFI; Line/render stay.
    private suspend fun load(context: Context): Data? = Widgets.cached(context, "attendance") { c, f ->
        val demo = Widgets.demoData(c, f)
        val attendance = c.cachedAttendance(f) ?: return@cached null
        val courses = attendance.courses
        val insights = Settings.current.calculatedInsights
        val skips = Settings.current.effectiveSkipAdvice()
        val ordered = attendanceWidgetOrder(courses, insights)
        Log.info("widget", "attendance", f, mapOf("courses" to "${courses.size}", "insights" to "$insights"))
        ordered.map {
            // The figure is the ERP-printed percent in both modes, at ERP
            // precision (see attendanceWidgetPercent); insights only add
            // the advice/ordering, never swap in the computed percent.
            val percent = attendanceWidgetPercent(it)
            val label = attendanceWidgetLabel(it, insights, skips)
            // A code-only ERP row has no name; the code is the honest label (as in the app).
            // Capped: see widgetText.
            val name = widgetText(it.name, 64).ifEmpty { widgetText(it.code, 32) }.ifEmpty { "Unnamed course" }
            // No counted class has no standing to colour red (a corrupt
            // safe=false beside "No classes yet" / "–"); debarred is never
            // the neutral/safe styling, whatever its percentage says.
            val safe = !it.debarred && (!insights || it.safe || noClassesYet(it))
            Line(percent, name, it.kind == ClassKind.LAB, widgetText(it.code, 32), label, safe)
        }.let { Data(it, widgetUpdatedAtMs(attendance.updatedAt), demo) }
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
 * A course's advice/counts label as the widget prints it. Counts clamp to
 * what was held, like the percent label clamps to 0–100: a drifted
 * attended > total (or negative) must not print "50/10" / "-5/10" beside
 * that clamped percent. Blank advice (drifted core data) falls back to the
 * counts instead of an empty short-face label / tall-face range, and advice
 * is capped (see [widgetText]). The drift guards apply to the advice itself:
 * below the line, advice that itself says attend none ("Attend 0" beside a
 * drifted mustAttend of 0) still says attend, while real advice ("Attend 2")
 * wins as sent and blank advice falls back to the counts above — keying the
 * guard on mustAttend alone would override both. A safe course with no
 * margin says "Don't skip" (never a raw "Can skip -1" / "Can skip 5" its
 * counts contradict).
 */
internal fun attendanceWidgetLabel(c: AttendanceCourse, insights: Boolean, skips: Boolean): String {
    val counts = if (insights) {
        "${c.sessionsAttended.coerceIn(0, c.sessionsHeld.coerceAtLeast(0))}/${c.sessionsHeld.coerceAtLeast(0)}"
    } else {
        "${c.attended.coerceIn(0, c.total.coerceAtLeast(0))}/${c.total.coerceAtLeast(0)}"
    }
    val advice = widgetText(c.advice, 48)
    // The number in an "Attend N" advice, if that is what the advice says.
    val attendAdvice = Regex("""^Attend\s+(-?\d+)""", RegexOption.IGNORE_CASE)
        .find(advice)?.groupValues?.get(1)?.toLongOrNull()
    return when {
        c.debarred -> "At risk"
        !insights -> if (c.total <= 0) "No classes yet" else counts
        noClassesYet(c) -> "No classes yet"
        !c.safe && attendAdvice != null && attendAdvice < 1 ->
            if (c.kind == ClassKind.LAB) "Attend 1 lab" else "Attend 1"
        c.safe && skips && c.canSkip <= 0 -> "Don't skip"
        !c.safe || skips -> advice.ifEmpty { counts }
        else -> counts
    }
}

/**
 * A course's percent as the widget prints it: the ERP-printed figure
 * verbatim, insights on or off — the attendance screen's rule (its
 * badge/hero figure is always the reported percent). The app-computed
 * [AttendanceCourse.percent] never stands in for it, labelled or not:
 * when ERP printed no figure the widget shows "–", exactly like the
 * screen's badge, even though a computed percent exists.
 */
internal fun attendanceWidgetPercent(c: AttendanceCourse): String =
    widgetErpPercentLabel(c.reportedPercent)

/**
 * An ERP-printed percent at the ERP's own precision (89.23%, 71.05%),
 * never rounded to a whole number: the ERP's figure is the truth, and a
 * rounded "89%" beside it is a different number. Trailing zeros the ERP
 * did not print are not invented either (85.0 reads "85%"). A non-finite
 * figure (drifted core data) reads as no figure, as in the app:
 * `roundToInt` throws on NaN, and one such course must not blank the
 * whole widget. Out-of-range figures clamp to 0–100, as the app's
 * percent labels do: a drifted 104 or -3 (or a huge finite value) must
 * not print as "104%" / "-3%" beside the app's clamped label. The
 * attendance feature carries its own copy (`erpPercentLabel`); widgets
 * cannot depend on a feature, so this is the same reading, kept in step.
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
 * stamps): a drifted `updatedAt` near Long.MAX_VALUE would wrap `* 1000`
 * to a small or negative stamp, which the age line would then read as a
 * plausible (wrong) fetch time instead of the corrupt far-future stamp
 * it is.
 */
internal fun widgetUpdatedAtMs(updatedAtSeconds: Long): Long =
    updatedAtSeconds.coerceIn(Long.MIN_VALUE / 1000, Long.MAX_VALUE / 1000) * 1000

/**
 * No counted class yet (the app's reading; each module carries its own
 * copy): sessionsHeld is checked too, so a corrupt cache with a positive
 * total but no counted session reads "No classes yet" / "–" with no advice,
 * exactly like an early-semester course. Insights-off surfaces show ERP's
 * own counts and percent, so only ERP's total decides there.
 */
internal fun noClassesYet(c: AttendanceCourse): Boolean = c.total <= 0 || c.sessionsHeld <= 0

/** Widget order: at-risk first, none held last; see [AttendanceWidget]. */
internal fun attendanceWidgetOrder(courses: List<AttendanceCourse>, insights: Boolean): List<AttendanceCourse> =
    if (insights) {
        // At-risk first (debarred even with none held, matching the app's
        // standing precedence), then by classes to attend/spare; none held last.
        // MITAOE detention wording is unverified, so no "debarred" claim ships (DESIGN-REVIEW P1 #5).
        // Long, not Int: a corrupt cache can carry canSkip/mustAttend near opposite
        // Int extremes, and Int subtraction would wrap the most-spare course to the front.
        courses.sortedWith(
            compareBy(
                { !it.debarred },
                { noClassesYet(it) },
                { it.safe },
                { it.canSkip.toLong() - it.mustAttend.toLong() },
                // A non-finite percent sorts with the unreported, not first.
                { it.percent.takeIf { p -> p.isFinite() } ?: Double.MAX_VALUE },
            ),
        )
    } else {
        // No calculated standing, but the short face still leads with the course
        // that matters: debarred first, then lowest reported percent (the
        // widget's stated job), none-held and unreported last. ERP order alone
        // buried an at-risk course below the fold.
        courses.sortedWith(
            compareBy(
                { !it.debarred },
                { it.total <= 0 },
                { it.reportedPercent?.takeIf { p -> p.isFinite() } == null },
                { it.reportedPercent?.takeIf { p -> p.isFinite() } ?: Double.MAX_VALUE },
            ),
        )
    }

class AttendanceWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = AttendanceWidget
}
