package mitaoemate.themes.cyberpunk

import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class CyberCutTest {
    @Test
    fun majorCutClampsToHalfTheShortSide() {
        assertEquals(20f, majorCut(width = 100f, height = 40f, cutPx = 30f))
        assertEquals(10f, majorCut(width = 100f, height = 40f, cutPx = 10f))
        assertEquals(0f, majorCut(width = 100f, height = 40f, cutPx = -5f))
        assertEquals(0f, majorCut(width = -100f, height = -40f, cutPx = 10f))
    }

    @Test
    fun nonFiniteInputsFallBackToNoCut() {
        // coerceIn passes NaN through; the helpers must not hand NaN to a Path.
        assertEquals(0f, majorCut(width = 100f, height = 40f, cutPx = Float.NaN))
        assertEquals(0f, majorCut(width = Float.NaN, height = 40f, cutPx = 10f))
        assertEquals(0f, minorCut(major = Float.NaN, asymmetric = true))
        assertEquals(0f, octFraction(Float.NaN))
    }

    @Test
    fun sliderMathsSurvivesRangesWiderThanFloatMax() {
        // Span of -3e38..3e38 overflows Float to infinity; fraction/value were NaN.
        assertEquals(0.5f, cyberSliderFraction(value = 0f, lo = -3e38f, hi = 3e38f))
        assertEquals(0f, cyberSliderFraction(value = -3e38f, lo = -3e38f, hi = 3e38f))
        assertEquals(1f, cyberSliderFraction(value = 3e38f, lo = -3e38f, hi = 3e38f))
        assertEquals(0f, cyberSliderValue(norm = 0.5f, lo = -3e38f, hi = 3e38f))
        assertEquals(-3e38f, cyberSliderValue(norm = 0f, lo = -3e38f, hi = 3e38f))
        assertEquals(0f, cyberSliderFraction(value = Float.NaN, lo = 0f, hi = 1f))
        assertEquals(0f, cyberSliderFraction(value = 0.5f, lo = Float.NaN, hi = 1f))
        assertEquals(0f, cyberSliderFraction(value = 0.5f, lo = Float.NEGATIVE_INFINITY, hi = Float.POSITIVE_INFINITY))
        assertEquals(1f, cyberSliderValue(norm = 0.5f, lo = 1f, hi = 0f))
        assertEquals(0f, cyberSliderValue(norm = 0.5f, lo = Float.NaN, hi = 1f))
        assertEquals(0f, cyberSliderFraction(value = 5f, lo = 5f, hi = 5f))
    }

    @Test
    fun minorCutIsShallowerOnlyWhenAsymmetric() {
        assertEquals(10f, minorCut(major = 10f, asymmetric = false))
        assertTrue(abs(minorCut(major = 10f, asymmetric = true) - 4f) < 0.001f)
        assertEquals(0f, minorCut(major = 0f, asymmetric = true))
    }
}
