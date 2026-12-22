package mitaoemate.features.calendar

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (CalendarPage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
 */
class CalendarPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = "student1"))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = null))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = ""))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = calendarBridgeProblem()
        assertEquals("Calendar isn't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val holiday = CalendarHolidayRecord("Founders Day", "2027-01-01", null)
        assertNull(holiday.day)
        val record = CalendarRecord(listOf(holiday), 0uL)
        assertEquals(1, record.holidays.size)
    }
}
