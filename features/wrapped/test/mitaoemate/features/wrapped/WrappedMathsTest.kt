package mitaoemate.features.wrapped

import kotlin.test.Test
import kotlin.test.assertEquals

class WrappedMathsTest {
    @Test
    fun formatFixedRoundsAndKeepsSign() {
        assertEquals("8.75", formatFixed(8.746, 2))
        assertEquals("8.75", formatFixed(8.7451, 2))
        assertEquals("-1.5", formatFixed(-1.5, 1))
        assertEquals("0.0", formatFixed(-0.01, 1))
        assertEquals("9", formatFixed(8.6, 0))
    }

    @Test
    fun formatFixedNeverCrashesOnNonFinite() {
        // roundToLong throws on NaN/Infinity; the slide must show a dash.
        assertEquals("—", formatFixed(Double.NaN, 2))
        assertEquals("—", formatFixed(Double.POSITIVE_INFINITY, 2))
        assertEquals("—", credits(Double.NaN))
    }

    @Test
    fun creditsDropAWholeFraction() {
        assertEquals("25", credits(25.0))
        assertEquals("24.5", credits(24.5))
    }

    @Test
    fun hoursRoundedNeverWrapsASaturatedTotal() {
        assertEquals(2, hoursRounded(90))
        assertEquals(35791394, hoursRounded(Int.MAX_VALUE))
        // Negative minutes coerce to no hours, never a negative total
        // (the implementation clamps at zero before rounding).
        assertEquals(0, hoursRounded(-90))
    }

    @Test
    fun driftScaleFiguresStayScientific() {
        // roundToLong/toLong saturate at Long.MAX_VALUE: a drift-scale
        // figure must not print as a fabricated 92233720368547758.07.
        assertEquals((1e308).toString(), formatFixed(1e308, 2))
        assertEquals((1e308).toString(), credits(1e308))
    }
}
