package mitaoemate.themes.notebook

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame

class NotebookIconTest {
    @Test
    fun navAndHubAliasesResolveToTheSameNotebookIcon() {
        assertSame(notebookIcon("timetable"), notebookIcon("p_tt"))
        assertSame(notebookIcon("attendance"), notebookIcon("p_att"))
        assertSame(notebookIcon("more"), notebookIcon("p_more"))
        assertSame(notebookIcon("erp"), notebookIcon("vtop"))
        listOf("settings", "exams", "marks", "grades", "calendar", "docs", "profile", "coursepage")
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
}
