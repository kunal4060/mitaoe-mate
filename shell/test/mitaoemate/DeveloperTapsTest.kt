package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class DeveloperTapsTest {
    @Test
    fun `taps within the window keep counting`() {
        assertEquals(1, developerTapCount(0, 0, 10_000))
        assertEquals(2, developerTapCount(1, 10_000, 10_100))
        // Exactly at the 1.5s boundary the sequence still counts.
        assertEquals(7, developerTapCount(6, 10_000, 11_500))
    }

    @Test
    fun `a gap or a backwards clock starts a fresh sequence`() {
        assertEquals(1, developerTapCount(6, 10_000, 11_501))
        // A wall-clock step backwards used to make the gap negative, so taps minutes
        // apart kept counting; the monotonic source plus this guard restart instead.
        assertEquals(1, developerTapCount(6, 10_000, 5_000))
        assertEquals(1, developerTapCount(0, 10_000, 5_000))
    }

    @Test
    fun `extreme monotonic values do not overflow into the window`() {
        // nowMs - lastTapMs wraps negative at these extremes, which read as a gap
        // inside the window and extended an ancient sequence; count + 1 likewise
        // wrapped negative at Long.MAX_VALUE and silently reset the count to a
        // value the >= 7 check could never reach.
        assertEquals(1, developerTapCount(6, Long.MIN_VALUE, Long.MAX_VALUE))
        assertEquals(1, developerTapCount(Long.MAX_VALUE, 10_000, 10_100))
        assertEquals(2, developerTapCount(1, Long.MIN_VALUE, Long.MIN_VALUE + 1_500))
    }
}

class AppVersionLabelTest {
    @Test
    fun `a real name and code render together`() {
        assertEquals("1.2.3 (45)", appVersionLabel("1.2.3", 45))
        // The host's no-code sentinel and non-positive codes show the name alone.
        assertEquals("1.2.3", appVersionLabel("1.2.3", Long.MAX_VALUE))
        assertEquals("1.2.3", appVersionLabel("1.2.3", 0))
        assertEquals("1.2.3", appVersionLabel(" 1.2.3 ", -1))
    }

    @Test
    fun `blank and placeholder names render nothing`() {
        assertNull(appVersionLabel("", 45))
        assertNull(appVersionLabel("  \n ", 45))
        assertNull(appVersionLabel("unspecified", 45))
        // Padded or differently-cased, Gradle's placeholder is still the placeholder.
        assertNull(appVersionLabel(" unspecified ", 45))
        assertNull(appVersionLabel("Unspecified", 45))
    }

    @Test
    fun `control and bidi characters are stripped and the name is capped`() {
        assertEquals("1.2.3 (45)", appVersionLabel("1.2\u202E.3\n", 45))
        assertEquals(32, appVersionLabel("1".repeat(100), 0)?.length)
    }

    @Test
    fun `invisible marks cannot fake a version or smuggle the placeholder past`() {
        // The old local filter left LRM/RLM/ALM and the zero-width marks in place and
        // kept unpaired low surrogates: a name of only those rendered as an invisible
        // version, and "unspecified" plus a ZWSP was not the placeholder it equals.
        assertNull(appVersionLabel("\u200B\u200E\u061C", 45))
        assertNull(appVersionLabel("unspecified\u200B", 45))
        assertNull(appVersionLabel("\uDC00", 45))
        // Invisible operators / tag characters smuggle the placeholder the same way.
        assertNull(appVersionLabel("unspecified\u2061", 45))
        assertNull(appVersionLabel("\u2061\uDB40\uDC20", 45))
        // So do the Mongolian free variation selectors, the Arabic prepended marks
        // and U+E0000, which the strip list still missed.
        assertNull(appVersionLabel("unspecified\u180B", 45))
        assertNull(appVersionLabel("unspecified\u0600", 45))
        assertNull(appVersionLabel("\uDB40\uDC00", 45))
        // Unicode spaces collapse like ordinary whitespace.
        assertEquals("1.2 3", appVersionLabel("1.2\u00A0\u20033", 0))
    }
}
