package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * The bridge-record → agenda adapter (TimetableScreen.kt): the
 * weekly ERP pattern laid over this week and next for the copied
 * AgendaView, with absent room/faculty/calendar/attendance data
 * staying absent and unplaceable slots kept out of the rail.
 */
class AgendaAdapterTest {
    private fun slot(
        weekday: String,
        start: Int?,
        end: Int?,
        code: String,
        name: String? = null,
    ) = TimetableSlotRecord(
        weekday = weekday,
        slotLabel = "label-$code",
        startMin = start?.toUShort(),
        endMin = end?.toUShort(),
        courseCode = code,
        courseName = name,
    )

    private fun record(vararg slots: TimetableSlotRecord) =
        TimetableRecord(semester = null, session = null, slots = slots.toList(), fetchedAtUnix = 0u)

    // Wednesday 2026-12-23, days since 1970-01-01.
    private val wednesday = 20810

    @Test
    fun laysWeeklyPatternOverThisWeekAndNextFromMonday() {
        val days = agendaDays(
            record(slot("Mon", 540, 600, "MON9"), slot("Wed", 660, 720, "WED11", "Maths")),
            today = wednesday,
        )
        assertEquals(14, days.size)
        assertEquals(wednesday - 2, days.first().day) // Monday
        assertEquals(wednesday + 11, days.last().day) // next Sunday
        assertEquals(listOf("MON9"), days[0].classes.map { it.slot.code })
        assertEquals(listOf("MON9"), days[7].classes.map { it.slot.code })
        assertEquals(listOf("WED11"), days[2].classes.map { it.slot.code })
        assertTrue(days[1].classes.isEmpty())
        val wed = days[2].classes.single().slot
        assertEquals(2, wed.day) // 0 = Monday
        assertEquals(660, wed.start)
        assertEquals(720, wed.end)
        assertEquals("Maths", wed.name)
    }

    @Test
    fun absentDataStaysAbsent() {
        val days = agendaDays(record(slot("Wed", 540, 600, "CODEONLY")), today = wednesday)
        val day = days[2]
        val slot = day.classes.single().slot
        assertEquals("", slot.name) // code-only row: title falls back to the code
        assertEquals("CODEONLY", slotTitle(slot))
        assertEquals("", slot.room)
        assertEquals("", slot.block)
        assertEquals("", slot.faculty)
        assertEquals("", slot.slot)
        assertNull(slot.credits)
        assertNull(day.mark)
        assertNull(day.title)
        assertTrue(day.papers.isEmpty())
        assertEquals(0, day.classDaysLeft)
        assertNull(day.upcomingExam)
        assertFalse(day.classes.single().lastClass)
        assertNull(day.classes.single().posted)
    }

    @Test
    fun unplaceableSlotsStayOffTheRail() {
        val untimed = slot("Mon", null, null, "UNTIMED")
        val zero = slot("Mon", 540, 540, "ZERO")
        val unknown = slot("Funday", 540, 600, "UNKNOWN")
        assertFalse(untimed.placeable())
        assertFalse(zero.placeable())
        assertFalse(unknown.placeable())
        assertTrue(slot("Sun", 1380, 1440, "LATE").placeable())
        // Nothing placeable: no agenda of invented empty days.
        assertTrue(agendaDays(record(untimed, zero, unknown), today = wednesday).isEmpty())
        // Mixed: only the placeable slot reaches the rail.
        val days = agendaDays(record(untimed, slot("Mon", 540, 600, "MON9")), today = wednesday)
        assertEquals(listOf("MON9"), days[0].classes.map { it.slot.code })
    }

    @Test
    fun elapsedFractionMovesThroughTheClass() {
        assertEquals(0f, elapsedFraction(540, 600, 540))
        assertEquals(0.5f, elapsedFraction(540, 600, 570))
        assertEquals(1f, elapsedFraction(540, 600, 600))
        assertEquals(0f, elapsedFraction(540, 600, 480))
        assertEquals(0f, elapsedFraction(600, 600, 600))
    }
}
