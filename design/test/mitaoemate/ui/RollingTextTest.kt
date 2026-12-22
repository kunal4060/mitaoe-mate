package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class RollingTextTest {
    @Test
    fun chunksKeepGraphemesWhole() {
        assertEquals(listOf("4", "2"), rollingChunks("42"))
        // A surrogate pair split across roll cells rendered as broken glyphs.
        assertEquals(listOf("😀", "4"), rollingChunks("😀4"))
        assertEquals(listOf("👍🏽", "4"), rollingChunks("👍🏽4"))
        assertEquals(listOf("🇮🇳", "4"), rollingChunks("🇮🇳4"))
        // Combining vowel sign stays on its base letter.
        assertEquals(listOf("कि", "4"), rollingChunks("कि4"))
        // Unlike the avatar initial, a roll cell keeps a whole ZWJ sequence:
        // splitting it would roll the family members as separate glyphs.
        assertEquals(listOf("👨‍👩‍👧", "4"), rollingChunks("👨‍👩‍👧4"))
        // Variation selector and keycap enclosing mark stay on their base:
        // splitting either rolled a bare heart / digit as its own cell.
        assertEquals(listOf("❤️", "4"), rollingChunks("❤️4"))
        assertEquals(listOf("1️⃣", "4"), rollingChunks("1️⃣4"))
        assertEquals(emptyList(), rollingChunks(""))
    }
}
