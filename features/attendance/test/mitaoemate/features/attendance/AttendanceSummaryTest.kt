package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

private fun summary(
    total: Int = 130,
    present: Int = 116,
    absent: Int = 12,
    od: Int = 2,
    percent: Double? = 89.23,
    matchesCourses: Boolean = true,
) = AttendanceSummaryRecord(total, present, absent, od, percent, matchesCourses)

class AttendanceSummaryTest {
    @Test
    fun overallCellsAreErpSummaryVerbatimNotRowSums() {
        // Summary boxes deliberately disagree with any row sum a
        // reader might compute (116 + 12 + 2 != 130 is ERP's print,
        // e.g. a partial table): cells read the summary record
        // exactly, in ERP's column order, never a recomputed total.
        assertEquals(
            listOf(
                SummaryCell("Total", "130"),
                SummaryCell("Present", "116"),
                SummaryCell("Absent", "12"),
                SummaryCell("OD", "2"),
            ),
            overallSummaryCells(summary()),
        )
    }

    @Test
    fun overallPercentKeepsErpPrecisionAndDashWhenUnprinted() {
        assertEquals("89.23%", summary(percent = 89.23).percentLabel())
        assertEquals("85%", summary(percent = 85.0).percentLabel())
        // No printed figure: dash, never a computed present/total.
        assertEquals("–", summary(percent = null).percentLabel())
        assertEquals("–", summary(percent = Double.NaN).percentLabel())
        // Drifted out-of-range: dash, never clamped into an invented
        // 0%/100% ERP did not print.
        assertEquals("–", summary(percent = 150.0).percentLabel())
        assertEquals("–", summary(percent = -1.0).percentLabel())
        assertEquals("100%", summary(percent = 100.0).percentLabel())
        assertEquals("0%", summary(percent = 0.0).percentLabel())
        // Trailing zeros ERP may print are not invented back.
        assertEquals("85.5%", summary(percent = 85.50).percentLabel())
    }

    @Test
    fun absentOdColumnsVerbatimWithDashForUnprintedOd() {
        // Shape A: no per-subject OD column. Unknown is "–", never
        // "0", and absent is ERP's column as printed.
        assertEquals(
            listOf(SummaryCell("Absent", "3"), SummaryCell("OD", "–")),
            absentOdCells(CourseAbsentOdRecord("CSE1001", "Theory", absent = 3, od = null)),
        )
        // Shape B printed a real zero OD: that zero is data.
        assertEquals(
            listOf(SummaryCell("Absent", "0"), SummaryCell("OD", "0")),
            absentOdCells(CourseAbsentOdRecord("CSE1001", "Theory", absent = 0, od = 0)),
        )
        assertEquals(
            listOf(SummaryCell("Absent", "3"), SummaryCell("OD", "1")),
            absentOdCells(CourseAbsentOdRecord("CSE1001", "Theory", absent = 3, od = 1)),
        )
    }

    @Test
    fun absentOdDescriptionSaysUnprintedOdOutLoud() {
        assertEquals(
            "3 absent, OD not printed",
            absentOdDescription(CourseAbsentOdRecord("CSE1001", "Theory", 3, null)),
        )
        assertEquals(
            "3 absent, 0 on duty",
            absentOdDescription(CourseAbsentOdRecord("CSE1001", "Theory", 3, 0)),
        )
    }

    @Test
    fun driftedNegativeCountsReadAsNone() {
        // Bridge counts are u32; a negative in the mirror is drift
        // and reads as none, like every other count on the screen.
        assertEquals(
            listOf(
                SummaryCell("Total", "0"),
                SummaryCell("Present", "0"),
                SummaryCell("Absent", "0"),
                SummaryCell("OD", "0"),
            ),
            overallSummaryCells(summary(total = -1, present = -2, absent = -3, od = -4)),
        )
        assertEquals(
            listOf(SummaryCell("Absent", "0"), SummaryCell("OD", "0")),
            absentOdCells(CourseAbsentOdRecord("CSE1001", "Theory", absent = -3, od = -1)),
        )
    }

    @Test
    fun mismatchNoteOnlyWhenBridgeFlagsSummaryAgainstRows() {
        assertNull(summaryMismatchNote(summary(matchesCourses = true)))
        assertEquals(
            "ERP's summary doesn't match the course rows below — both are shown as printed.",
            summaryMismatchNote(summary(matchesCourses = false)),
        )
    }

}
