package mitaoemate.features.docs

import androidx.compose.ui.graphics.Color
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class MarkedTest {
    private fun spans(text: String, needle: String) =
        marked(text, needle, Color.Yellow).spanStyles.map { it.start to it.end }

    @Test
    fun highlightsEveryCaseInsensitiveMatch() {
        // "Fee due, FEE paid": the second FEE starts at 9 (comma at 7, space at 8).
        assertEquals(listOf(0 to 3, 9 to 12), spans("Fee due, FEE paid", "fee"))
    }

    @Test
    fun emptyNeedleHighlightsNothing() {
        assertEquals(emptyList(), spans("anything", ""))
    }

    @Test
    fun lengthChangingLowercaseDoesNotShiftSpans() {
        // İ lowercases to two chars (i + combining dot): searching a lowercased copy
        // shifted this span one place right, onto "ee " instead of "fee".
        assertEquals(listOf(2 to 5), spans("İ fee", "fee"))
    }

    @Test
    fun hugeLineIsCappedAndSaysSo() {
        // One line can be the whole 1M-char text preview: laying it out whole
        // (and styling a span per match) hung the viewer instead of previewing.
        val shown = marked("a".repeat(100_000), "a", Color.Yellow)
        assertTrue(shown.text.length <= 2_001)
        assertTrue(shown.text.endsWith("…"))
        assertEquals(200, shown.spanStyles.size)
    }
}
