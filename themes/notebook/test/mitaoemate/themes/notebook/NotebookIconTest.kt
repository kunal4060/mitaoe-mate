package mitaoemate.themes.notebook

import androidx.compose.ui.graphics.luminance
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame
import kotlin.test.assertTrue

class NotebookIconTest {
    @Test
    fun navAndHubAliasesResolveToTheSameNotebookIcon() {
        assertSame(notebookIcon("timetable"), notebookIcon("p_tt"))
        assertSame(notebookIcon("attendance"), notebookIcon("p_att"))
        assertSame(notebookIcon("more"), notebookIcon("p_more"))
        assertSame(notebookIcon("erp"), notebookIcon("erp"))
        listOf("settings", "exams", "marks", "grades", "calendar", "docs", "profile", "course-registered")
            .forEach { id -> assertNotNull(notebookIcon(id), id) }
    }

    @Test
    fun unknownFeatureKeepsTheDefaultIcon() {
        assertNull(notebookIcon("fees"))
        assertNull(notebookIcon(""))
    }

    @Test
    fun sliderMathsSurvivesWiderThanFloatRange() {
        // Span 6e38 overflows Float to infinity; fraction/value must stay finite.
        assertEquals(0.5f, notebookSliderFraction(0f, -3e38f, 3e38f), 1e-6f)
        assertEquals(0f, notebookSliderValue(0.5f, -3e38f, 3e38f), 1e30f)
        assertEquals(-3e38f, notebookSliderValue(0f, -3e38f, 3e38f))
        assertEquals(3e38f, notebookSliderValue(1f, -3e38f, 3e38f))
        assertTrue(notebookSliderValue(Float.NaN, -3e38f, 3e38f).isFinite())
        assertEquals(0f, notebookSliderFraction(Float.NaN, 0f, 1f))
        assertEquals(0.25f, notebookSliderFraction(2.5f, 0f, 10f), 1e-6f)
        assertEquals(2.5f, notebookSliderValue(0.25f, 0f, 10f), 1e-6f)
    }

    @Test
    fun newFeatureIdsHaveThemedIconsAndDeadCoursepageIsGone() {
        listOf("assignments", "course-registered", "exam-registration", "placement", "write", "mentor", "grievance", "feedback", "student-detail", "dashboard", "admit-card").forEach { id ->
            assertNotNull(notebookIcon(id), id)
        }
        assertNull(notebookIcon("coursepage"))
    }

    @Test
    fun fixedRolesAreIdenticalAcrossModesAndReadable() {
        val resolve = NotebookPack.palettes.single().resolve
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
