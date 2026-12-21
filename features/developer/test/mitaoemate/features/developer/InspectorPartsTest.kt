package mitaoemate.features.developer

import kotlin.test.Test
import kotlin.test.assertEquals

class InspectorPartsTest {
    @Test
    fun offsetTextShapes() {
        assertEquals("0", offsetText(0))
        assertEquals("0", offsetText(-5))
        assertEquals("+142ms", offsetText(142))
        assertEquals("+999ms", offsetText(999))
        assertEquals("+1.00s", offsetText(1_000))
        assertEquals("+4.26s", offsetText(4_260))
        assertEquals("+9.94s", offsetText(9_944))
    }

    @Test
    fun offsetTextRoundingUpToTenSeconds() {
        // 9_995..9_999 rounds to a whole 10 s, never "+10.00s".
        assertEquals("+9.95s", offsetText(9_950))
        assertEquals("+10.0s", offsetText(9_995))
        assertEquals("+10.0s", offsetText(9_999))
        assertEquals("+10.0s", offsetText(10_000))
        assertEquals("+12.4s", offsetText(12_400))
    }

    @Test
    fun offsetTextAtLongMaxDoesNotWrapNegative() {
        // (ms + 50) / 100 wrapped here; the shape stays a huge positive offset.
        val text = offsetText(Long.MAX_VALUE)
        assertEquals("+9223372036854775.8s", text)
    }

    @Test
    fun oneLineTextFlattensControlsAndBidi() {
        assertEquals("a b c d e", oneLineText("a\nb\rc\u202Ed\u200Be"))
        assertEquals("plain text", oneLineText("plain text"))
    }

    @Test
    fun diffMsSaturatesInsteadOfWrapping() {
        assertEquals(5L, diffMs(10, 5))
        assertEquals(-5L, diffMs(5, 10))
        assertEquals(0L, diffMs(Long.MAX_VALUE, Long.MAX_VALUE))
        assertEquals(Long.MAX_VALUE, diffMs(Long.MAX_VALUE, Long.MIN_VALUE))
        assertEquals(Long.MIN_VALUE, diffMs(Long.MIN_VALUE, Long.MAX_VALUE))
        assertEquals(Long.MAX_VALUE, diffMs(0, Long.MIN_VALUE))
    }
}
