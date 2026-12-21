package mitaoemate

import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class ShellRemainingTest {
    @Test
    fun `nav bar snap follows a decisive fling over position`() {
        // Mostly hidden but flung down (finger down = show): comes back.
        assertEquals(0f, navBarSnapTarget(offset = 90f, limit = 100f, velocityY = 800f))
        // Mostly shown but flung up: hides.
        assertEquals(100f, navBarSnapTarget(offset = 10f, limit = 100f, velocityY = -800f))
        // Gentle release: nearer edge, half counts as shown.
        assertEquals(0f, navBarSnapTarget(offset = 50f, limit = 100f, velocityY = 0f))
        assertEquals(100f, navBarSnapTarget(offset = 51f, limit = 100f, velocityY = 0f))
        // Non-finite geometry settles shown instead of propagating NaN translation.
        assertEquals(0f, navBarSnapTarget(offset = Float.NaN, limit = 100f, velocityY = -800f))
        assertEquals(0f, navBarSnapTarget(offset = 10f, limit = Float.NaN, velocityY = -800f))
        assertEquals(0f, navBarSnapTarget(offset = 10f, limit = Float.POSITIVE_INFINITY, velocityY = -800f))
    }

    @Test
    fun `update fraction and percent are clamped`() {
        assertEquals(0f, updateFraction(Float.NaN))
        assertEquals(0f, updateFraction(-0.5f))
        assertEquals(1f, updateFraction(1.5f))
        assertEquals(0, updatePercent(Float.NaN))
        assertEquals(42, updatePercent(0.42f))
        assertEquals(100, updatePercent(2f))
    }

    @Test
    fun `remote version title never doubles the v`() {
        assertEquals("Update available", remoteVersionTitle(null))
        assertEquals("Update available", remoteVersionTitle("  "))
        assertEquals("v1.2.0 available", remoteVersionTitle("1.2.0"))
        assertEquals("v1.2.0 available", remoteVersionTitle("v1.2.0"))
        assertEquals("V1.2.0 available", remoteVersionTitle(" V1.2.0 "))
        // A v not before a digit is part of the name, not a version prefix.
        assertEquals("vversion2 available", remoteVersionTitle("version2"))
    }

    @Test
    fun `version pill never doubles the v or shows a zero build`() {
        assertEquals("v1.2.0 \u2192 v1.3.0", versionPill("v1.2.0", 12uL, " V1.3.0 ", 13uL))
        assertEquals("v1.2.0 (12) \u2192 v1.2.0", versionPill("1.2.0", 12uL, "v1.2.0", 0uL))
        assertEquals<String?>(null, versionPill("1.2.0", null, "v1.2.0", null))
        assertEquals("1.2.0", normalizedVersion(" v1.2.0 "))
        assertEquals("version2", normalizedVersion("version2"))
        assertEquals<String?>(null, normalizedVersion("  "))
    }

    @Test
    fun `activity label thing strips prefix and ellipsis`() {
        assertEquals("Attendance", thing("Refreshing attendance…"))
        assertEquals("Grade details", thing("Refreshing grade details"))
        assertEquals("Semesters", thing("Loading semesters…"))
        assertEquals("Syncing", thing("Syncing…"))
        assertEquals("Loading", thing("Loading…"))
        // Blank/prefix-only labels never blank the bar; padding is not part of it.
        assertEquals("Syncing", thing(""))
        assertEquals("Syncing", thing("Refreshing "))
        assertEquals("Attendance", thing("  Refreshing attendance…"))
    }

    @Test
    fun `inbox day label names tomorrow and years outside the week`() {
        assertEquals("Today", dayLabel(day = 10, today = 10))
        assertEquals("Yesterday", dayLabel(day = 9, today = 10))
        assertEquals("Tomorrow", dayLabel(day = 11, today = 10))
        // Epoch day 0 is Thursday 1 January 1970; within the week no year is needed.
        assertEquals("Saturday, 3 January", dayLabel(day = 2, today = 0))
        assertEquals("Thursday, 1 January 1970", dayLabel(day = 0, today = 400))
    }

    @Test
    fun `release headline is the first sentence, not an abbreviation or a lone dot`() {
        assertEquals("Fixed sync." to "Faster too.", releaseHeadline("Fixed sync. Faster too.", "1.2"))
        assertEquals("Version 1.2" to null, releaseHeadline("  ", "1.2"))
        assertEquals(". Hello" to null, releaseHeadline(". Hello", "1.2"))
        assertEquals(
            "Fixed e.g. attendance sync." to "More.",
            releaseHeadline("Fixed e.g. attendance sync. More.", "1.2"),
        )
        assertEquals("One line only" to null, releaseHeadline("One line only", "1.2"))
    }

    @Test
    fun `avatar initial is surrogate safe`() {
        assertEquals("", avatarInitial(null))
        assertEquals("", avatarInitial(""))
        assertEquals("K", avatarInitial("kunal"))
        assertEquals("😀", avatarInitial("😀student"))
        assertEquals("K", avatarInitial("  kunal"))
        assertEquals("", avatarInitial("   "))
        // A lone high surrogate does not swallow the next character.
        assertEquals("\uD83D", avatarInitial("\uD83Dkunal"))
    }

    @Test
    fun `theme packs are unique and none is silently dropped by the registry`() {
        val ids = themePacks.map { it.id }
        assertEquals(ids.size, ids.distinct().size, ids.toString())
        assertEquals(themePacks.size, appThemeRegistry.packs.size)
        assertTrue(themePacks.isNotEmpty())
    }

    @Test
    fun `auto filled icon keeps name suffix and mirroring`() {
        val icon = ImageVector.Builder(
            name = "probe",
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
            autoMirror = true,
        ).build()
        val filled = navFilledIcon("settings", icon)
        assertEquals("probe.filled", filled.name)
        assertTrue(filled.autoMirror)
        // Cached: same feature+icon returns the same instance.
        assertTrue(filled === navFilledIcon("settings", icon))
    }

    @Test
    fun `empty overlay key never collides with a route key`() {
        // A restored/forged Screen named "__empty__" duplicated the placeholder
        // entry's NavDisplay key and crashed the shell on entry.
        assertEquals("__empty__", overlayEmptyKey(listOf("more", "attendance")))
        assertEquals("__empty___", overlayEmptyKey(listOf("more", "__empty__")))
        assertEquals("__empty____", overlayEmptyKey(listOf("__empty__", "__empty___")))
    }

    @Test
    fun `inbox day label does not overflow at extreme epoch days`() {
        // epochDayOf saturates an extreme atMs to Int.MIN/MAX_VALUE; the Int
        // diff overflowed there (wrapped, relying on the year branch).
        assertTrue(dayLabel(day = Int.MIN_VALUE, today = 20_000) !in setOf("Today", "Yesterday", "Tomorrow"))
        assertTrue(dayLabel(day = Int.MAX_VALUE, today = 20_000) !in setOf("Today", "Yesterday", "Tomorrow"))
    }

    @Test
    fun `remote version text is cleaned and capped`() {
        // Remote-config display text: bidi/control marks and Unicode spaces
        // must not garble the pill/gate, and a huge version must not blow out
        // the update button.
        assertEquals("v1.2.3 available", remoteVersionTitle("1.2\u202E.3"))
        assertEquals("Update available", remoteVersionTitle("\u00A0\u200B"))
        assertEquals("1.2.3", normalizedVersion(" v1.2\u200B.3 "))
        assertEquals(32, normalizedVersion("1".repeat(100))?.length)
        assertEquals("Update unavailable", cleanDisplayText("Update\u00A0unavailable", 48))
    }
}
