package mitaoemate.themes.retropixel

import kotlin.test.Test
import kotlin.test.assertEquals

class PixelFrameClampTest {
    @Test
    fun notchStepNeverEatsMoreThanAThirdOfTheShortSide() {
        assertEquals(19f, clampNotchStep(width = 90f, height = 60f, stepPx = 100f))
        assertEquals(5f, clampNotchStep(width = 30f, height = 30f, stepPx = 5f))
        assertEquals(0f, clampNotchStep(width = 30f, height = 30f, stepPx = -5f))
        assertEquals(0f, clampNotchStep(width = 2f, height = 2f, stepPx = 5f))
    }

    @Test
    fun nonFiniteInputsFallBackToSharpRectangle() {
        // coerceIn passes NaN through; the clamps must not hand NaN to a Path.
        assertEquals(0f, clampNotchStep(width = 90f, height = 60f, stepPx = Float.NaN))
        assertEquals(0f, clampNotchStep(width = Float.NaN, height = 60f, stepPx = 5f))
        assertEquals(0f, clampOctagonStep(width = 100f, height = 50f, stepPx = Float.NaN))
        assertEquals(0f, clampOctagonStep(width = 100f, height = Float.POSITIVE_INFINITY, stepPx = Float.POSITIVE_INFINITY))
    }

    @Test
    fun sliderMathsSurvivesRangesWiderThanFloatMax() {
        assertEquals(0.5f, pixelSliderFraction(value = 0f, lo = -3e38f, hi = 3e38f))
        assertEquals(0f, pixelSliderValue(norm = 0.5f, lo = -3e38f, hi = 3e38f))
        assertEquals(3e38f, pixelSliderValue(norm = 1f, lo = -3e38f, hi = 3e38f))
        assertEquals(0f, pixelSliderFraction(value = Float.NaN, lo = 0f, hi = 1f))
        assertEquals(0f, pixelSliderFraction(value = 0.5f, lo = Float.NaN, hi = 1f))
        assertEquals(0f, pixelSliderFraction(value = 0.5f, lo = Float.NEGATIVE_INFINITY, hi = Float.POSITIVE_INFINITY))
        assertEquals(1f, pixelSliderValue(norm = 0.5f, lo = 1f, hi = 0f))
        assertEquals(0f, pixelSliderValue(norm = 0.5f, lo = Float.NaN, hi = 1f))
    }

    @Test
    fun roundPxOrZeroSurvivesNonFiniteInput() {
        // Float.NaN.roundToInt() throws; frame step/border/shadow snap through this.
        assertEquals(0f, roundPxOrZero(Float.NaN))
        assertEquals(0f, roundPxOrZero(Float.POSITIVE_INFINITY))
        assertEquals(3f, roundPxOrZero(2.6f))
        assertEquals(-2f, roundPxOrZero(-2.4f))
    }

    @Test
    fun octagonStepNeverEatsMoreThanAFifthOfTheShortSide() {
        assertEquals(10f, clampOctagonStep(width = 100f, height = 50f, stepPx = 100f))
        assertEquals(1f, clampOctagonStep(width = 9f, height = 9f, stepPx = 5f))
        assertEquals(0f, clampOctagonStep(width = 100f, height = 50f, stepPx = -1f))
    }
}
