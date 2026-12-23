package mitaoemate.features.marks

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import mitaoemate.core.ScoreBand

class ScoreTest {
    @Test
    fun marksRoundsHalfUpAndStripsTrailingZeros() {
        assertEquals("0", 0.0.marks())
        assertEquals("0", (-0.0).marks())
        assertEquals("0", (-0.001).marks())
        assertEquals("0", 0.0049.marks())
        assertEquals("0.01", 0.005.marks())
        assertEquals("0", 1.5e-4.marks())
        assertEquals("10", 10.0.marks())
        assertEquals("10.5", 10.50.marks())
        assertEquals("10.25", 10.25.marks())
        assertEquals("12.35", 12.345.marks())
        assertEquals("10.26", 10.255.marks())
        assertEquals("100", 99.995.marks())
        assertEquals("-1.26", (-1.255).marks())
        assertEquals("12500000", 1.25e7.marks())
    }

    @Test
    fun percentLabelRoundsHalfUpToWholePercent() {
        assertEquals("0%", 0.0.percentLabel())
        assertEquals("0%", (-0.0).percentLabel())
        assertEquals("0%", (-0.001).percentLabel())
        assertEquals("0%", 0.49.percentLabel())
        assertEquals("1%", 0.5.percentLabel())
        assertEquals("-1%", (-0.5).percentLabel())
        assertEquals("74%", 74.49.percentLabel())
        assertEquals("75%", 74.5.percentLabel())
        assertEquals("100%", 99.5.percentLabel())
    }

    @Test
    fun nonFiniteAndDriftScaleFiguresStayBounded() {
        // An obtained/max ratio (or a sum) overflowing Double range
        // must not reach a chip/total as "Infinity%"/"Infinity", and a
        // drift-scale finite figure must not expand to 300 digits.
        assertEquals("–", Double.POSITIVE_INFINITY.marks())
        assertEquals("–", Double.NaN.marks())
        assertEquals("–", Double.POSITIVE_INFINITY.percentLabel())
        assertEquals("–", Double.NaN.percentLabel())
        assertEquals((1e308).toString(), 1e308.marks())
        assertEquals("${(1e20).toString()}%", 1e20.percentLabel())
    }

    // ERP Internal Marks: Assessment Type, Marks Obtained, Max Marks
    // only. Course totals/percents arrive resolved on the bridge
    // record; the only display maths left is a component's own
    // obtained/max percentage and its band.

    @Test
    fun componentPercentIsObtainedOverPrintedMax() {
        val component = MarksComponentRecord("Quiz 1", obtained = 18f, max = 20f, isDeclared = true)
        assertEquals(90.0, component.percent)
        assertEquals("18 / 20", component.scoreLabel)
    }

    @Test
    fun undeclaredComponentHasNoPercentAndNoFakeZero() {
        val component = MarksComponentRecord("Quiz 1", obtained = null, max = 20f, isDeclared = false)
        assertNull(component.percent)
        assertEquals("Not declared", component.scoreLabel)
    }

    @Test
    fun obtainedOnlyComponentShowsFigureWithoutPercent() {
        // The real tab prints obtained only: no max, no percent.
        val component = MarksComponentRecord("Internal Assessment 1", obtained = 24f, max = null, isDeclared = true)
        assertNull(component.percent)
        assertEquals("24", component.scoreLabel)
    }

    @Test
    fun corruptFiguresHaveNoPercent() {
        val negative = MarksComponentRecord("Quiz 1", obtained = -5f, max = 20f, isDeclared = true)
        assertNull(negative.percent)
        val zeroMax = MarksComponentRecord("Quiz 1", obtained = 5f, max = 0f, isDeclared = true)
        assertNull(zeroMax.percent)
        assertNull(zeroMax.validMax)
    }

    @Test
    fun undeclaredComponentWithFiguresHasNoPercent() {
        // Figures on an undeclared component are not a declared
        // result: no percent chip/bar/TalkBack percent may be
        // derived from them, and the label stays "Not declared".
        val component = MarksComponentRecord("Quiz 1", obtained = 18f, max = 20f, isDeclared = false)
        assertNull(component.percent)
        assertEquals("Not declared", component.scoreLabel)
        assertEquals(ScoreBand.NOT_POSTED, component.displayBand)
    }

    // Printed obtained fallback: the tab prints an obtained figure
    // before the detail popup joins any components, and with no
    // components the bridge resolves no total — the figure must
    // still render, figure-only, with no percent/max invented.

    private fun course(
        obtained: Float? = null,
        components: List<MarksComponentRecord> = emptyList(),
        obtainedTotal: Float? = null,
        percentOfDeclaredMax: Float? = null,
    ) = MarksCourseRecord(
        courseCode = "CS101",
        courseName = "Data Structures",
        obtained = obtained,
        components = components,
        obtainedTotal = obtainedTotal,
        declaredCount = components.count { it.isDeclared }.toUInt(),
        componentCount = components.size.toUInt(),
        percentOfDeclaredMax = percentOfDeclaredMax,
    )

    @Test
    fun printedObtainedFallsBackFigureOnlyWhenComponentsEmpty() {
        val course = course(obtained = 24f)
        assertEquals(24f, course.obtainedFallback)
        assertEquals(24f, course.displayObtained)
        assertNull(course.displayPercent)
        assertEquals(ScoreBand.NOT_POSTED, course.displayBand)
    }

    @Test
    fun fallbackWithholdsPercentEvenIfRecordCarriesOne() {
        // No components joined means no declared maximum for a
        // percent to be of, whatever the record carries.
        val course = course(obtained = 24f, percentOfDeclaredMax = 80f)
        assertEquals(24f, course.displayObtained)
        assertNull(course.displayPercent)
        assertEquals(ScoreBand.NOT_POSTED, course.displayBand)
    }

    @Test
    fun bridgeTotalWinsOverPrintedObtained() {
        val course = course(obtained = 24f, obtainedTotal = 32f, percentOfDeclaredMax = 80f)
        assertNull(course.obtainedFallback)
        assertEquals(32f, course.displayObtained)
        assertEquals(80f, course.displayPercent)
    }

    @Test
    fun noFallbackOnceComponentsAreJoined() {
        // Components present but nothing declared: the rows say
        // "Not declared", and the printed figure is not shown
        // alongside them as if it were their total.
        val undeclared = MarksComponentRecord("Quiz 1", obtained = null, max = null, isDeclared = false)
        val course = course(obtained = 24f, components = listOf(undeclared))
        assertNull(course.obtainedFallback)
        assertNull(course.displayObtained)
    }

    @Test
    fun absentOrNonFinitePrintedObtainedHasNoFallback() {
        assertNull(course().displayObtained)
        assertNull(course(obtained = Float.NaN).displayObtained)
        assertNull(course(obtained = Float.POSITIVE_INFINITY).displayObtained)
    }
}
