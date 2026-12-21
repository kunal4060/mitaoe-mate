package mitaoemate.features.wrapped

import kotlin.test.Test
import kotlin.test.assertEquals

class WrappedStateTest {
    @Test
    fun captureSnapshotIsFrozenAgainstLaterTaps() {
        // The live state stays tappable while a share image is drawn (the
        // Grid/Receipt switch, Replay): the capture's copy must not follow.
        val live = StoryState().apply {
            guess = 2
            guessed = true
            unsealed = true
            receipt = true
        }
        val shot = live.snapshot()
        live.reset()
        assertEquals(2, shot.guess)
        assertEquals(true, shot.guessed)
        assertEquals(true, shot.unsealed)
        assertEquals(true, shot.receipt)
    }

    @Test
    fun sundayWeekdayBarIsNotDropped() {
        // Monday-first seven values; take(6) lost a Sunday worst/quietest day.
        assertEquals(listOf(1, 0, 2, 0, 0, 0, 5), weekdayBars(listOf(1, 0, 2, 0, 0, 0, 5), day = 6))
        assertEquals(listOf(1, 0, 2, 0, 0, 0, 5), weekdayBars(listOf(1, 0, 2, 0, 0, 0, 5), day = 2))
        // No Sunday data and another day picked: the Mon–Sat chart is unchanged.
        assertEquals(listOf(1, 0, 2, 0, 0, 0), weekdayBars(listOf(1, 0, 2, 0, 0, 0, 0), day = 2))
    }
}
