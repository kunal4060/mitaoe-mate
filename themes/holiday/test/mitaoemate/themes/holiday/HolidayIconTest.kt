package mitaoemate.themes.holiday

import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

class HolidayIconTest {
    @Test
    fun navAndHubAliasesResolveToTheSameFestiveIcon() {
        assertSame(holidayIcon("timetable"), holidayIcon("p_tt"))
        assertSame(holidayIcon("attendance"), holidayIcon("p_att"))
        assertSame(holidayIcon("more"), holidayIcon("p_more"))
        listOf("settings", "exams", "grades", "calendar").forEach { id ->
            assertNotNull(holidayIcon(id), id)
        }
    }

    @Test
    fun unknownFeatureKeepsTheDefaultIcon() {
        assertNull(holidayIcon("fees"))
        assertNull(holidayIcon(""))
    }

    @Test
    fun sliderMathsSurvivesWiderThanFloatRange() {
        // Span 6e38 overflows Float to infinity; fraction/value must stay finite.
        assertEquals(0.5f, holidaySliderFraction(0f, -3e38f, 3e38f), 1e-6f)
        assertEquals(0f, holidaySliderValue(0.5f, -3e38f, 3e38f), 1e30f)
        assertEquals(-3e38f, holidaySliderValue(0f, -3e38f, 3e38f))
        assertEquals(3e38f, holidaySliderValue(1f, -3e38f, 3e38f))
        assertTrue(holidaySliderValue(Float.NaN, -3e38f, 3e38f).isFinite())
        assertEquals(0f, holidaySliderFraction(Float.NaN, 0f, 1f))
        assertEquals(0f, holidaySliderFraction(0.5f, Float.NaN, 1f))
        assertEquals(0f, holidaySliderFraction(0.5f, Float.NEGATIVE_INFINITY, Float.POSITIVE_INFINITY))
        assertEquals(1f, holidaySliderValue(0.5f, 1f, 0f))
        assertEquals(0f, holidaySliderValue(0.5f, Float.NaN, 1f))
        assertEquals(0f, holidaySliderFraction(5f, 5f, 5f))
        assertEquals(0.25f, holidaySliderFraction(2.5f, 0f, 10f), 1e-6f)
        assertEquals(2.5f, holidaySliderValue(0.25f, 0f, 10f), 1e-6f)
    }

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(holidayIcon(id), id)
        }
        assertNull(holidayIcon("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = HolidayPack.palettes.single().resolve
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
