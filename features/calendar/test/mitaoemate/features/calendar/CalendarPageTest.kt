package mitaoemate.features.calendar

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Calendar bridge switch (CalendarPage.kt): demo data only on the
 * explicit demo account, the bridge record for everyone else, and
 * absent bridge optionals stay absent in the mirror record. The
 * demo bundle itself is holidays + exams only — no instructional
 * days, no semester start/end invented around them.
 */
class CalendarPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoDataLabel is unconditional and the
        // caller gates it on this judgement (isDemo), so a padded
        // demo identity gets the fictional bundle and its label
        // together, never one without the other.
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            CalendarDataSource.DemoBundle,
            calendarDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            CalendarDataSource.DemoBundle,
            calendarDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
        assertEquals(
            CalendarDataSource.DemoBundle,
            calendarDataSource(demoStanding = false, username = "  ", localUser = "DEMO2026"),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = "student1"))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = null))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = ""))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = false, username = "DEMO2027"))
        // Identity first: a real username is never demo on a stale
        // Demo standing (the shell's judging) — the fictional bundle
        // must not replace a real account's bridge calendar.
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = true, username = "student1"))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = true, username = " student1 "))
        assertEquals(CalendarDataSource.Bridge, calendarDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser.
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = false, username = null, localUser = "DEMO2027"),
        )
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        // Null/blank is transition noise, not a real account: the
        // Demo standing still gets its labelled bundle.
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = true, username = null))
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = true, username = ""))
        assertEquals(CalendarDataSource.DemoBundle, calendarDataSource(demoStanding = true, username = "  "))
        assertEquals(
            CalendarDataSource.DemoBundle,
            calendarDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            CalendarDataSource.DemoBundle,
            calendarDataSource(demoStanding = true, username = null, localUser = "  "),
        )
        // Signed out in both slices is Bridge, never demo.
        assertEquals(
            CalendarDataSource.Bridge,
            calendarDataSource(demoStanding = false, username = "  ", localUser = null),
        )
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val holiday = CalendarEventRecord(
            date = "2027-01-01",
            kind = CalendarEventKindRecord.Holiday,
            title = "Founders Day",
            subtitle = null,
            startMin = null,
            endMin = null,
        )
        assertNull(holiday.subtitle)
        assertNull(holiday.startMin)
        val record = CalendarRecord(listOf(holiday), holidayCount = 1u, examCount = 0u, fetchedAtUnix = 0uL)
        assertEquals(1, record.events.size)
    }

    @Test
    fun demoCalendarIsHolidaysAndExamsOnlyInDateOrder() {
        assertEquals(2u, demoCalendar.holidayCount)
        assertEquals(4u, demoCalendar.examCount)
        assertEquals(
            demoCalendar.events.size,
            (demoCalendar.holidayCount + demoCalendar.examCount).toInt(),
        )
        assertEquals(
            listOf(CalendarEventKindRecord.Holiday, CalendarEventKindRecord.Holiday),
            demoCalendar.events.take(2).map { it.kind },
        )
        assertTrue(demoCalendar.events.drop(2).all { it.kind == CalendarEventKindRecord.Exam })
        assertEquals(
            demoCalendar.events.map { it.date }.sorted(),
            demoCalendar.events.map { it.date },
        )
        // Demo data was never fetched.
        assertEquals(0uL, demoCalendar.fetchedAtUnix)
    }
}
