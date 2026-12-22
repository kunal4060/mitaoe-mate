package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class AvatarInitialTest {
    @Test
    fun initialIsUppercasedAndTrimmed() {
        assertEquals("K", avatarInitial("kunal"))
        assertEquals("K", avatarInitial("  kunal"))
        assertEquals("", avatarInitial(null))
        assertEquals("", avatarInitial("   "))
    }

    @Test
    fun initialKeepsSurrogatePairsAndCombiningMarks() {
        // firstOrNull() alone would halve the emoji into a broken glyph.
        assertEquals("😀", avatarInitial("😀student"))
        // A Devanagari vowel sign is a combining mark on the first letter;
        // dropping it changes the letter shown.
        assertEquals("कि", avatarInitial("किरण"))
        // A conjunct is one glyph: stopping after the virama showed a broken
        // half-letter (श्) instead of श्री.
        assertEquals("श्री", avatarInitial("श्रीनिवास"))
        assertEquals("क्ष", avatarInitial("क्षत्रिय"))
        // A flag is a regional-indicator pair; a skin tone belongs to its emoji.
        assertEquals("🇮🇳", avatarInitial("🇮🇳student"))
        assertEquals("👍🏽", avatarInitial("👍🏽student"))
        // A linker joins a consonant only: punctuation or a space after it
        // is not part of the glyph, with or without a ZWJ in between.
        assertEquals("क्", avatarInitial("क्."))
        assertEquals("क्", avatarInitial("क् student"))
        assertEquals("क्", avatarInitial("क्‍."))
        // An emoji ZWJ sequence stops at the first emoji (the whole family
        // would overflow the badge); only a linker+ZWJ joins a consonant.
        assertEquals("👨", avatarInitial("👨‍👩‍👧student"))
        // A leading bidi override / zero-width space is not an initial.
        assertEquals("K", avatarInitial("\u202EKunal"))
        assertEquals("K", avatarInitial("\u200BKunal"))
        // A leading combining mark has no base letter to sit on; it is not an
        // initial either (it rendered as a dotted-circle glyph in the badge).
        assertEquals("K", avatarInitial("\u0301Kunal"))
    }
}
