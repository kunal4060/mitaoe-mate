package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * Per-page semester choice (AttendanceSemester.kt): the ERP puts
 * the semester dropdown on Attendance Details itself (current
 * shown, earlier offered), with no global picker. The app's
 * attendance fetch cannot request an earlier semester yet (the
 * page spec's builder is recon_pending; Query.term only keys the
 * cache), so the selector is honestly current-only and disabled —
 * these tests pin that no earlier semester is offered or invented,
 * and the label comes only from the record's printed labels.
 */
class AttendanceSemesterTest {
    private fun record(semester: String?, session: String?) = AttendanceRecord(
        semester = semester,
        session = session,
        summaryTotal = 0u,
        summaryPresent = 0u,
        summaryAbsent = 0u,
        summaryOd = 0u,
        summaryPercent = null,
        summaryMatchesCourses = true,
        courses = emptyList(),
        fetchedAtUnix = 0uL,
    )

    @Test
    fun selectorIsDisabledUntilTheErpDropdownRequestIsCaptured() {
        // Even a record naming its semester cannot enable the
        // selector: enabling it would fetch the current page and
        // relabel it as the picked semester.
        assertFalse(attendanceSemesterChoice(record("III", "DECEMBER 2026"), demo = false).selectorEnabled)
        assertFalse(attendanceSemesterChoice(record(null, null), demo = false).selectorEnabled)
        assertFalse(attendanceSemesterChoice(record("III", null), demo = true).selectorEnabled)
    }

    @Test
    fun labelComesFromTheRecordsPrintedSemesterAndSession() {
        assertEquals(
            "Semester III · DECEMBER 2026",
            attendanceSemesterChoice(record("III", "DECEMBER 2026"), demo = false).currentLabel,
        )
        // A label that already says Sem… rides verbatim, never
        // double-prefixed.
        assertEquals(
            "Sem III",
            attendanceSemesterChoice(record("Sem III", null), demo = false).currentLabel,
        )
        assertEquals(
            "Semester 3",
            attendanceSemesterChoice(record(" 3 ", "  "), demo = false).currentLabel,
        )
    }

    @Test
    fun unprintedSemesterIsCurrentNeverAnInventedNumeral() {
        // The real parser captures no semester label yet; the page
        // the ERP opens is the current semester, and no I/II/III is
        // guessed for a student whose options were never read.
        assertEquals(
            "Current semester",
            attendanceSemesterChoice(record(null, null), demo = false).currentLabel,
        )
        assertEquals(
            "Current semester · DECEMBER 2026",
            attendanceSemesterChoice(record("", "DECEMBER 2026"), demo = false).currentLabel,
        )
    }

    @Test
    fun noteExplainsCurrentOnlyAndKeepsDemoAndRealCopyApart() {
        val real = attendanceSemesterChoice(record("III", null), demo = false).note
        assertTrue(real.contains("Only the current semester is shown"))
        assertTrue(real.contains("Attendance Details dropdown"))
        assertTrue(real.contains("can't fetch them yet"))
        val demo = attendanceSemesterChoice(record("III", null), demo = true).note
        assertTrue(demo.contains("Demo data"))
        assertFalse(demo.contains("ERP"))
    }
}
