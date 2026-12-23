package mitaoemate.themes.retropixel

import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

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

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(PixelIcons.forId(id), id)
        }
        assertNull(PixelIcons.forId("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = RetroPixelPack.palettes.single().resolve
        val light = resolve(false, false).first
        val dark = resolve(true, false).first
        val pureBlack = resolve(true, true).first
        // Fixed roles do not change with dark/pure-black (M3 definition); before
        // they were omitted and fell back to Material's baseline purple.
        assertEquals(
            listOf(light.primaryFixed, light.primaryFixedDim, light.onPrimaryFixed, light.onPrimaryFixedVariant, light.secondaryFixed, light.secondaryFixedDim, light.onSecondaryFixed, light.onSecondaryFixedVariant, light.tertiaryFixed, light.tertiaryFixedDim, light.onTertiaryFixed, light.onTertiaryFixedVariant),
            listOf(dark.primaryFixed, dark.primaryFixedDim, dark.onPrimaryFixed, dark.onPrimaryFixedVariant, dark.secondaryFixed, dark.secondaryFixedDim, dark.onSecondaryFixed, dark.onSecondaryFixedVariant, dark.tertiaryFixed, dark.tertiaryFixedDim, dark.onTertiaryFixed, dark.onTertiaryFixedVariant),
        )
        assertEquals(
            listOf(light.primaryFixed, light.primaryFixedDim, light.onPrimaryFixed, light.onPrimaryFixedVariant, light.secondaryFixed, light.secondaryFixedDim, light.onSecondaryFixed, light.onSecondaryFixedVariant, light.tertiaryFixed, light.tertiaryFixedDim, light.onTertiaryFixed, light.onTertiaryFixedVariant),
            listOf(pureBlack.primaryFixed, pureBlack.primaryFixedDim, pureBlack.onPrimaryFixed, pureBlack.onPrimaryFixedVariant, pureBlack.secondaryFixed, pureBlack.secondaryFixedDim, pureBlack.onSecondaryFixed, pureBlack.onSecondaryFixedVariant, pureBlack.tertiaryFixed, pureBlack.tertiaryFixedDim, pureBlack.onTertiaryFixed, pureBlack.onTertiaryFixedVariant),
        )
        listOf(
            light.onPrimaryFixed to light.primaryFixed,
            light.onPrimaryFixed to light.primaryFixedDim,
            light.onPrimaryFixedVariant to light.primaryFixed,
            light.onPrimaryFixedVariant to light.primaryFixedDim,
            light.onSecondaryFixed to light.secondaryFixed,
            light.onSecondaryFixed to light.secondaryFixedDim,
            light.onSecondaryFixedVariant to light.secondaryFixed,
            light.onSecondaryFixedVariant to light.secondaryFixedDim,
            light.onTertiaryFixed to light.tertiaryFixed,
            light.onTertiaryFixed to light.tertiaryFixedDim,
            light.onTertiaryFixedVariant to light.tertiaryFixed,
            light.onTertiaryFixedVariant to light.tertiaryFixedDim,
        ).forEach { (fg, bg) ->
            assertTrue(contrastRatio(fg, bg) >= 4.5f, "$fg on $bg")
        }
    }

}

private fun contrastRatio(a: androidx.compose.ui.graphics.Color, b: androidx.compose.ui.graphics.Color): Float {
    val la = a.luminance()
    val lb = b.luminance()
    return (maxOf(la, lb) + 0.05f) / (minOf(la, lb) + 0.05f)
}
