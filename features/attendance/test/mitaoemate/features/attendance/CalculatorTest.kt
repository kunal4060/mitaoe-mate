package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.AttendancePlan
import mitaoemate.core.ClassKind

private fun course(
    attended: Int,
    total: Int,
    safe: Boolean = true,
    canSkip: Int = 0,
    debarred: Boolean = false,
    sessionsHeld: Int = total,
    percent: Double = 0.0,
    advice: String = "",
    mustAttend: Int = 0,
) =
    AttendanceCourse(
        "CSE1001.theory", "AP2026", "ETH", "CSE1001", "Course", ClassKind.THEORY, "PC", "Faculty",
        attended, total, total, attended, sessionsHeld, 0, percent, null, safe, canSkip, mustAttend, advice, debarred, null, null, "",
    )

class CalculatorTest {
    @Test
    fun leftExcludesNotPostedOpenIncludesIt() {
        // 16 still to come, 1 held but not posted: left is 16 everywhere,
        // and must-attend / can-miss split the 17 open classes.
        val plan = AttendancePlan(null, 0, 22, 24, 16, 1, 8, 9, 95.1, emptyList(), false)
        assertEquals(16, plan.left)
        assertEquals(17, plan.open)
    }

    @Test
    fun bestLabelIsExactIntegerFloorFromCounts() {
        // Guide example: (22 + 17) / (24 + 17) = 95.1% reads 95% max.
        val plan = AttendancePlan(null, 0, 22, 24, 16, 1, 8, 9, 95.1, emptyList(), false)
        assertEquals("95%", plan.bestLabel)
        // Just under 75% at huge counts stays 74%, even if the float
        // bestPercent drifted/rounded up to 75.0 beside "short of 75%".
        val huge = AttendancePlan(null, 0, 749_999_999, 1_000_000_000, 0, 0, 0, null, 75.0, emptyList(), false)
        assertEquals("74%", huge.bestLabel)
        // Nothing held or open: no finish figure, not the core's 0.0.
        val none = AttendancePlan(null, 0, 0, 0, 0, 0, 0, 0, 0.0, emptyList(), true)
        assertEquals(null, none.bestLabel)
    }

    @Test
    fun openSaturatesInsteadOfWrappingNegative() {
        // A drifted unposted count near Int.MAX_VALUE: upcoming + unposted
        // saturates, so the outlook/calculator never read open as negative.
        val plan = AttendancePlan(null, 0, 1, 1, 2, Int.MAX_VALUE - 1, 0, 0, 100.0, emptyList(), false)
        assertEquals(2, plan.left)
        assertEquals(Int.MAX_VALUE, plan.open)
    }

    @Test
    fun openNegativeTermsDoNotSubtract() {
        // A drifted negative term is none of that kind, never a
        // subtraction from the other: 16 left with unposted -1 is 16
        // open (must + can-miss split it beside "16 left"), and 10
        // not posted with upcoming -5 is 10 open, not 5.
        assertEquals(16, AttendancePlan(null, 0, 22, 24, 16, -1, 8, 9, 95.1, emptyList(), false).open)
        assertEquals(10, AttendancePlan(null, 0, 22, 24, -5, 10, 8, 9, 95.1, emptyList(), false).open)
    }

    @Test
    fun outlookSpareNeverPromisesPastOpen() {
        // Needing more than every open class is the short-of reading,
        // not "99 needed" beside 16 left; can-miss caps at open.
        assertEquals(
            null to "short of 75%",
            outlookSpare(showSkip = true, safe = false, mustAttend = 99, canMiss = 0, open = 17, threshold = 75),
        )
        assertEquals(
            "17" to "to spare",
            outlookSpare(showSkip = true, safe = true, mustAttend = 0, canMiss = 99, open = 17, threshold = 75),
        )
        // Valid readings pass through: needed below the line, spare at it.
        assertEquals(
            "3" to "needed",
            outlookSpare(showSkip = true, safe = false, mustAttend = 3, canMiss = 14, open = 17, threshold = 75),
        )
        assertEquals(
            "8" to "to spare",
            outlookSpare(showSkip = true, safe = false, mustAttend = 0, canMiss = 8, open = 17, threshold = 75),
        )
        assertNull(outlookSpare(showSkip = false, safe = true, mustAttend = 0, canMiss = 8, open = 17, threshold = 75))
        // Drifted inputs clamp: a negative open is no open classes
        // (0 needed/spare, not "short of"), and the printed threshold
        // is a percent.
        assertEquals(
            "0" to "to spare",
            outlookSpare(showSkip = true, safe = true, mustAttend = 0, canMiss = 8, open = -5, threshold = 75),
        )
        assertEquals(
            null to "short of 100%",
            outlookSpare(showSkip = true, safe = false, mustAttend = null, canMiss = 0, open = 17, threshold = 750),
        )
    }

    @Test
    fun hypotheticalNegativeStepperDoesNotCancelMarkedDays() {
        assertEquals(3, hypothetical(stepper = -5, markedClasses = 3))
        assertEquals(3, hypothetical(stepper = 3, markedClasses = -5))
        assertEquals(0, hypothetical(stepper = -5, markedClasses = -3))
        assertEquals(Int.MAX_VALUE, hypothetical(stepper = Int.MAX_VALUE, markedClasses = 3))
        assertEquals(7, hypothetical(stepper = 4, markedClasses = 3))
    }

    @Test
    fun standingOrdersDebarredFirst() {
        assertEquals(Standing.Debarred, course(0, 0, debarred = true).standing)
        assertEquals(Standing.NoClasses, course(0, 0).standing)
        assertEquals(Standing.Below, course(2, 4, safe = false).standing)
        assertEquals(Standing.Edge, course(3, 4, canSkip = 0).standing)
        assertEquals(Standing.Safe, course(9, 10, canSkip = 2).standing)
    }

    @Test
    fun driftedCountsReadClampedNotNegativeOrAboveHeld() {
        // Negative canSkip is no margin (Edge, "Don't skip"), never Safe
        // beside a "Can skip -1" string; below the line with a drifted
        // mustAttend of 0 still says attend, never "Attend 0".
        val edge = course(3, 4, canSkip = -1, advice = "Can skip -1")
        assertEquals(Standing.Edge, edge.standing)
        assertEquals("Don't skip", edge.advice(showSkip = true))
        // Zero margin with a drifted "Can skip 5" string reads the same.
        assertEquals("Don't skip", course(3, 4, canSkip = 0, advice = "Can skip 5").advice(showSkip = true))
        val below = course(2, 4, safe = false, advice = "Attend 0", mustAttend = 0)
        assertEquals("Attend 1", below.advice(showSkip = true))
        // The verbatim string never outranks the counts it contradicts:
        // "Can skip 5" beside canSkip 2, or below the line at all.
        assertEquals("Can skip 2", course(9, 10, canSkip = 2, advice = "Can skip 5").advice(showSkip = true))
        assertEquals(
            "Attend 2",
            course(2, 4, safe = false, advice = "Can skip 5", mustAttend = 2).advice(showSkip = true),
        )
        // Shown counted sessions clamp into 0..held.
        assertEquals(0, course(-5, 10).countedAttended)
        assertEquals(10, course(-5, 10).countedHeld)
        assertEquals(40, course(50, 40).countedAttended)
        assertEquals(0, course(0, 4, sessionsHeld = -2).countedHeld)
    }

    @Test
    fun corruptCountedZeroReadsNoClassesYet() {
        // Positive total but no counted session (corrupt cache): the same
        // calculated reading as total 0 — never Below/Edge/Safe from
        // drifted safe/canSkip, and no skip advice. Debarred still
        // outranks it, as on the timetable surfaces. percentLabel is not
        // part of that reading: it is the ERP-printed figure only, and
        // this fixture's ERP printed none (reportedPercent is null), so
        // it reads "–" for the corrupt courses and the counted one
        // alike — the computed 75.0 must not be invented into the badge.
        val below = course(0, 4, safe = false, sessionsHeld = 0, percent = 75.0, advice = "Attend 2")
        val edge = course(0, 4, canSkip = 0, sessionsHeld = 0, percent = 75.0, advice = "Don't skip")
        val safe = course(0, 4, canSkip = 2, sessionsHeld = 0, percent = 75.0, advice = "Can skip 2")
        for (corrupt in listOf(below, edge, safe)) {
            assertEquals(Standing.NoClasses, corrupt.standing)
            assertEquals("–", corrupt.percentLabel)
            assertNull(corrupt.advice(showSkip = true))
            assertNull(corrupt.advice(showSkip = false))
        }
        assertEquals(Standing.Debarred, course(0, 4, sessionsHeld = 0, debarred = true).standing)
        // A counted course keeps its standing and advice; its badge
        // still reads "–" until ERP prints a percent.
        val counted = course(3, 4, canSkip = 0, percent = 75.0, advice = "Don't skip")
        assertEquals(Standing.Edge, counted.standing)
        assertEquals("–", counted.percentLabel)
        assertEquals("Don't skip", counted.advice(showSkip = true))
    }

    @Test
    fun debarredSafeCourseGetsNoSkipAdvice() {
        // Debarred outranks Safe: no "Can skip" beside the Debarred
        // pill; below the line the attend figure still shows.
        assertNull(course(9, 10, canSkip = 2, debarred = true).advice(showSkip = true))
        assertEquals(
            "Attend 2",
            course(2, 4, safe = false, mustAttend = 2, debarred = true).advice(showSkip = true),
        )
    }

    @Test
    fun horizonOnlyWhenEveryPlanSharesIt() {
        assertEquals("Exam", unanimousHorizon(listOf("CAT-II", "CAT-II")))
        // CAT-II and FAT both read "Exam" but end on different days.
        assertNull(unanimousHorizon(listOf("CAT-II", "FAT")))
        // One plan running to semester end, disagreeing horizons, a
        // blank horizon, and no plans at all name no horizon.
        assertNull(unanimousHorizon(listOf("CAT-II", null)))
        assertNull(unanimousHorizon(listOf("CAT-II", "  ")))
        assertNull(unanimousHorizon(emptyList()))
    }

    @Test
    fun calendarMonthMathHandlesLeapAndRegularYears() {
        // 1970-01-01 = 0, 1970-01-15 = 14
        assertEquals(0, firstOfMonth(0))
        assertEquals(0, firstOfMonth(14))
        assertEquals(31, daysInMonth(0))

        // 2024-02-01 = 19754 (leap year), 2024-02-29 = 19782
        assertEquals(19754, firstOfMonth(19754))
        assertEquals(19754, firstOfMonth(19782))
        assertEquals(29, daysInMonth(19754))

        // 2025-02-01 = 20120 (non-leap year)
        assertEquals(20120, firstOfMonth(20135))
        assertEquals(28, daysInMonth(20120))

        // 2000-02-01 = 10988 (400-year leap year)
        assertEquals(29, daysInMonth(10988))

        // 2100-02-01 = 47513 (century non-leap year)
        assertEquals(28, daysInMonth(47513))

        // 2026-04-01 = 20544 (30-day month)
        assertEquals(20544, firstOfMonth(20573))

        // Int.MIN_VALUE is the 24th of its month; its first is below
        // the representable range and must clamp, not wrap to a month
        // near Int.MAX_VALUE.
        assertEquals(Int.MIN_VALUE, firstOfMonth(Int.MIN_VALUE))
        assertEquals(30, daysInMonth(20544))
    }
}
