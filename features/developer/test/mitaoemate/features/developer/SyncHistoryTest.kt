package mitaoemate.features.developer

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.StepState

class SyncHistoryTest {
    @Test
    fun progressIsTheElapsedShareClamped() {
        assertEquals(0f, syncProgress(from = 100, to = 200, now = 100))
        assertEquals(0.5f, syncProgress(from = 100, to = 200, now = 150))
        assertEquals(1f, syncProgress(from = 100, to = 200, now = 200))
        // Clock set back before the last check, or next check already due:
        // clamp instead of drawing a negative or over-full bar.
        assertEquals(0f, syncProgress(from = 100, to = 200, now = 50))
        assertEquals(1f, syncProgress(from = 100, to = 200, now = 500))
    }

    @Test
    fun progressNeedsASaneInterval() {
        assertNull(syncProgress(from = null, to = 200, now = 150))
        assertNull(syncProgress(from = 100, to = null, now = 150))
        assertNull(syncProgress(from = 200, to = 200, now = 200))
        assertNull(syncProgress(from = 200, to = 100, now = 150))
    }

    @Test
    fun progressSurvivesExtremeTimestamps() {
        // Long subtraction would wrap here and flip the bar.
        assertEquals(0f, syncProgress(from = Long.MIN_VALUE, to = Long.MAX_VALUE, now = Long.MIN_VALUE))
        assertEquals(1f, syncProgress(from = Long.MIN_VALUE, to = Long.MAX_VALUE, now = Long.MAX_VALUE))
        assertEquals(0.5f, syncProgress(from = Long.MIN_VALUE, to = Long.MAX_VALUE, now = 0) ?: Float.NaN, 0.001f)
    }

    @Test
    fun finishedCheckIncludesCutOffSavedRun() {
        // Finished, whenever it ran.
        assertTrue(isFinishedCheck(running = false, waiting = false, startT = 100, startedAt = 1_000))
        // Still going / OTP-held in this process: not checked yet.
        assertFalse(isFinishedCheck(running = true, waiting = false, startT = 1_500, startedAt = 1_000))
        assertFalse(isFinishedCheck(running = false, waiting = true, startT = 1_000, startedAt = 1_000))
        // Started before this process and never finished (app closed under
        // it): the most recent check, not hidden forever.
        assertTrue(isFinishedCheck(running = true, waiting = false, startT = 999, startedAt = 1_000))
        assertTrue(isFinishedCheck(running = false, waiting = true, startT = 999, startedAt = 1_000))
    }

    @Test
    fun skippedNoteNeverPrintsNullOrBlankReason() {
        // Saved history can carry a skipped step with no reason, and a bare
        // "skipped: " line gives an empty one: neither is "Skipped: null".
        assertEquals("Skipped", lastStepNote(StepState.SKIPPED, "Background sync", null))
        assertEquals("Skipped", lastStepNote(StepState.SKIPPED, "Background sync", ""))
        assertEquals("Skipped", lastStepNote(StepState.SKIPPED, "Background sync", "  "))
        assertEquals("Skipped: offline", lastStepNote(StepState.SKIPPED, "Background sync", "offline"))
        assertEquals("Nothing new", lastStepNote(StepState.DONE, "Nothing new", null))
    }

    @Test
    fun nextAnswerFromOtherSettingsReadsAsLoading() {
        // produceState keeps its value across a key change: after a
        // sync-hours change the old interval's answer must not show as the
        // new one's next check, and an answered null is not "not asked yet".
        assertEquals(false to null, nextStateFor(null, backgroundSync = true, syncHours = 3))
        assertEquals(true to 123L, nextStateFor(NextAnswer(true, 3, 123L), backgroundSync = true, syncHours = 3))
        assertEquals(true to null, nextStateFor(NextAnswer(true, 3, null), backgroundSync = true, syncHours = 3))
        assertEquals(false to null, nextStateFor(NextAnswer(true, 3, 123L), backgroundSync = true, syncHours = 6))
        assertEquals(false to null, nextStateFor(NextAnswer(true, 3, 123L), backgroundSync = false, syncHours = 3))
    }

    @Test
    fun atTextSurvivesExtremeTimestamps() {
        val now = 1_700_000_000_000L
        assertTrue(atText(now, h24 = true, now = now).startsWith("Today "))
        // A torn log's stamp at either Long extreme must not wrap onto a
        // relative day; it reads as some far date with a clock time.
        for (t in listOf(Long.MAX_VALUE, Long.MIN_VALUE)) {
            val text = atText(t, h24 = true, now = now)
            assertFalse(text.startsWith("Today "), text)
            assertFalse(text.startsWith("Tomorrow "), text)
            assertFalse(text.startsWith("Yesterday "), text)
            assertTrue(':' in text, text)
        }
    }

    @Test
    fun atTextCarriesTheYearOutsideThisYear() {
        // now is mid-November 2023 (IST): 400 days back is 2022 and must
        // say so; 30 days back is this year and must not gain a year.
        val now = 1_700_000_000_000L
        val dayMs = 86_400_000L
        assertTrue(atText(now - 400 * dayMs, h24 = true, now = now).contains(" 2022 "), atText(now - 400 * dayMs, h24 = true, now = now))
        assertFalse(atText(now - 30 * dayMs, h24 = true, now = now).contains("2023"), atText(now - 30 * dayMs, h24 = true, now = now))
    }
}
