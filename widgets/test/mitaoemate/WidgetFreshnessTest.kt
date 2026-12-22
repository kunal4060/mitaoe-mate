package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WidgetFreshnessTest {
    private val now = 1_800_000_000_000L

    @Test
    fun unknownAgeSaysSoAndReadsStale() {
        assertEquals("Update time unknown", dataAge(0, now).full)
        assertEquals("age unknown", dataAge(-5, now).compact)
        assertTrue(dataAge(0, now).stale)
    }

    @Test
    fun staleAfterADay() {
        assertFalse(dataAge(now - STALE_AFTER_MS + 1, now).stale)
        // The flip is at exactly a day old, not a millisecond past it.
        val exactlyADay = dataAge(now - STALE_AFTER_MS, now)
        assertTrue(exactlyADay.stale)
        assertEquals("stale · 1d ago", exactlyADay.compact)
        val stale = dataAge(now - 2 * 86_400_000L, now)
        assertTrue(stale.stale)
        assertTrue(stale.full.startsWith("Stale · Updated "))
        assertEquals("stale · 2d ago", stale.compact)
    }

    @Test
    fun compactAgeBuckets() {
        assertEquals("just now", dataAge(now - 30_000, now).compact)
        assertEquals("just now", dataAge(now - 59_999, now).compact)
        assertEquals("1m ago", dataAge(now - 60_000, now).compact)
        assertEquals("5m ago", dataAge(now - 5 * 60_000, now).compact)
        assertEquals("59m ago", dataAge(now - 3_599_999, now).compact)
        assertEquals("1h ago", dataAge(now - 3_600_000, now).compact)
        assertEquals("2h ago", dataAge(now - 2 * 3_600_000, now).compact)
        assertEquals("23h ago", dataAge(now - 86_399_999, now).compact)
        assertEquals("stale · 3d ago", dataAge(now - 3 * 86_400_000L, now).compact)
    }

    @Test
    fun fullAgeNamesTheVerb() {
        assertTrue(dataAge(now - 5 * 60_000, now).full.startsWith("Updated "))
        assertTrue(dataAge(now - 5 * 60_000, now, verb = "Menu added").full.startsWith("Menu added "))
    }

    @Test
    fun futureTimestampReadsAsJustNow() {
        assertEquals("just now", dataAge(now + 60_000, now).compact)
        // The full form agrees, instead of naming a future wall time.
        assertEquals("Updated just now", dataAge(now + 60_000, now).full)
        assertEquals("Updated just now", dataAge(now + 12 * 3_600_000, now).full)
        assertFalse(dataAge(now + 60_000, now).stale)
    }

    @Test
    fun farFutureTimestampIsUnknownNotFresh() {
        // A seconds/ms mix-up must not read as a just-updated cache forever.
        val age = dataAge(now + 30 * 86_400_000L, now)
        assertEquals("Update time unknown", age.full)
        assertEquals("age unknown", age.compact)
        assertTrue(age.stale)
        // Skew tolerance ends exactly a day ahead: that stamp still reads
        // "just now", one millisecond further is corrupt, not fresh.
        assertEquals("just now", dataAge(now + STALE_AFTER_MS, now).compact)
        assertFalse(dataAge(now + STALE_AFTER_MS, now).stale)
        val pastTolerance = dataAge(now + STALE_AFTER_MS + 1, now)
        assertEquals("Update time unknown", pastTolerance.full)
        assertEquals("age unknown", pastTolerance.compact)
        assertTrue(pastTolerance.stale)
    }

    @Test
    fun boundaryIsJustPastTheFlip() {
        // Class ends 09:50 (minute 590); at 09:49:30 (second-of-day 35_370, as istSecond
        // returns — not second-of-minute 30) the redraw is 32 s away.
        assertEquals(32_000, boundaryInMs(today = 100, secondOfDay = 35_370, day = 100, boundaryMinute = 590))
        // Tomorrow's 07:30 breakfast from 21:00 today (second-of-day 75_600).
        assertEquals((630L * 60 + 2) * 1000, boundaryInMs(today = 100, secondOfDay = 75_600, day = 101, boundaryMinute = 450))
    }
}
