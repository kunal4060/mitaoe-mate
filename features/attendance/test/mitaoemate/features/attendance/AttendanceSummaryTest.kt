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

private fun record(vararg rows: CourseAbsentOdRecord) =
    AttendanceBridgeRecord(summary(), rows.toList())

class AttendanceSummaryTest {
    @Test
    fun seamCarriesNoInventedRecordUntilFfiLands() {
        // The legacy FFI record has no summary/absent/OD fields and
        // ErpAttendance is not exposed to Kotlin yet
        // (AttendanceSummary.kt): the seam must stay null — no
        // summary card, no columns, no derived figures — until the
        // FFI increment feeds it. This failing is the tripwire to
        // wire the real record, not to fill in numbers by hand.
        assertNull(AttendanceBridgeSeam.record)
        assertNull(absentOdFor("CSE1001", isLab = false, AttendanceBridgeSeam.record))
    }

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

    @Test
    fun matchingNarrowsByTheoryLabLabel() {
        val theory = CourseAbsentOdRecord("CSE1001", "Theory", absent = 3, od = null)
        val lab = CourseAbsentOdRecord("CSE1001", "Lab", absent = 1, od = 2)
        val bridge = record(theory, lab)
        // Same code, two rows: each course gets its own columns.
        assertEquals(theory, absentOdFor("CSE1001", isLab = false, bridge))
        assertEquals(lab, absentOdFor("CSE1001", isLab = true, bridge))
        // Code spelling is the same ERP code in both records:
        // trim/case differences still match.
        assertEquals(theory, absentOdFor(" cse1001 ", isLab = false, bridge))
    }

    @Test
    fun matchingRefusesAmbiguityAndUnknownCodes() {
        val row = CourseAbsentOdRecord("CSE1001", "Theory", absent = 3, od = null)
        // Duplicate rows for one course: guessing would put one
        // row's absences on the card, so no columns at all.
        assertNull(absentOdFor("CSE1001", isLab = false, record(row, row.copy(absent = 4))))
        // No row for the code, and a blank code, match nothing.
        assertNull(absentOdFor("MAT1010", isLab = false, record(row)))
        assertNull(absentOdFor("  ", isLab = false, record(row)))
        assertNull(absentOdFor("CSE1001", isLab = false, null))
    }

    @Test
    fun unknownTypeLabelMatchesOnCodeAloneOnlyWhenSoleCandidate() {
        // ERP printed a type label that is neither Theory nor Lab
        // (kept verbatim in the bridge record): a sole row for the
        // code still matches, for either legacy kind.
        val other = CourseAbsentOdRecord("CSE1001", "Tutorial", absent = 2, od = null)
        assertEquals(other, absentOdFor("CSE1001", isLab = false, record(other)))
        assertEquals(other, absentOdFor("CSE1001", isLab = true, record(other)))
        // Beside a Theory row it is ambiguous for the theory course:
        // no columns rather than a coin flip.
        val theory = CourseAbsentOdRecord("CSE1001", "Theory", absent = 3, od = null)
        assertNull(absentOdFor("CSE1001", isLab = false, record(other, theory)))
        // The lab course still has exactly one candidate.
        assertEquals(other, absentOdFor("CSE1001", isLab = true, record(other, theory)))
    }
}
