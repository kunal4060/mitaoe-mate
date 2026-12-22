package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind

private fun course(
    code: String,
    canSkip: Int = 0,
    mustAttend: Int = 0,
    percent: Double = 50.0,
    reportedPercent: Double? = null,
    total: Int = 10,
    sessionsHeld: Int = total,
    safe: Boolean = true,
    debarred: Boolean = false,
    attended: Int = 0,
    sessionsAttended: Int = attended,
    advice: String = "",
    kind: ClassKind = ClassKind.THEORY,
) = AttendanceCourse(
    "$code.theory", "AP2026", "ETH", code, "Course", kind, "PC", "Faculty",
    attended, total, total, sessionsAttended, sessionsHeld, 0, percent, reportedPercent, safe, canSkip, mustAttend, advice, debarred, null, null, "",
)

class AttendanceWidgetOrderTest {
    @Test
    fun corruptExtremesDoNotWrapTheOrder() {
        // Int subtraction would wrap MAX - (-1) negative and lead the widget
        // with the course that can spare the most; Long keeps it last.
        val spareMost = course("AAA", canSkip = Int.MAX_VALUE, mustAttend = -1)
        val edge = course("BBB", canSkip = 0, mustAttend = 0)
        val needMost = course("CCC", canSkip = Int.MIN_VALUE, mustAttend = Int.MAX_VALUE)
        val ordered = attendanceWidgetOrder(listOf(spareMost, edge, needMost), insights = true)
        assertEquals(listOf("CCC", "BBB", "AAA"), ordered.map { it.code })
    }

    @Test
    fun ordinaryOrderIsByClassesToAttendOrSpare() {
        val spare = course("AAA", canSkip = 3, mustAttend = 0)
        val edge = course("BBB", canSkip = 0, mustAttend = 0)
        val need = course("CCC", canSkip = 0, mustAttend = 2)
        val ordered = attendanceWidgetOrder(listOf(spare, edge, need), insights = true)
        assertEquals(listOf("CCC", "BBB", "AAA"), ordered.map { it.code })
    }

    @Test
    fun corruptCountedZeroOrdersWithNoneHeld() {
        // Positive total but no counted session (corrupt cache): under
        // insights it is none-held — last, however alarming its drifted
        // safe/mustAttend read — while a debarred none-held course still
        // leads (the app's standing precedence).
        val corrupt = course("AAA", mustAttend = 9, sessionsHeld = 0, safe = false)
        val none = course("BBB", total = 0)
        val edge = course("CCC", canSkip = 0)
        val debarredNone = course("DDD", total = 0, debarred = true)
        val ordered = attendanceWidgetOrder(listOf(corrupt, none, edge, debarredNone), insights = true)
        assertEquals(listOf("DDD", "CCC", "AAA", "BBB"), ordered.map { it.code })
    }

    @Test
    fun erpPercentKeepsErpPrecision() {
        // ERP prints two decimals (89.23% overall, 22 Dec 2026 check);
        // the widget must show that figure, never a rounded 89%.
        assertEquals("89.23%", widgetErpPercentLabel(89.23))
        assertEquals("71.05%", widgetErpPercentLabel(71.05))
        assertEquals("85.5%", widgetErpPercentLabel(85.5))
        assertEquals("0.05%", widgetErpPercentLabel(0.05))
        assertEquals("99.99%", widgetErpPercentLabel(99.99))
        // Trailing zeros ERP did not print are not invented.
        assertEquals("85%", widgetErpPercentLabel(85.0))
        assertEquals("89.2%", widgetErpPercentLabel(89.20))
    }

    @Test
    fun computedPercentNeverTakesTheWidgetFigure() {
        // ERP printed a figure that disagrees with the computed one
        // (OD counted as attended): the printed figure wins, at its
        // own precision, in both insights modes (the load reads this
        // one helper either way).
        assertEquals("87.5%", attendanceWidgetPercent(course("AAA", percent = 85.0, reportedPercent = 87.5)))
        assertEquals("89.23%", attendanceWidgetPercent(course("BBB", percent = 89.0, reportedPercent = 89.23)))
        // ERP printed none (or a drifted non-finite figure): no figure
        // on the widget, even though a computed percent exists — the
        // computed figure is never presented as ERP's.
        assertEquals("–", attendanceWidgetPercent(course("CCC", percent = 85.0, reportedPercent = null)))
        assertEquals("–", attendanceWidgetPercent(course("DDD", percent = 85.0, reportedPercent = Double.NaN)))
        // ERP can report a percent beside a zero total: the screen's
        // badge shows it, so the widget does too; a computed-only
        // none-held course still shows no figure.
        assertEquals("89.23%", attendanceWidgetPercent(course("EEE", percent = 0.0, reportedPercent = 89.23, total = 0)))
        assertEquals("–", attendanceWidgetPercent(course("FFF", percent = 0.0, reportedPercent = null, total = 0)))
    }

    @Test
    fun nonFinitePercentLabelsAsNoFigure() {
        // roundToInt throws on NaN: one drifted course must not blank the
        // whole widget, it just shows no figure (as in the app).
        assertEquals("71.4%", widgetErpPercentLabel(71.4))
        assertEquals("–", widgetErpPercentLabel(null))
        assertEquals("–", widgetErpPercentLabel(Double.NaN))
        assertEquals("–", widgetErpPercentLabel(Double.POSITIVE_INFINITY))
        assertEquals("–", widgetErpPercentLabel(Double.NEGATIVE_INFINITY))
    }

    @Test
    fun nonFiniteReportedPercentOrdersWithTheUnreported() {
        val low = course("AAA", reportedPercent = 40.0)
        val drifted = course("BBB", reportedPercent = Double.NaN)
        val unreported = course("CCC")
        val ordered = attendanceWidgetOrder(listOf(drifted, unreported, low), insights = false)
        assertEquals(listOf("AAA", "BBB", "CCC"), ordered.map { it.code })
    }

    @Test
    fun outOfRangePercentClampsLikeTheApp() {
        // The app's percent labels clamp to 0–100; the widget must not
        // print "104%" or "-3%", however huge the drifted figure is.
        assertEquals("100%", widgetErpPercentLabel(104.0))
        assertEquals("0%", widgetErpPercentLabel(-3.0))
        assertEquals("100%", widgetErpPercentLabel(1e20))
        assertEquals("0%", widgetErpPercentLabel(-1e20))
        // Just under the line stays just under it, not rounded up to it.
        assertEquals("74.6%", widgetErpPercentLabel(74.6))
        assertEquals("74.99%", widgetErpPercentLabel(74.99))
    }

    @Test
    fun labelClampsImpossibleCountsAndRebuildsAdvice() {
        // Drifted counts beside a clamped percent: never "50/10" / "-5/10".
        val over = course("AAA", attended = 50, total = 10)
        assertEquals("10/10", attendanceWidgetLabel(over, insights = false, skips = false))
        assertEquals("10/10", attendanceWidgetLabel(over, insights = true, skips = false))
        val negative = course("BBB", attended = -5, total = 10)
        assertEquals("0/10", attendanceWidgetLabel(negative, insights = false, skips = false))
        // Advice is rebuilt from mustAttend/canSkip, never verbatim (the
        // screen's rule): blank or huge drifted strings cannot blank or
        // bloat the label, and a string contradicting the figures beside
        // it ("Can skip 5" beside canSkip 2, or below the line at all)
        // never reaches the student.
        val blank = course("CCC", attended = 5, total = 10, safe = false, mustAttend = 3, advice = "  ")
        assertEquals("Attend 3", attendanceWidgetLabel(blank, insights = true, skips = false))
        val advised = course("DDD", attended = 5, total = 10, safe = false, mustAttend = 2, advice = "Attend 9")
        assertEquals("Attend 2", attendanceWidgetLabel(advised, insights = true, skips = false))
        val huge = course("EEE", attended = 5, total = 10, safe = false, mustAttend = 1, advice = "x".repeat(10_000))
        assertEquals("Attend 1", attendanceWidgetLabel(huge, insights = true, skips = false))
        val belowSkip = course("FFF", attended = 5, total = 10, safe = false, mustAttend = 2, advice = "Can skip 5")
        assertEquals("Attend 2", attendanceWidgetLabel(belowSkip, insights = true, skips = true))
        val overSkip = course("GGG", attended = 9, total = 10, canSkip = 2, advice = "Can skip 5")
        assertEquals("Can skip 2", attendanceWidgetLabel(overSkip, insights = true, skips = true))
    }

    @Test
    fun labelAppliesTheAppsAdviceDriftGuards() {
        // Below the line with a drifted mustAttend of 0: still attend, never
        // the raw "Attend 0" (the app's reading, labs named for a lab).
        val below = course("AAA", attended = 2, total = 10, safe = false, mustAttend = 0, advice = "Attend 0")
        assertEquals("Attend 1", attendanceWidgetLabel(below, insights = true, skips = false))
        val belowLab = course("BBB", attended = 2, total = 10, safe = false, mustAttend = 0, advice = "Attend 0", kind = ClassKind.LAB)
        assertEquals("Attend 1 lab", attendanceWidgetLabel(belowLab, insights = true, skips = true))
        // Safe with no margin: "Don't skip", never a raw skip figure its
        // counts contradict — negative or positive.
        val edge = course("CCC", attended = 8, total = 10, canSkip = -1, advice = "Can skip -1")
        assertEquals("Don't skip", attendanceWidgetLabel(edge, insights = true, skips = true))
        val noMargin = course("DDD", attended = 8, total = 10, canSkip = 0, advice = "Can skip 5")
        assertEquals("Don't skip", attendanceWidgetLabel(noMargin, insights = true, skips = true))
        // With margin and skip advice on, the real advice still wins; with
        // skip advice off, the counts do.
        val spare = course("EEE", attended = 9, total = 10, canSkip = 2, advice = "Can skip 2")
        assertEquals("Can skip 2", attendanceWidgetLabel(spare, insights = true, skips = true))
        assertEquals("9/10", attendanceWidgetLabel(spare, insights = true, skips = false))
    }

    @Test
    fun updatedAtMsSaturatesInsteadOfWrapping() {
        assertEquals(1_700_000_000_000L, widgetUpdatedAtMs(1_700_000_000L))
        assertEquals(Long.MAX_VALUE / 1000 * 1000, widgetUpdatedAtMs(Long.MAX_VALUE))
        assertEquals(Long.MIN_VALUE / 1000 * 1000, widgetUpdatedAtMs(Long.MIN_VALUE))
    }
}
