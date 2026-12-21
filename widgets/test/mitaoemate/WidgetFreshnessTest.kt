package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class WidgetFreshnessTest {
    private val now = 1_800_000_000_000L

    @Test
    fun unknownAgeIsNull() {
        assertNull(dataAge(0, now))
        assertNull(dataAge(-5, now))
    }

    @Test
    fun compactAgeBuckets() {
        assertEquals("just now", dataAge(now - 30_000, now)?.compact)
        assertEquals("5m ago", dataAge(now - 5 * 60_000, now)?.compact)
        assertEquals("2h ago", dataAge(now - 2 * 3_600_000, now)?.compact)
        assertEquals("3d ago", dataAge(now - 3 * 86_400_000L, now)?.compact)
    }

    @Test
    fun fullAgeNamesTheVerb() {
        assertTrue(dataAge(now - 5 * 60_000, now)?.full?.startsWith("Updated ") == true)
        assertTrue(dataAge(now - 5 * 60_000, now, verb = "Menu added")?.full?.startsWith("Menu added ") == true)
    }

    @Test
    fun futureTimestampReadsAsJustNow() {
        assertEquals("just now", dataAge(now + 60_000, now)?.compact)
    }

    @Test
    fun boundaryIsJustPastTheFlip() {
        // Class ends 09:50 (minute 590); at 09:49:30 the redraw is 32 s away.
        assertEquals(32_000, boundaryInMs(today = 100, minute = 589, second = 30, day = 100, boundaryMinute = 590))
        // Tomorrow's 07:30 breakfast from 21:00 today.
        assertEquals((630L * 60 + 2) * 1000, boundaryInMs(today = 100, minute = 1260, second = 0, day = 101, boundaryMinute = 450))
    }
}
