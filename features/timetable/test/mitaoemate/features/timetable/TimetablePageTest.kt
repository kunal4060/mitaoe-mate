package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (TimetablePage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
 */
class TimetablePageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = "student1"))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = null))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = ""))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = timetableBridgeProblem()
        assertEquals("Timetable isn't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val record = TimetableRecord(semester = null, session = null, slots = emptyList(), fetchedAtUnix = 0uL)
        assertEquals(emptyList(), record.slots)
        val slot = TimetableSlotRecord("Mon", "09:00", null, null, "CS101", null)
        assertNull(slot.courseName)
        assertNull(slot.startMin)
    }
}
