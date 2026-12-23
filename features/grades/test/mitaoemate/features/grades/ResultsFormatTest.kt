package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class ResultsFormatTest {
    @Test
    fun fixedFormatsTwoDecimalPlaces() {
        assertEquals("0.00", 0.0.fixed(2))
        assertEquals("0.00", (-0.001).fixed(2))
        assertEquals("8.00", 8.0.fixed(2))
        assertEquals("8.10", 8.1.fixed(2))
        assertEquals("8.35", 8.35.fixed(2))
        assertEquals("10.00", 9.995.fixed(2))
        assertEquals("-0.05", (-0.05).fixed(2))
    }

    @Test
    fun gpaLabelIsVerbatimNeverRoundedToTwoDecimals() {
        // Two printed decimals stay two; one pads, none pads.
        assertEquals("8.42", 8.42f.gpaLabel())
        assertEquals("8.50", 8.5f.gpaLabel())
        assertEquals("10.00", 10f.gpaLabel())
        assertEquals("0.00", 0f.gpaLabel())
        assertEquals("0.00", (-0.0f).gpaLabel())
        // More printed decimals survive: 8.567 is not 8.57, and
        // 9.995 does not round up into a perfect 10.00.
        assertEquals("8.567", 8.567f.gpaLabel())
        assertEquals("9.995", 9.995f.gpaLabel())
        assertEquals("—", Float.NaN.gpaLabel())
        assertEquals("—", Float.POSITIVE_INFINITY.gpaLabel())
    }

    private fun summary(session: String?, section: String? = null) =
        GradesSummaryRecord(session, section, null, null, null, null, null, null, null)

    @Test
    fun summaryTitlesTellSameSessionSemestersApart() {
        // Real shape: two semesters, one session, no semester
        // column printed — position, not an invented semester.
        assertEquals(
            listOf("2025-26 · result 1 of 2", "2025-26 · result 2 of 2"),
            summaryTitles(listOf(summary("2025-26"), summary("2025-26"))),
        )
        assertEquals(
            listOf("2024-25", "2025-26 · A"),
            summaryTitles(listOf(summary("2024-25"), summary("2025-26", "A"))),
        )
        // Blank printed terms never become "Semester 1" by position.
        assertEquals(
            listOf("Result 1 of 2", "Result 2 of 2"),
            summaryTitles(listOf(summary(null), summary(" "))),
        )
        assertEquals(listOf("Semester result"), summaryTitles(listOf(summary(null))))
        assertEquals(emptyList(), summaryTitles(emptyList()))
    }

    @Test
    fun loneSummaryWearsCheckedRadioSemesterLabel() {
        // FIX E: one row fetched through the Sem II radio — the
        // checked radio's printed label names the row; the
        // figures beside it stay the ERP's printed SGPA/CGPA.
        assertEquals(
            listOf("Semester II · 2025-26"),
            summaryTitles(listOf(summary("2025-26")), semester = "II"),
        )
        assertEquals(
            listOf("Semester I"),
            summaryTitles(listOf(summary(null)), semester = "I"),
        )
        // Several rows: the single record semester labels none
        // of them — position titles, no invented semesters.
        assertEquals(
            listOf("2025-26 · result 1 of 2", "2025-26 · result 2 of 2"),
            summaryTitles(
                listOf(summary("2025-26"), summary("2025-26")),
                semester = "II",
            ),
        )
        // A named current term is not a radio selection: it must
        // never label an earlier semester's lone row.
        assertEquals(
            listOf("2025-26"),
            summaryTitles(listOf(summary("2025-26")), semester = "Semester 3"),
        )
        assertNull(radioSemesterLabel("Semester 3"))
        assertEquals("Semester II", radioSemesterLabel("ii"))
        // Already-named labels are kept verbatim, never doubled.
        assertEquals("Semester 3", semesterLabel("Semester 3"))
        assertEquals("Semester II", semesterLabel(" II "))
        assertNull(semesterLabel("  "))
        assertNull(semesterLabel(null))
    }

    @Test
    fun headlineTermIsTheLastSummaryRowsTermNeverALaterTerm() {
        // Demo shape: current term named over earlier summaries;
        // the headline figures mirror the last row, so its term wins.
        val demoShape = GradesRecord(
            semester = "Semester 3",
            session = "2026-27",
            courses = emptyList(),
            summaries = listOf(summary("2025-26"), summary("2025-26", "A")),
            sgpa = 8.71f,
            cgpa = 8.56f,
            isPublished = true,
            totalCredits = 44f,
            schemaVerified = true,
            fetchedAtUnix = 0uL,
        )
        assertEquals("2025-26 · A", demoShape.headlineTerm())
        // Last row printed no term: no term, not the later term's.
        assertNull(
            demoShape.copy(summaries = listOf(summary(null))).headlineTerm(),
        )
        // Lone row + checked-radio semester: the headline names
        // the semester that produced the printed CGPA.
        assertEquals(
            "Semester II · 2025-26",
            demoShape.copy(
                semester = "II",
                summaries = listOf(summary("2025-26")),
            ).headlineTerm(),
        )
        // Legacy course shape only: the record's own term labels it.
        assertEquals(
            "Semester 3 · 2026-27",
            demoShape.copy(summaries = emptyList()).headlineTerm(),
        )
    }

    @Test
    fun creditsLabelOmitsWholeDecimals() {
        assertEquals("0", 0.0.creditsLabel())
        assertEquals("4", 4.0.creditsLabel())
        assertEquals("1.5", 1.5.creditsLabel())
        // Exact, not rounded to one decimal: the record carries
        // 3.25, so it must not be labelled 3.3.
        assertEquals("3.25", 3.25.creditsLabel())
        assertEquals("24.25", 24.25.creditsLabel())
        assertEquals("0.3", (0.1 + 0.2).creditsLabel())
        assertEquals("—", Double.POSITIVE_INFINITY.creditsLabel())
        assertEquals("—", Double.NaN.creditsLabel())
        // Drift-scale credits stay bounded, not a 300-digit label.
        assertEquals("1.0E308", (1e308).creditsLabel())
    }

}
