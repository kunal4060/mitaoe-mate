package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals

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
    }
}
