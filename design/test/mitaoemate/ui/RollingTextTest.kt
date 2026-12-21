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
        assertEquals(emptyList(), rollingChunks(""))
    }
}
