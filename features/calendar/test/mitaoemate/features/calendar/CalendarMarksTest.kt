package mitaoemate.features.calendar

import mitaoemate.core.CalendarMark
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class CalendarMarksTest {
    @Test
    fun everyMarkHasAPlainLabelWithNoLegacyExamNaming() {
        assertEquals("Exam", markLabel(CalendarMark.EXAM))
        // The enum name is legacy MITAOE terminology; the UI must not leak it.
        assertEquals("Lab exam", markLabel(CalendarMark.LAB_FAT))
        assertEquals("Holiday", markLabel(CalendarMark.HOLIDAY))
        assertEquals("Event", markLabel(CalendarMark.SPECIAL))
        assertEquals("No classes", markLabel(CalendarMark.NO_CLASSES))
        assertEquals("Classes", markLabel(CalendarMark.CLASSES))
        CalendarMark.entries.forEach { mark ->
            assertFalse(markLabel(mark).contains("FAT"), markLabel(mark))
            assertFalse(markLabel(mark).contains("CAT"), markLabel(mark))
        }
    }

    @Test
    fun onlyNoClassesIsHollow() {
        CalendarMark.entries.forEach { mark ->
            assertEquals(mark == CalendarMark.NO_CLASSES, hollow(mark), mark.name)
        }
    }

    @Test
    fun sundayIndexAnchorsOnEpochDay() {
        // Day values are epoch days: 1970-01-01 (0) was a Thursday, 1970-01-04 (3) a Sunday.
        assertEquals(4, sundayIndex(0))
        assertEquals(0, sundayIndex(3))
        assertEquals(1, sundayIndex(20_808)) // 2026-12-21, Monday
        assertEquals(3, sundayIndex(-1)) // 1969-12-31, Wednesday
        (-30..30).forEach { day -> assertTrue(sundayIndex(day) in 0..6, "day $day") }
        // Extremes must not wrap into the wrong column (day + 4 overflowed).
        // Hard-coded, not the implementation's own formula restated (that
        // passed whatever the formula was): MAX_VALUE mod 7 = 1, MIN_VALUE
        // mod 7 = 5, each shifted by the Thursday offset.
        assertEquals(5, sundayIndex(Int.MAX_VALUE))
        assertEquals(2, sundayIndex(Int.MIN_VALUE))
    }
}
