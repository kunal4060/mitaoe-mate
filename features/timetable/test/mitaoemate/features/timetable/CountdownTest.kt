package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals

class CountdownTest {
    @Test
    fun countsToTargetWithinDay() {
        assertEquals(90, countdownSeconds(targetMinute = 10, istSecond = 510))
        assertEquals(0, countdownSeconds(targetMinute = 10, istSecond = 600))
        assertEquals(0, countdownSeconds(targetMinute = 10, istSecond = 601))
    }

    @Test
    fun driftedTargetClampsToDayInsteadOfOverflowing() {
        // Past-midnight and extreme ends count to midnight; Int.MAX_VALUE * 60 used
        // to overflow negative and read as already reached (0:00 + boundary refresh).
        assertEquals(3600, countdownSeconds(targetMinute = 25 * 60, istSecond = 23 * 3600))
        assertEquals(24 * 3600, countdownSeconds(targetMinute = Int.MAX_VALUE, istSecond = 0))
        assertEquals(0, countdownSeconds(targetMinute = -30, istSecond = 0))
        assertEquals(0, countdownSeconds(targetMinute = Int.MIN_VALUE, istSecond = 0))
    }
}
