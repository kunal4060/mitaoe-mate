package mitaoemate.features.coursepage

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class StagedFileNameTest {
    @Test
    fun normalNamesPassThroughAndPathsAndControlsAreStripped() {
        assertEquals("notes.pdf", stagedCourseFileName("notes.pdf"))
        assertEquals("notes.pdf", stagedCourseFileName("/storage/emulated/0/Download/notes.pdf"))
        assertEquals("notes.pdf", stagedCourseFileName("C:\\Downloads\\notes.pdf"))
        assertEquals("a_b.pdf", stagedCourseFileName("a\u0007b.pdf"))
        assertEquals("document", stagedCourseFileName(".."))
        assertEquals("document", stagedCourseFileName("   "))
    }

    @Test
    fun capIsUtf8BytesNotCharsAndKeepsExtension() {
        // 100 Devanagari chars + ".pdf" is 304 UTF-8 bytes: under the old
        // 120-char cap it passed whole and staging died on the 255-byte limit.
        val hindi = stagedCourseFileName("अ".repeat(100) + ".pdf")
        assertTrue(hindi.encodeToByteArray().size <= 120, hindi)
        assertTrue(hindi.endsWith(".pdf"), hindi)
        // Emoji are 4 bytes / a surrogate pair: never split one.
        val emoji = stagedCourseFileName("😀".repeat(40) + ".zip")
        assertTrue(emoji.encodeToByteArray().size <= 120, emoji)
        assertTrue(emoji.endsWith(".zip"), emoji)
        assertEquals(emoji, emoji.replaceUnpairedForTest())
    }

    @Test
    fun unpairedSurrogatesAreReplaced() {
        assertEquals("a_b.pdf", stagedCourseFileName("a\uD800b.pdf"))
        assertEquals("a_b.pdf", stagedCourseFileName("a\uDC00b.pdf"))
    }

    private fun String.replaceUnpairedForTest(): String = buildString {
        var i = 0
        while (i < length) {
            val c = this@replaceUnpairedForTest[i]
            if (c.isHighSurrogate() && i + 1 < length && this@replaceUnpairedForTest[i + 1].isLowSurrogate()) {
                append(c); append(this@replaceUnpairedForTest[i + 1]); i += 2
            } else if (c.isSurrogate()) {
                append('_'); i++
            } else {
                append(c); i++
            }
        }
    }
}
