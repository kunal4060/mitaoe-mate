package mitaoemate.features.calendar

import kotlin.test.Test
import kotlin.test.assertEquals

class CalendarDisplayTest {
    @Test
    fun legacyExamTitlesReadAsExams() {
        assertEquals("Exam", displayTitle("CAT-II"))
        assertEquals("Exam", displayTitle("FAT"))
        assertEquals("Lab exam", displayTitle("Lab FAT"))
        assertEquals("Holiday (Deepavali)", displayTitle("Holiday (Deepavali)"))
        assertEquals("Catalogue day", displayTitle("Catalogue day"))
        // A longer name, not CAT-2 with a stray letter: no "Exam-2A".
        assertEquals("CAT-2A", displayTitle("CAT-2A"))
    }

    @Test
    fun initialMonthIsContainingThenUpcomingThenLast() {
        val ranges = listOf(0..30, 31..58, 90..120)
        assertEquals(0, initialMonthIndex(ranges, 0))
        assertEquals(1, initialMonthIndex(ranges, 58))
        // Today in the gap (59..89): open on the next month to come.
        assertEquals(2, initialMonthIndex(ranges, 70))
        // Before everything, and after everything.
        assertEquals(0, initialMonthIndex(ranges, -5))
        assertEquals(2, initialMonthIndex(ranges, 999))
        assertEquals(0, initialMonthIndex(emptyList(), 10))
    }
}
