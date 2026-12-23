package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Sitting lines (ExamsScreen.kt): the printed slot label is exact,
 * the per-row semester survives on real data (record semester is
 * null there), and blank/corrupt fields invent nothing.
 */
class ExamsScreenTest {
    private fun exam(
        slotLabel: String = "10:00 AM - 01:00 PM",
        startMin: UShort? = 600u,
        endMin: UShort? = 780u,
        courseCode: String = "23CS301",
        courseName: String? = "Data Structures",
        semester: String? = "III",
    ) = ExamRecord(
        date = "2027-01-05",
        slotLabel = slotLabel,
        startMin = startMin,
        endMin = endMin,
        courseCode = courseCode,
        courseName = courseName,
        semester = semester,
        registrationKind = "Regular",
        isBacklog = false,
    )

    @Test
    fun realRowShowsCodePrintedSlotAndItsOwnSemester() {
        // Real bridge shape: record semester null, Semester per row.
        assertEquals(
            "23CS301 · 10:00 AM - 01:00 PM · III",
            examSupporting(exam(), recordSemester = null),
        )
    }

    @Test
    fun semesterMatchingTheRecordIsNotRepeated() {
        assertEquals(
            "23CS301 · 10:00 AM - 01:00 PM",
            examSupporting(exam(semester = "Semester 3"), recordSemester = " semester 3 "),
        )
    }

    @Test
    fun printedSlotLabelWinsOverDerivedMinutes() {
        // Named and AM/PM slots derive no minutes upstream; the
        // label is still the exact slot and must render as printed.
        assertEquals("Slot 2", examSlotText(exam(slotLabel = " Slot 2 ", startMin = null, endMin = null)))
        assertEquals(
            "02:00 PM - 05:00 PM",
            examSlotText(exam(slotLabel = "02:00 PM - 05:00 PM", startMin = null, endMin = null)),
        )
    }

    @Test
    fun blankSlotLabelFallsBackToDerivedMinutes() {
        assertEquals("10:00 - 13:00", examSlotText(exam(slotLabel = "  ")))
        assertEquals("10:00", examSlotText(exam(slotLabel = "", endMin = null)))
        // A lone end reads as a start time: nothing, not a guess.
        assertNull(examSlotText(exam(slotLabel = "", startMin = null)))
    }

    @Test
    fun corruptMinutesYieldNoInventedTime() {
        assertNull(examSlotText(exam(slotLabel = "", startMin = 1500u, endMin = 1600u)))
        // End before start: the start stands, the range does not.
        assertEquals("13:00", examSlotText(exam(slotLabel = "", startMin = 780u, endMin = 600u)))
    }

    @Test
    fun demoLabelIsFictionalHonestyWithoutClaimingErpSyncUnwired() {
        // ERP sync is wired for real accounts; the demo label says
        // only that this schedule is fictional demo data.
        assertTrue(DEMO_DATA_LABEL_TEXT.contains("fictional"))
        assertTrue(DEMO_DATA_LABEL_TEXT.contains("not your ERP data"))
        assertFalse(DEMO_DATA_LABEL_TEXT.contains("isn't wired"))
    }

    @Test
    fun titleFallsBackWithoutDuplicatingTheCode() {
        assertEquals("Data Structures", examTitle(exam(courseName = " Data  Structures ")))
        assertEquals("23CS301", examTitle(exam(courseName = null)))
        assertEquals("Exam", examTitle(exam(courseName = " ", courseCode = " ")))
        // Code already the title: supporting carries slot/semester only.
        assertEquals(
            "10:00 AM - 01:00 PM · III",
            examSupporting(exam(courseName = null), recordSemester = null),
        )
    }
}
