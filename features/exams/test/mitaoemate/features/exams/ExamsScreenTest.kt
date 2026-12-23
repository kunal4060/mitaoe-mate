package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Sitting lines (ExamsScreen.kt / ExamCard.kt / DayHeader.kt): the
 * printed slot label and date are exact, the per-row semester
 * survives on real data (record semester is null there) as a fact
 * tile, and blank/corrupt fields invent nothing — no venue, no
 * seat, no weekday for a raw date.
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
    fun supportingIsThePrintedCodeOnly() {
        // Slot lives in the card time column, semester in its fact
        // tiles; the supporting line repeats neither.
        assertEquals("23CS301", examSupporting(exam()))
    }

    @Test
    fun factTilesCarryPrintedRegistrationAndRowSemesterOnly() {
        // Real bridge shape: record semester null, Semester per row.
        assertEquals(
            listOf("Registration" to "Regular", "Semester" to "III"),
            examFactValues(exam(), recordSemester = null),
        )
        // Row semester blank: the record's printed semester stands.
        assertEquals(
            listOf("Registration" to "Regular", "Semester" to "Semester 3"),
            examFactValues(exam(semester = " "), recordSemester = " Semester 3 "),
        )
        // Nothing printed, no tiles — never a venue/seat invention.
        assertEquals(
            emptyList(),
            examFactValues(
                exam(semester = null).copy(registrationKind = " "),
                recordSemester = null,
            ),
        )
    }

    @Test
    fun printedSlotSplitsOnlyWhenItPrintsTwoTimes() {
        assertEquals(
            "10:00 AM" to "01:00 PM",
            examTimeParts(exam()),
        )
        assertEquals(
            "10:00" to "13:00",
            examTimeParts(exam(slotLabel = "10:00-13:00")),
        )
        // Named slot and range-plus-text stay one verbatim line.
        assertEquals(
            "Slot 2" to null,
            examTimeParts(exam(slotLabel = "Slot 2", startMin = null, endMin = null)),
        )
        assertEquals(
            "10:00 - 13:00 (Slot 2)" to null,
            examTimeParts(exam(slotLabel = "10:00 - 13:00 (Slot 2)")),
        )
        // Blank label: derived minutes one line; corrupt: nothing.
        assertEquals("10:00 - 13:00" to null, examTimeParts(exam(slotLabel = " ")))
        assertNull(examTimeParts(exam(slotLabel = "", startMin = null, endMin = null)))
    }

    @Test
    fun isoDateEarnsCalendarExactDayBlockParts() {
        assertEquals(
            ExamDayParts(weekday = "Tue", dayOfMonth = "5", title = "Tue 5 Jan"),
            examDayParts("2027-01-05"),
        )
        // Leap day is a real date; its weekday is its own.
        assertEquals("Thu", examDayParts("2024-02-29")?.weekday)
    }

    @Test
    fun rawOrImpossibleDateGetsNoInventedWeekday() {
        assertNull(examDayParts("05/01/2027"))
        assertNull(examDayParts("5 Jan 2027"))
        assertNull(examDayParts("2027-02-30"))
        assertNull(examDayParts("2027-13-01"))
        assertNull(examDayParts(""))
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
        // Code already the title: no supporting line repeats it.
        assertNull(examSupporting(exam(courseName = null)))
    }
}
