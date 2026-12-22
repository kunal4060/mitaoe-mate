package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class TimeFormatTest {
    @Test
    fun weekdayAndYearAtIntExtremes() {
        // day + 3 wrapped at Int.MAX_VALUE: Friday (5) read as Monday (1).
        assertEquals(5, isoWeekday(Int.MAX_VALUE))
        assertEquals(2, isoWeekday(Int.MIN_VALUE))
        // That week's Monday is before Int.MIN_VALUE: saturate, never wrap.
        assertEquals(Int.MIN_VALUE, mondayOf(Int.MIN_VALUE))
        assertEquals(-3, mondayOf(0)) // Thu 1970-01-01 -> Mon 1969-12-29
        // Negative years pad after the sign, not before it ("00-001").
        // 0001-01-01 is epoch day -719162; year 0 is leap (366) and year -1
        // is not (365), so -0001-01-01 is 731 days earlier: -719893.
        // (-719894 is -0002-12-31, the day before it.)
        assertEquals("-0001-01-01", formatDay(-719_893, "yyyy-MM-dd"))
        assertEquals("0001-01-01", formatDay(-719_162, "yyyy-MM-dd"))
    }

    @Test
    fun nextTickMsAdvancesToNextExactBoundary() {
        assertEquals(60_000L, nextTickMs(0L, 60_000L))
        assertEquals(60_000L, nextTickMs(59_999L, 60_000L))
        assertEquals(120_000L, nextTickMs(60_000L, 60_000L))
        assertEquals(2_000L, nextTickMs(1_000L, 1_000L))
        assertEquals(2_000L, nextTickMs(1_500L, 1_000L))
        assertEquals(0L, nextTickMs(-1L, 60_000L))
        // End of representable time saturates instead of wrapping negative.
        assertEquals(Long.MAX_VALUE, nextTickMs(Long.MAX_VALUE, 60_000L))
        assertEquals(Long.MAX_VALUE, nextTickMs(Long.MAX_VALUE, 0L))
        assertEquals(Long.MAX_VALUE, nextTickMs(Long.MAX_VALUE - 1, 60_000L))
    }

    @Test
    fun agoSaturatesAtOppositeSignExtremes() {
        // MAX - (-MAX) wrapped negative: a distant-past stamp read "just now".
        assertEquals("${Long.MAX_VALUE / 1000 / 86_400} d ago", agoMs(-Long.MAX_VALUE, Long.MAX_VALUE))
        // -MAX - MAX wrapped positive: a far-future stamp read as past.
        assertEquals("just now", agoMs(Long.MAX_VALUE, -Long.MAX_VALUE))
        assertEquals("just now", agoMs(1_000L, 1_000L))
    }

    @Test
    fun clockAndDurationFormattingMatchExpected() {
        assertEquals("00:05", clock(5, h24 = true))
        assertEquals("12:05 AM", clock(5, h24 = false))
        assertEquals("12:00 PM", clock(12 * 60, h24 = false))
        assertEquals("1:07 PM", clock(13 * 60 + 7, h24 = false))
        assertEquals("23:59", clock(23 * 60 + 59, h24 = true))
        assertEquals("11:59 PM", clock(23 * 60 + 59, h24 = false))

        assertEquals("0 ms", durationText(-5))
        assertEquals("46 ms", durationText(46))
        assertEquals("1.0 s", durationText(1_000))
        assertEquals("8.4 s", durationText(8_400))
        assertEquals("8.5 s", durationText(8_450))
        assertEquals("27 s", durationText(27_000))
        assertEquals("2m 5s", durationText(125_000))
        assertEquals("10.0 s", durationText(9_999))
        assertEquals("59 s", durationText(59_999))
        assertEquals("1m 0s", durationText(60_000))
        assertEquals("12:00 AM", clock(0, h24 = false))
        assertEquals("00:00", clock(0, h24 = true))
    }
}
