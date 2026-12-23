package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * The attendance semester label (AttendanceSemester.kt): a plain
 * label only, shown only when the ERP record printed a semester.
 * No selector, no disabled chip, no note, and no "Current
 * semester" fallback when nothing was printed.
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
    fun labelComesFromTheRecordsPrintedSemesterAndSession() {
        assertEquals(
            "Semester III · DECEMBER 2026",
            attendanceSemesterLabel(record("III", "DECEMBER 2026")),
        )
        // A label that already says Sem… rides verbatim, never
        // double-prefixed.
        assertEquals(
            "Sem III",
            attendanceSemesterLabel(record("Sem III", null)),
        )
        assertEquals(
            "Semester 3",
            attendanceSemesterLabel(record(" 3 ", "  ")),
        )
    }

    @Test
    fun unprintedSemesterHidesTheRowInsteadOfFallingBack() {
        // No printed semester: no row, and no invented "Current
        // semester" (or numeral) stands in for it.
        assertNull(attendanceSemesterLabel(record(null, null)))
        assertNull(attendanceSemesterLabel(record("", null)))
        assertNull(attendanceSemesterLabel(record("  ", null)))
    }

    @Test
    fun sessionAloneIsNotASemesterLabel() {
        assertNull(attendanceSemesterLabel(record(null, "DECEMBER 2026")))
        assertNull(attendanceSemesterLabel(record("", "DECEMBER 2026")))
    }
}
