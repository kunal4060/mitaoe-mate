package mitaoemate.themes.cyberpunk

import androidx.compose.ui.graphics.luminance
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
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

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(CyberpunkIcons.forId(id), id)
        }
        assertNull(CyberpunkIcons.forId("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = CyberpunkPack.palettes.single().resolve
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
