package mitaoemate.themes.holiday

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertSame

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
}
