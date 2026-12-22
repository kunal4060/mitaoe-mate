package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class SyncedTextFieldStateTest {
    @Test
    fun trimSentBoundsCountAndTotalCharacters() {
        // Count bound: a caller that never echoes must not grow the history.
        val many = (1..100).map { "edit$it" }.toMutableList()
        trimSent(many)
        assertEquals(64, many.size)
        // Oldest dropped, newest kept: size+last alone would also pass a
        // trim that kept edit1..edit63 plus edit100.
        assertEquals("edit37", many.first())
        assertEquals("edit100", many.last())

        // Character bound: 64 copies of a pasted megabyte would otherwise stay
        // alive, one per keystroke after the paste.
        val pasted = (1..64).map { "x".repeat(100_000) + it }.toMutableList()
        trimSent(pasted)
        assertTrue(pasted.sumOf { it.length } <= 8_192 || pasted.size == 1)
        assertEquals(1, pasted.size) // each entry alone exceeds the budget; newest stays
        assertTrue(pasted.single().endsWith("64"))

        // Ordinary typing history is untouched.
        val typing = mutableListOf("a", "ab", "abc")
        trimSent(typing)
        assertEquals(listOf("a", "ab", "abc"), typing)
    }
}
