package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Today/Next over the bridge slots (TimetableScreen.kt): the class
 * under way, the next to start wrapping through the week, and no
 * guessed Now/Next from slots ERP gave no weekday/time for.
 */
class TimetableScreenTest {
    private fun slot(
        weekday: String,
        start: Int?,
        end: Int?,
        code: String,
    ) = TimetableSlotRecord(
        weekday = weekday,
        slotLabel = code,
        startMin = start?.toUShort(),
        endMin = end?.toUShort(),
        courseCode = code,
        courseName = null,
    )

    private val week = listOf(
        slot("Mon", 540, 600, "MON9"),
        slot("Mon", 660, 720, "MON11"),
        slot("Tue", 540, 600, "TUE9"),
        slot("Fri", 900, 960, "FRI15"),
    )

    @Test
    fun beforeFirstClassNextIsTodayEarliest() {
        val result = todayAndNext(week, todayIso = 1, minuteNow = 480)
        assertEquals(listOf("MON9", "MON11"), result.todaySlots.map { it.courseCode })
        assertNull(result.current)
        assertEquals("MON9", result.next?.courseCode)
        assertEquals(0, result.nextDayOffset)
        assertFalse(result.todayDone)
    }

    @Test
    fun duringClassCurrentAndNextAreBothNamed() {
        val result = todayAndNext(week, todayIso = 1, minuteNow = 570)
        assertEquals("MON9", result.current?.courseCode)
        assertEquals("MON11", result.next?.courseCode)
        assertEquals(0, result.nextDayOffset)
    }

    @Test
    fun afterLastClassTodayNextWrapsToTomorrowAndTodayIsDone() {
        val result = todayAndNext(week, todayIso = 1, minuteNow = 800)
        assertNull(result.current)
        assertEquals("TUE9", result.next?.courseCode)
        assertEquals(1, result.nextDayOffset)
        assertTrue(result.todayDone)
    }

    @Test
    fun dayWithNoClassesNextIsTheComingWeekday() {
        // Wednesday: nothing today, next is Friday (offset 2).
        val result = todayAndNext(week, todayIso = 3, minuteNow = 600)
        assertTrue(result.todaySlots.isEmpty())
        assertNull(result.current)
        assertEquals("FRI15", result.next?.courseCode)
        assertEquals(2, result.nextDayOffset)
        assertFalse(result.todayDone)
    }

    @Test
    fun sundayWrapsToMonday() {
        val result = todayAndNext(week, todayIso = 7, minuteNow = 600)
        assertEquals("MON9", result.next?.courseCode)
        assertEquals(1, result.nextDayOffset)
    }

    @Test
    fun onlyTodaysPastClassWrapsAFullWeek() {
        val result = todayAndNext(
            listOf(slot("Mon", 540, 600, "MON9")),
            todayIso = 1,
            minuteNow = 700,
        )
        assertEquals("MON9", result.next?.courseCode)
        assertEquals(7, result.nextDayOffset)
        assertTrue(result.todayDone)
    }

    @Test
    fun untimedAndUnknownWeekdaySlotsNeverBecomeNowOrNext() {
        val result = todayAndNext(
            listOf(
                slot("Mon", null, null, "UNTIMED"),
                slot("Funday", 540, 600, "UNKNOWN"),
            ),
            todayIso = 1,
            minuteNow = 480,
        )
        // The untimed Monday slot is still today's, honestly listed;
        // the unknown-weekday slot places nowhere.
        assertEquals(listOf("UNTIMED"), result.todaySlots.map { it.courseCode })
        assertNull(result.current)
        assertNull(result.next)
        assertFalse(result.todayDone)
    }

    @Test
    fun unsortedInputStillPicksEarliestCurrentAndNext() {
        val shuffled = listOf(
            slot("Mon", 660, 720, "MON11"),
            slot("Mon", 540, 700, "LONG"),
            slot("Mon", 600, 660, "MON10"),
        )
        val result = todayAndNext(shuffled, todayIso = 1, minuteNow = 620)
        assertEquals(listOf("LONG", "MON10", "MON11"), result.todaySlots.map { it.courseCode })
        // Both LONG and MON10 are under way; earliest start wins.
        assertEquals("LONG", result.current?.courseCode)
        assertEquals("MON11", result.next?.courseCode)
    }

    @Test
    fun liveProgressIsElapsedFractionClamped() {
        // 09:00-10:00 class: start 0, half at 09:30, done at end.
        assertEquals(0f, liveClassProgress(540, 600, 540 * 60))
        assertEquals(0.5f, liveClassProgress(540, 600, 570 * 60))
        assertEquals(1f, liveClassProgress(540, 600, 600 * 60))
        // Drifted clock either side clamps, never overshoots the bar.
        assertEquals(0f, liveClassProgress(540, 600, 0))
        assertEquals(1f, liveClassProgress(540, 600, 23 * 3600))
        // Seconds count: 09:00:30 of a 60-minute class is 1/120 in.
        assertEquals(1f / 120f, liveClassProgress(540, 600, 540 * 60 + 30), 0.0001f)
    }

    @Test
    fun liveProgressNonPositiveSpanReadsComplete() {
        assertEquals(1f, liveClassProgress(600, 600, 600 * 60))
        assertEquals(1f, liveClassProgress(600, 540, 570 * 60))
    }

    @Test
    fun emptyWeekHasNoTodayOrNext() {
        val result = todayAndNext(emptyList(), todayIso = 4, minuteNow = 600)
        assertTrue(result.todaySlots.isEmpty())
        assertNull(result.current)
        assertNull(result.next)
    }
}
