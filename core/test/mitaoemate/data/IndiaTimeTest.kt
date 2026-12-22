package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class IndiaTimeTest {
    // The debug clock shift (platformClockShiftMin) moves "now" by whole
    // minutes and is read once at process start, so these pin the relations
    // that hold for any shift and any phone zone, not one machine's clock.
    private val samples = listOf(0L, -1L, -DAY_MS, 1_700_000_000_000L, -1_700_000_000_000L)

    @Test
    fun `ist day and minute roll over together`() {
        assertEquals(86_400_000L, DAY_MS)
        for (ms in samples) {
            assertTrue(istMinute(ms) in 0..1_439, "istMinute($ms)=${istMinute(ms)}")
            assertEquals(istMinute(ms), istMinute(ms + DAY_MS))
            assertEquals(istDay(ms) + 1, istDay(ms + DAY_MS))
            assertEquals(istDay(ms) - 1, istDay(ms - DAY_MS))
        }
    }

    @Test
    fun `ist second is the minute it names, in seconds`() {
        for (ms in samples) {
            val second = istSecond(ms)
            assertTrue(second in 0..86_399, "istSecond($ms)=$second")
            assertEquals(istMinute(ms), second / 60)
            assertEquals(second, istSecond(ms + DAY_MS))
        }
    }

    @Test
    fun `extreme stamps saturate instead of wrapping`() {
        assertEquals(Int.MAX_VALUE, epochDayOf(Long.MAX_VALUE))
        assertEquals(Int.MIN_VALUE, epochDayOf(Long.MIN_VALUE))
        assertTrue(minuteOf(Long.MAX_VALUE) in 0..1_439)
        assertTrue(minuteOf(Long.MIN_VALUE) in 0..1_439)
        assertTrue(istMinute(Long.MAX_VALUE) in 0..1_439)
        assertTrue(istSecond(Long.MIN_VALUE) in 0..86_399)
        assertTrue(istMinute(Long.MIN_VALUE) in 0..1_439)
        assertEquals(Int.MAX_VALUE, istDay(Long.MAX_VALUE))
        assertEquals(Int.MIN_VALUE, istDay(Long.MIN_VALUE))
    }

    @Test
    fun `ist offset is exactly plus five thirty`() {
        // The relation-only tests above pass for ANY fixed offset (even a
        // sign flip): pin the absolute anchor, shift included, so a wrong
        // IST_OFFSET_MS cannot silently move every live class/countdown.
        // Epoch 0 UTC is 05:30 IST on day 0, plus the debug clock shift.
        val shiftedMin = 330L + clockShiftMin
        assertEquals(Math.floorMod(shiftedMin, 1_440L).toInt(), istMinute(0L))
        assertEquals(Math.floorDiv(shiftedMin, 1_440L).toInt(), istDay(0L))
        assertEquals(Math.floorMod(shiftedMin, 1_440L).toInt() * 60, istSecond(0L))
    }

    @Test
    fun `local day and minute stay in range across a day step`() {
        // A recent instant away from any zone's DST transition: adding 24h
        // advances the local calendar date by exactly one. (Not a general
        // law — on a 25-hour fall-back day, +24h from just after midnight is
        // still the same local date.)
        val ms = 1_700_000_000_000L
        assertTrue(minuteOf(ms) in 0..1_439)
        assertEquals(epochDayOf(ms) + 1, epochDayOf(ms + DAY_MS))
        assertEquals(epochDayOf(ms) - 1, epochDayOf(ms - DAY_MS))
    }
}
