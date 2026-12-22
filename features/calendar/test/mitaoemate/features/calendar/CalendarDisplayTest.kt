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
        // En-dash separator, roman past V, numeric FAT suffixes: none
        // may leak the legacy name whole or in part.
        assertEquals("Exam", displayTitle("CAT \u2013 II"))
        assertEquals("Exam", displayTitle("CAT-VI"))
        assertEquals("Exam", displayTitle("FAT-1"))
        assertEquals("Lab exam", displayTitle("Lab FAT-2"))
        // Lettered suffixes are longer names, untouched.
        assertEquals("CAT-II-A", displayTitle("CAT-II-A"))
        assertEquals("FAT2A", displayTitle("FAT2A"))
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

    @Test
    fun fullMonthRangeCoversWholeMonthFromAnyDay() {
        // 2026-12-15 (epoch 20802) sits in 2026-12-01..2026-12-31, so a
        // month listed only from the 15th still contains the 1st..14th.
        assertEquals(20788..20818, fullMonthRange(20802))
        assertEquals(20788..20818, fullMonthRange(20788))
        assertEquals(20788..20818, fullMonthRange(20818))
        // Leap February 2024 ends on the 29th; February 2026 on the 28th.
        assertEquals(19754..19782, fullMonthRange(19760))
        assertEquals(20485..20512, fullMonthRange(20500))
        // Epoch day 0 is 1970-01-01.
        assertEquals(0..30, fullMonthRange(0))
    }
}
