package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import mitaoemate.core.Semester

class SemesterOptionsTest {
    private fun semester(id: String, name: String, season: String = name, year: String = "", note: String = "") =
        Semester(id = id, name = name, season = season, year = year, note = note)

    @Test
    fun singleRealSemesterIsFixedLabelOnly() {
        // The real ERP has no global picker: Semester III is the only
        // option, so no change can be offered and the label is its
        // full ERP name.
        val current = semester("DEC2026-III", "Semester III (DECEMBER 2026)")
        assertFalse(canChangeSemester(listOf(current)))
        assertEquals("Semester III (DECEMBER 2026)", fixedSemesterLabel(current))
    }

    @Test
    fun duplicatesAndBlankIdsAreStillOneOption() {
        val current = semester("DEC2026-III", "Semester III (DECEMBER 2026)")
        val repeated = listOf(current, current.copy(), semester("", "Ghost"), semester("  ", "Ghost"))
        assertEquals(listOf(current), semesterOptions(repeated))
        assertFalse(canChangeSemester(repeated))
    }

    @Test
    fun moreThanOneDistinctOptionKeepsThePicker() {
        // Demo/backup lists carry several semesters: changing stays.
        val demo = listOf(
            semester("AP2026272", "Winter Semester 2026-27", season = "Winter", year = "2026-27"),
            semester("AP2026271", "Fall Semester 2026-27", season = "Fall", year = "2026-27"),
        )
        assertTrue(canChangeSemester(demo))
        assertEquals(demo, semesterOptions(demo))
    }

    @Test
    fun noOptionsCannotChange() {
        assertFalse(canChangeSemester(emptyList()))
        assertFalse(canChangeSemester(listOf(semester("", "Ghost"))))
        assertEquals(emptyList(), semesterOptions(listOf(semester(" ", "Ghost"))))
    }

    @Test
    fun fixedLabelFallsBackToSplitFields() {
        val split = semester("AP2026272", "", season = "Winter", year = "2026-27", note = "Freshers")
        assertEquals("Winter 2026-27 (Freshers)", fixedSemesterLabel(split))
        // ERP whitespace is collapsed, not shown raw in the label.
        val padded = semester("DEC2026-III", "  Semester   III\n(DECEMBER 2026) ")
        assertEquals("Semester III (DECEMBER 2026)", fixedSemesterLabel(padded))
    }
}
