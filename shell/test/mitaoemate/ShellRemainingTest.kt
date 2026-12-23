package mitaoemate

import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ActivityEntry
import mitaoemate.core.ActivityRun
import mitaoemate.core.Problem
import mitaoemate.core.ProblemKind
import mitaoemate.core.SyncOutcome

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
    fun `update exemption is the true demo only, identity first`() {
        // DEMO2026 named (trimmed, any case, either slice) is exempt even
        // before its standing flips to Demo.
        assertTrue(demoUpdateExempt(standingDemo = false, " DEMO2026 ", null))
        assertTrue(demoUpdateExempt(standingDemo = false, null, "demo2026"))
        assertTrue(demoUpdateExempt(standingDemo = true, "DEMO2026", " demo2026 "))
        // Standing decides only when nobody is named (blank/null slices).
        assertTrue(demoUpdateExempt(standingDemo = true, null, "  "))
        assertFalse(demoUpdateExempt(standingDemo = false, null, ""))
        // A real named identity is never exempt: not on a stale Demo
        // standing, and not beside a demo identity in the other slice.
        assertFalse(demoUpdateExempt(standingDemo = true, "24BCE1234", null))
        assertFalse(demoUpdateExempt(standingDemo = true, " 24BCE1234 ", null))
        assertFalse(demoUpdateExempt(standingDemo = true, "DEMO2026", "24BCE1234"))
        assertFalse(demoUpdateExempt(standingDemo = false, "24BCE1234", " DEMO2026 "))
    }

    @Test
    fun `fetch all runs only for a named real identity`() {
        // Standing is not an input: a real username fetches even under a
        // stale Demo standing, and the demo cannot fetch before its
        // standing flips — padded or lower-case included.
        assertTrue(fetchAllCanRun("24BCE1234"))
        assertTrue(fetchAllCanRun(" 24BCE1234 "))
        assertFalse(fetchAllCanRun("DEMO2026"))
        assertFalse(fetchAllCanRun(" demo2026 "))
        // Nobody named: no credentials to fetch with.
        assertFalse(fetchAllCanRun(null))
        assertFalse(fetchAllCanRun(""))
        assertFalse(fetchAllCanRun("   "))
        // Guarded multi-identity with the shell's LocalUser slice: a real
        // identity there fetches while the account slice still names
        // DEMO2026 or nobody, and a real account username wins over a
        // DEMO2026 LocalUser; demo or nobody in both slices never fetches.
        assertTrue(fetchAllCanRun("DEMO2026", localUser = " 24BCE1234 "))
        assertTrue(fetchAllCanRun(null, localUser = "24BCE1234"))
        assertTrue(fetchAllCanRun("  ", localUser = "24BCE1234"))
        assertTrue(fetchAllCanRun("24BCE1234", localUser = " demo2026 "))
        assertFalse(fetchAllCanRun("DEMO2026", localUser = " demo2026 "))
        assertFalse(fetchAllCanRun(null, localUser = "DEMO2026"))
        assertFalse(fetchAllCanRun(null, localUser = "  "))
    }

    @Test
    fun `fetch all owner is the authorising real identity and rechecks stay owner-bound`() {
        // The account slice wins when both name a student; LocalUser alone
        // authorises (and owns) the run while the account slice lags.
        assertEquals("24BCE1234", fetchAllOwner(" 24BCE1234 ", localUser = "24BCE9999"))
        assertEquals("24BCE1234", fetchAllOwner("DEMO2026", localUser = " 24BCE1234 "))
        assertEquals("24BCE1234", fetchAllOwner(null, localUser = "24BCE1234"))
        assertEquals<String?>(null, fetchAllOwner("DEMO2026", localUser = " demo2026 "))
        assertEquals<String?>(null, fetchAllOwner(null, localUser = "  "))
        // Rechecks compare the owner with the live account username,
        // padding/case aside; another account (or nobody, or a blank
        // owner) never matches, so a mid-run sign-out/in cannot inherit
        // the status or the store cap.
        assertTrue(sameFetchAllOwner("24BCE1234", " 24bce1234 "))
        assertFalse(sameFetchAllOwner("24BCE1234", "24BCE9999"))
        assertFalse(sameFetchAllOwner("24BCE1234", "DEMO2026"))
        assertFalse(sameFetchAllOwner("24BCE1234", null))
        assertFalse(sameFetchAllOwner(null, "24BCE1234"))
        assertFalse(sameFetchAllOwner("  ", "  "))
    }

    @Test
    fun `fetch all final status never dresses a zero fetch as updated`() {
        assertEquals("Updated 1 page", fetchAllFinalStatus(SyncOutcome.DONE, 1u, 0u))
        assertEquals("Updated 3 pages", fetchAllFinalStatus(SyncOutcome.DONE, 3u, 0u))
        assertEquals(
            "Updated 2 pages (1 page couldn't load)",
            fetchAllFinalStatus(SyncOutcome.DONE, 2u, 1u),
        )
        // DONE with every page failed is a failure, not "Updated 0 pages".
        assertEquals(
            "Couldn't update — 1 page couldn't load",
            fetchAllFinalStatus(SyncOutcome.DONE, 0u, 1u),
        )
        assertEquals(
            "Nothing updated — no pages were fetched",
            fetchAllFinalStatus(SyncOutcome.DONE, 0u, 0u),
        )
    }

    @Test
    fun `fetch all stopped runs say what landed before stopping`() {
        assertEquals(
            "Updated 2 pages, then stopped — ERP didn't accept your password",
            fetchAllFinalStatus(SyncOutcome.REJECTED, 2u, 0u),
        )
        assertEquals(
            "Stopped — ERP didn't accept your password",
            fetchAllFinalStatus(SyncOutcome.REJECTED, 0u, 0u),
        )
        assertEquals(
            "Updated 1 page, then stopped — sign in again to finish refreshing",
            fetchAllFinalStatus(SyncOutcome.STOPPED_AT_OTP, 1u, 0u),
        )
        // A cancellation is stated, not silently reverted to the idle subtitle.
        assertEquals(
            "Stopped — updated 2 pages before cancelling",
            fetchAllFinalStatus(SyncOutcome.CANCELLED, 2u, 0u),
        )
        assertEquals(
            "Refresh stopped — nothing was updated",
            fetchAllFinalStatus(SyncOutcome.CANCELLED, 0u, 0u),
        )
        assertEquals(
            "Updated 1 page, then couldn't finish. Try again.",
            fetchAllFinalStatus(SyncOutcome.FAILED, 1u, 1u),
        )
        assertEquals(
            "Couldn't refresh right now. Try again.",
            fetchAllFinalStatus(null, 0u, 0u),
        )
    }

    @Test
    fun `fetch all final status ages instead of reading as current`() {
        val finished = 1_000_000L
        // In-flight progress carries no age; a final result does.
        assertEquals("Updating semesters…", fetchAllStatusLabel("Updating semesters…", null, finished))
        assertEquals(
            "Updated 1 page · just now",
            fetchAllStatusLabel("Updated 1 page", finished, finished + 30_000),
        )
        assertEquals(
            "Updated 1 page · 2 h ago",
            fetchAllStatusLabel("Updated 1 page", finished, finished + 2 * 3_600_000L),
        )
        // Clock moved back: never a future/negative age.
        assertEquals(
            "Updated 1 page · just now",
            fetchAllStatusLabel("Updated 1 page", finished, finished - 3_600_000L),
        )
        assertNull(fetchAllStatusLabel(null, finished, finished))
    }

    @Test
    fun `background failure is not masked by an unrelated later success`() {
        fun entry(id: ULong, label: String, run: ActivityRun) =
            ActivityEntry(id, "flow.$id", label, 0L, run)
        fun failed(kind: ProblemKind) = ActivityRun.Failed(
            10L,
            Problem(kind, "t", "m", "f", retryable = true, userInitiated = false, scope = null),
        )
        // Finished newest first: unrelated success on top, offline sync failure below.
        val masked = listOf(
            entry(2uL, "Refreshing marks", ActivityRun.Done(5L)),
            entry(1uL, "Syncing semesters", failed(ProblemKind.OFFLINE)),
        )
        assertEquals(ProblemKind.OFFLINE, unresolvedProblem(masked)?.kind)
        // The same work succeeding later (any verb) resolves it.
        val resolved = listOf(
            entry(3uL, "Updating semesters", ActivityRun.Done(5L)),
            entry(2uL, "Refreshing marks", ActivityRun.Done(5L)),
            entry(1uL, "Syncing semesters", failed(ProblemKind.OFFLINE)),
        )
        assertNull(unresolvedProblem(resolved))
        // A cancellation of the retry neither raises nor clears the failure.
        val cancelled = listOf(
            entry(3uL, "Syncing semesters", ActivityRun.Cancelled(5L)),
            entry(1uL, "Syncing semesters", failed(ProblemKind.ERP_DOWN)),
        )
        assertEquals(ProblemKind.ERP_DOWN, unresolvedProblem(cancelled)?.kind)
        // Running work alone is no verdict; a lone cancellation is not a problem.
        assertNull(unresolvedProblem(listOf(entry(1uL, "Syncing semesters", ActivityRun.Running))))
        assertNull(unresolvedProblem(listOf(entry(1uL, "Syncing semesters", ActivityRun.Cancelled(5L)))))
        assertNull(unresolvedProblem(emptyList()))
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
