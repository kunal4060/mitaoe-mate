package mitaoemate.features.docs

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class TextDecodeTest {
    @Test
    fun shortTextIsUnchanged() {
        assertEquals("Fee due\nPaid", decodeDocText("Fee due\nPaid".encodeToByteArray()))
    }

    @Test
    fun longTextIsCappedAndSaysSo() {
        val decoded = decodeDocText(ByteArray(1_000_001) { 'a'.code.toByte() })
        assertTrue(decoded.startsWith("a".repeat(1_000_000)))
        assertTrue(decoded.contains("[Preview truncated"))
    }

    @Test
    fun capNeverLeavesHalfASurrogatePair() {
        // The 1,000,000th char is the high half of an emoji: it must be dropped,
        // not left as a lone surrogate before the truncation notice.
        val text = "a".repeat(999_999) + "\uD83D\uDE00" + "b"
        val decoded = decodeDocText(text.encodeToByteArray())
        assertTrue(decoded.startsWith("a".repeat(999_999) + "\n\n[Preview truncated"))
    }
}
