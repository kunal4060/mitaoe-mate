package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot
import mitaoemate.core.DayClass
import mitaoemate.core.TimetableDay

class AgendaDayTest {
    private fun slot(start: Int, end: Int, code: String) =
        ClassSlot(0, start, end, code, code, ClassKind.THEORY, "", "", "A1", "", null)

    private fun day(vararg classes: DayClass) =
        TimetableDay(10, classes.toList(), null, null, false, false, true, false, emptyList(), 0, null)

    @Test
    fun clashingClassAlreadyStartedIsNowNotLater() {
        // A 9:00-12:00 and B 10:00-11:00 clash; at 10:30 both are under way, so B must
        // not render as Later with a negative "in -30m" countdown.
        val a = DayClass(slot(540, 720, "A"), ClassDay.HELD, false, null)
        val b = DayClass(slot(600, 660, "B"), ClassDay.HELD, false, null)
        val agenda = AgendaDay(day(a, b), today = 10, minuteNow = 630)
        assertEquals(ClassState.Now, agenda.stateOf(a))
        assertEquals(ClassState.Now, agenda.stateOf(b))
        assertEquals(2, agenda.remaining)
    }

    @Test
    fun offClassWhoseTimePassedTodayIsDone() {
        val off = DayClass(slot(540, 590, "A"), ClassDay.OFF, false, null)
        val agenda = AgendaDay(day(off), today = 10, minuteNow = 600)
        assertEquals(ClassState.Done, agenda.stateOf(off))
    }

    @Test
    fun gapOpensWhenLastMeetingClassEndsUnderClash() {
        // A 9:00-12:00, B 10:00-11:00 (clash), C 12:30-13:20: free time before C is
        // 30 minutes from A's end, not 90 from B's.
        val a = DayClass(slot(540, 720, "A"), ClassDay.HELD, false, null)
        val b = DayClass(slot(600, 660, "B"), ClassDay.HELD, false, null)
        val c = DayClass(slot(750, 800, "C"), ClassDay.HELD, false, null)
        val agenda = AgendaDay(day(a, b, c), today = 10, minuteNow = 480)
        assertEquals(720, agenda.gapStartBefore(2))
        assertEquals(30, agenda.gapBefore(2))
    }

    @Test
    fun codeOnlySlotTitleFallsBackToCode() {
        // ERP rows can be code-only: the focus card / list headline must not be nameless.
        assertEquals("CSE1001", slotTitle(ClassSlot(0, 540, 590, "CSE1001", "", ClassKind.THEORY, "", "", "A1", "", null)))
        assertEquals("Class", slotTitle(ClassSlot(0, 540, 590, "", "", ClassKind.THEORY, "", "", "A1", "", null)))
        assertEquals("Course", slotTitle(slot(540, 590, "Course")))
    }

    @Test
    fun offClassDoesNotHoldTheGap() {
        // A held 9:00-10:00, B off 10:00-12:00, C held 12:30: free from 10:00.
        val a = DayClass(slot(540, 600, "A"), ClassDay.HELD, false, null)
        val b = DayClass(slot(600, 720, "B"), ClassDay.OFF, false, null)
        val c = DayClass(slot(750, 800, "C"), ClassDay.HELD, false, null)
        val agenda = AgendaDay(day(a, b, c), today = 10, minuteNow = 480)
        assertEquals(600, agenda.gapStartBefore(2))
        assertEquals(150, agenda.gapBefore(2))
    }
}
