package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WrappedCardTest {
    @Test
    fun `a blank semester name falls back instead of rendering Your comma wrapped`() {
        // Rust passes "" when the selected pick is not in the semester list.
        assertEquals("Semester", wrappedSemesterName(""))
        assertEquals("Semester", wrappedSemesterName("  \n\t "))
    }

    @Test
    fun `whitespace in a semester name is collapsed`() {
        assertEquals("Winter 2026-27", wrappedSemesterName("  Winter\n 2026-27 "))
        assertEquals("Fall 2026", wrappedSemesterName("Fall 2026"))
    }

    @Test
    fun `unicode spaces alone are blank and collapse like whitespace`() {
        // \s misses NBSP and friends: a name of only NBSPs rendered "Your , wrapped"
        // with an invisible name, and an NBSP inside a name never collapsed.
        assertEquals("Semester", wrappedSemesterName("\u00A0\u2003\u3000"))
        assertEquals("Winter 2026-27", wrappedSemesterName("Winter\u00A0\u20032026-27"))
    }

    @Test
    fun `control bidi and unpaired surrogate characters are stripped`() {
        assertEquals("Winter 2026", wrappedSemesterName("Win\u202Eter\u0007 2026"))
        assertEquals("Winter", wrappedSemesterName("Winter\uD83D"))
        // A real surrogate pair survives.
        assertEquals("Winter \uD83C\uDF93", wrappedSemesterName("Winter \uD83C\uDF93"))
    }

    @Test
    fun `zero-width and direction marks alone are blank and never survive inside a name`() {
        // Stripping only bidi overrides/isolates left ZWSP/ZWNJ/ZWJ, the word joiner,
        // soft hyphen and LRM/RLM/ALM: a name of only those is not blank to trim, so
        // it rendered as an invisible semester name.
        assertEquals("Semester", wrappedSemesterName("\u200B\u200C\u200D\u2060\u00AD"))
        assertEquals("Semester", wrappedSemesterName("\u200E\u200F\u061C\u180E"))
        assertEquals("Winter 2026", wrappedSemesterName("Win\u200Bter\u061C 2026"))
    }

    @Test
    fun `a huge semester name is capped instead of growing the card`() {
        val capped = wrappedSemesterName("Winter ".repeat(100))
        assertEquals(48, capped.length)
        assertEquals(true, capped.endsWith("\u2026"))
        // Exactly at the cap nothing is cut.
        assertEquals("W".repeat(48), wrappedSemesterName("W".repeat(48)))
        // The cut landing inside a surrogate pair after a space leaves neither the
        // lone high half nor the space before the ellipsis.
        assertEquals(
            "W".repeat(45) + "\u2026",
            wrappedSemesterName("W".repeat(45) + " \uD83C\uDF93" + "W".repeat(10)),
        )
    }

    @Test
    fun `invisible operators selectors and tag characters alone are blank`() {
        // The format family beyond ZWSP/bidi: invisible operators, deprecated format
        // controls, variation selectors, grapheme joiner, braille blank, and the
        // supplementary tag / variation-selector planes behind surrogate pairs.
        assertEquals("Semester", wrappedSemesterName("\u2061\u2064\u206A\u206F\uFE0F\u034F\u2800"))
        assertEquals("Semester", wrappedSemesterName("\uDB40\uDC20\uDB40\uDD00"))
        assertEquals("Winter 2026", wrappedSemesterName("Win\u2061ter\uFE0F 2026"))
        // The rest of the default-ignorable family: Arabic prepended marks, the
        // Mongolian free variation selectors (only U+180E was stripped), U+2065,
        // and behind surrogate pairs U+E0000, the shorthand format controls and
        // the Egyptian hieroglyph format controls.
        assertEquals("Semester", wrappedSemesterName("\u0600\u0605\u180B\u180C\u180D\u180F\u2065"))
        assertEquals("Semester", wrappedSemesterName("\uDB40\uDC00\uD82F\uDCA0\uD80D\uDC30"))
        assertEquals("Winter 2026", wrappedSemesterName("Win\u180Bter\u0600 2026"))
    }

    @Test
    fun `demo gate trims identity and a blank username keeps the standing`() {
        // Same gate as the Wrapped screen's badge: a blank/padded username must not
        // suppress the fictional label, and a real name is never demo on stale standing.
        assertTrue(wrappedCardDemo(" DEMO2026 ", standingDemo = false))
        assertTrue(wrappedCardDemo("", standingDemo = true))
        assertTrue(wrappedCardDemo("   ", standingDemo = true))
        assertTrue(wrappedCardDemo(null, standingDemo = true))
        assertFalse(wrappedCardDemo("student1", standingDemo = true))
        assertFalse(wrappedCardDemo(null, standingDemo = false))
    }

    @Test
    fun `demo gate is guarded multi-identity with the shell LocalUser slice`() {
        // Same gate InboxRow/InboxScreen use. DEMO2026 in the shell slice
        // (trimmed, any case) labels before the standing flips, blank in
        // both slices keeps the standing, and any real identity wins over
        // a stale Demo standing and a DEMO2026 in the other slice.
        assertTrue(wrappedCardDemo(null, standingDemo = false, localUser = " demo2026 "))
        assertTrue(wrappedCardDemo("DEMO2026", standingDemo = false, localUser = "  "))
        assertTrue(wrappedCardDemo("  ", standingDemo = false, localUser = "Demo2026"))
        assertTrue(wrappedCardDemo("  ", standingDemo = true, localUser = null))
        assertTrue(wrappedCardDemo(null, standingDemo = true, localUser = "  "))
        assertFalse(wrappedCardDemo("  ", standingDemo = false, localUser = null))
        assertFalse(wrappedCardDemo("DEMO2026", standingDemo = true, localUser = "student1"))
        assertFalse(wrappedCardDemo(null, standingDemo = true, localUser = " student1 "))
        assertFalse(wrappedCardDemo("DEMO2026", standingDemo = false, localUser = "student1"))
        assertFalse(wrappedCardDemo("student1", standingDemo = true, localUser = "DEMO2026"))
        assertFalse(wrappedCardDemo(null, standingDemo = false, localUser = "DEMO2027"))
    }
}
