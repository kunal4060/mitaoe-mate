package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.ErpAttendanceCourse

private fun course(
    code: String,
    erpPercent: Float? = null,
    computedPercent: Float? = null,
    total: UInt = 10u,
    present: UInt = 0u,
    skippable: UInt? = null,
    classesNeeded: UInt? = null,
) = ErpAttendanceCourse(
    courseCode = code,
    courseName = "Course",
    courseType = "Theory",
    component = null,
    facultyName = null,
    classesTotal = total,
    classesPresent = present,
    classesAbsent = total - present,
    classesOd = null,
    erpPercent = erpPercent,
    computedPercent = computedPercent,
    countsAddUp = true,
    skippable = skippable,
    classesNeeded = classesNeeded,
)

class AttendanceWidgetOrderTest {
    @Test
    fun orderIsLowestErpPercentFirstNoneHeldAndUnreportedLast() {
        val low = course("AAA", erpPercent = 40.0f)
        val high = course("BBB", erpPercent = 90.0f)
        val unreported = course("CCC")
        val noneHeld = course("DDD", erpPercent = 10.0f, total = 0u)
        val drifted = course("EEE", erpPercent = Float.NaN)
        val ordered = attendanceWidgetOrder(
            listOf(high, unreported, noneHeld, drifted, low),
            insights = true,
        )
        assertEquals(
            listOf("AAA", "BBB", "CCC", "EEE", "DDD"),
            ordered.map { it.courseCode },
        )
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
        // ERP printed a figure that disagrees with the computed one:
        // the printed figure wins, at its own precision.
        assertEquals(
            "87.5%",
            attendanceWidgetPercent(course("AAA", erpPercent = 87.5f, computedPercent = 85.0f)),
        )
        // ERP printed none (or a drifted non-finite figure): no figure
        // on the widget, even though a computed percent exists.
        assertEquals(
            "–",
            attendanceWidgetPercent(course("CCC", computedPercent = 85.0f)),
        )
        assertEquals(
            "–",
            attendanceWidgetPercent(course("DDD", erpPercent = Float.NaN, computedPercent = 85.0f)),
        )
    }

    @Test
    fun nonFinitePercentLabelsAsNoFigure() {
        assertEquals("71.4%", widgetErpPercentLabel(71.4))
        assertEquals("–", widgetErpPercentLabel(null))
        assertEquals("–", widgetErpPercentLabel(Double.NaN))
        assertEquals("–", widgetErpPercentLabel(Double.POSITIVE_INFINITY))
        assertEquals("–", widgetErpPercentLabel(Double.NEGATIVE_INFINITY))
    }

    @Test
    fun outOfRangePercentClampsLikeTheApp() {
        assertEquals("100%", widgetErpPercentLabel(104.0))
        assertEquals("0%", widgetErpPercentLabel(-3.0))
        assertEquals("100%", widgetErpPercentLabel(1e20))
        assertEquals("0%", widgetErpPercentLabel(-1e20))
        assertEquals("74.6%", widgetErpPercentLabel(74.6))
        assertEquals("74.99%", widgetErpPercentLabel(74.99))
    }

    @Test
    fun unknownRuleLabelIsCountsNeverAdvice() {
        // Threshold/OD rule unmeasured: verdicts are null and the
        // label is ERP's counts, however the percent reads.
        val course = course("AAA", erpPercent = 40.0f, present = 4u)
        assertEquals("4/10", attendanceWidgetLabel(course, insights = true, skips = true))
        assertEquals("4/10", attendanceWidgetLabel(course, insights = false, skips = false))
        assertEquals(
            "No classes yet",
            attendanceWidgetLabel(course("BBB", total = 0u), insights = true, skips = true),
        )
    }

    @Test
    fun measuredVerdictLabelsAsIs() {
        val behind = course("AAA", present = 5u, skippable = 0u, classesNeeded = 3u)
        assertEquals("Attend 3", attendanceWidgetLabel(behind, insights = true, skips = false))
        val spare = course("BBB", present = 9u, skippable = 2u, classesNeeded = 0u)
        assertEquals("Can skip 2", attendanceWidgetLabel(spare, insights = true, skips = true))
        assertEquals("9/10", attendanceWidgetLabel(spare, insights = true, skips = false))
        val edge = course("CCC", present = 8u, skippable = 0u, classesNeeded = 0u)
        assertEquals("Don't skip", attendanceWidgetLabel(edge, insights = true, skips = true))
    }

    @Test
    fun updatedAtMsSaturatesInsteadOfWrapping() {
        assertEquals(1_700_000_000_000L, widgetUpdatedAtMs(1_700_000_000L))
        assertEquals(Long.MAX_VALUE / 1000 * 1000, widgetUpdatedAtMs(Long.MAX_VALUE))
        assertEquals(Long.MIN_VALUE / 1000 * 1000, widgetUpdatedAtMs(Long.MIN_VALUE))
    }
}
