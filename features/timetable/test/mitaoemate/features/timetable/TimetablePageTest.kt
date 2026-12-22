package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import mitaoemate.core.ErpTimetable
import mitaoemate.core.ErpTimetableSlot

/**
 * Bridge record seam (TimetablePage.kt): demo label only on the
 * explicit demo account, the FFI → display adapter is a 1:1 copy,
 * and absent bridge optionals stay absent in the mirror record.
 */
class TimetablePageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoLabel() {
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(TimetableDataSource.DemoBundle, timetableDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsAreBridgeNeverDemo() {
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = "student1"))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = null))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = ""))
        assertEquals(TimetableDataSource.Bridge, timetableDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun adapterCopiesEveryFieldAndKeepsAbsentsAbsent() {
        val record = ErpTimetable(
            semester = "Semester 3",
            session = "2026-27",
            slots = listOf(
                ErpTimetableSlot("Mon", "09:00-10:00", 540u, 600u, "23CS301", null),
                ErpTimetableSlot("Tue", "Lab", null, null, "23CS304", "Data Structures Lab"),
            ),
            fetchedAtUnix = 1797811200uL,
        ).toTimetableRecord()
        assertEquals("Semester 3", record.semester)
        assertEquals("2026-27", record.session)
        assertEquals(1797811200uL, record.fetchedAtUnix)
        assertEquals(2, record.slots.size)
        assertNull(record.slots[0].courseName)
        assertEquals(540u.toUShort(), record.slots[0].startMin)
        assertNull(record.slots[1].startMin)
        assertEquals("Data Structures Lab", record.slots[1].courseName)
        // Slot time: parsed minutes format, unparsed labels stay verbatim.
        assertEquals("09:00–10:00", slotTime(record.slots[0]))
        assertEquals("Lab", slotTime(record.slots[1]))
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
