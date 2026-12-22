package mitaoemate.features.timetable

import androidx.compose.ui.unit.Dp
import kotlin.math.abs
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.CalendarMark
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassStatus
import mitaoemate.core.ClassSlot
import mitaoemate.core.DayClass
import mitaoemate.core.TimetableDay

class WeeklyGridTest {
    // Epoch days: 1970-01-04 (3) was a Sunday, so the grid displays the coming week
    // 1970-01-05 (4, Monday) .. 1970-01-11 (10, Sunday).
    @Test
    fun sundayHasNoColumnInComingWeek() {
        assertEquals(0, weeklyTodayWeekday(today = 3, displayedDays = (4..10).toList()))
    }

    @Test
    fun dayInDisplayedWeekIsToday() {
        // Wednesday 1970-01-07 (6) and Sunday 1970-01-11 (10) are in the displayed week.
        assertEquals(3, weeklyTodayWeekday(today = 6, displayedDays = (4..10).toList()))
        assertEquals(7, weeklyTodayWeekday(today = 10, displayedDays = (4..10).toList()))
    }

    @Test
    fun noDisplayedWeekHasNoToday() {
        assertEquals(0, weeklyTodayWeekday(today = 6, displayedDays = null))
        assertEquals(0, weeklyTodayWeekday(today = 3, displayedDays = emptyList()))
    }

    private fun span(column: Int, start: Int, end: Int) = WeeklySpan(column, start * 60, end * 60)

    private fun lane(lane: Int, lanes: Int, clash: Boolean) = WeeklyLane(lane, lanes, clash)

    @Test
    fun touchingClassesKeepFullWidth() {
        // 9-10 then 10-11 merely touch, and the same time in another column is no clash.
        assertEquals(
            listOf(lane(0, 1, false), lane(0, 1, false), lane(0, 1, false)),
            weeklyLanes(listOf(span(0, 9, 10), span(0, 10, 11), span(1, 9, 10))),
        )
    }

    @Test
    fun identicalClashSplitsIntoLanes() {
        assertEquals(
            listOf(lane(0, 2, true), lane(1, 2, true)),
            weeklyLanes(listOf(span(0, 9, 10), span(0, 9, 10))),
        )
    }

    @Test
    fun threeWayClashGetsThreeLanes() {
        assertEquals(
            listOf(lane(0, 3, true), lane(1, 3, true), lane(2, 3, true)),
            weeklyLanes(listOf(span(0, 9, 10), span(0, 9, 10), span(0, 9, 10))),
        )
    }

    @Test
    fun laneIsReusedOnceItsClassEnds() {
        // A 9-12 with B 9-10 and C 10-11 beside it: B and C share the second lane.
        assertEquals(
            listOf(lane(0, 2, true), lane(1, 2, true), lane(1, 2, true)),
            weeklyLanes(listOf(span(0, 9, 12), span(0, 9, 10), span(0, 10, 11))),
        )
    }

    @Test
    fun chainedOverlapsShareLaneCount() {
        // A 9-10, B 9:30-10:30, C 10-11: A and C only touch, but both clash B,
        // so all three stay half-width and C reuses A's lane.
        val spans = listOf(
            WeeklySpan(0, 9 * 60, 10 * 60),
            WeeklySpan(0, 9 * 60 + 30, 10 * 60 + 30),
            WeeklySpan(0, 10 * 60, 11 * 60),
        )
        assertEquals(listOf(lane(0, 2, true), lane(1, 2, true), lane(0, 2, true)), weeklyLanes(spans))
    }

    @Test
    fun classAfterClashReturnsToFullWidth() {
        // The 10-11 class touches both clashing 9-10 classes, so it is no part of the clash.
        assertEquals(
            listOf(lane(0, 2, true), lane(1, 2, true), lane(0, 1, false)),
            weeklyLanes(listOf(span(0, 9, 10), span(0, 9, 10), span(0, 10, 11))),
        )
    }

    @Test
    fun shortTouchingClassSplitsLanesWithoutClash() {
        // A 10-minute class still renders at the 30.dp minimum height, so the class
        // touching it would overlap it full-width; they split lanes, but raw times
        // do not overlap, so neither is badged a clash.
        val spans = listOf(WeeklySpan(0, 9 * 60, 9 * 60 + 10), WeeklySpan(0, 9 * 60 + 10, 10 * 60))
        assertEquals(listOf(lane(0, 2, false), lane(1, 2, false)), weeklyLanes(spans))
    }

    @Test
    fun shortLaneIsReusedAfterVisualHeight() {
        // 9:00-9:10 and 9:10-9:20 are both minimum-height; at 9:23 the first block's
        // visual occupancy ends, so the third class reuses its lane.
        val spans = listOf(
            WeeklySpan(0, 9 * 60, 9 * 60 + 10),
            WeeklySpan(0, 9 * 60 + 10, 9 * 60 + 20),
            WeeklySpan(0, 9 * 60 + 23, 10 * 60),
        )
        assertEquals(listOf(lane(0, 2, false), lane(1, 2, false), lane(0, 2, false)), weeklyLanes(spans))
    }

    @Test
    fun classAfterVisualHeightKeepsFullWidth() {
        // 9:23 is exactly where a minimum-height 9:00 block stops overlapping.
        val spans = listOf(WeeklySpan(0, 9 * 60, 9 * 60 + 10), WeeklySpan(0, 9 * 60 + 23, 10 * 60))
        assertEquals(listOf(lane(0, 1, false), lane(0, 1, false)), weeklyLanes(spans))
    }

    @Test
    fun zeroLengthClassInsideLongClassSplitsWithoutClash() {
        val spans = listOf(span(0, 9, 10), WeeklySpan(0, 9 * 60, 9 * 60))
        assertEquals(listOf(lane(0, 2, false), lane(1, 2, false)), weeklyLanes(spans))
    }

    @Test
    fun manyWayClashWidensColumnUpToCap() {
        assertEquals(108f, weeklyMinDayWidth(1).value)
        assertEquals(108f, weeklyMinDayWidth(2).value)
        assertEquals(116f, weeklyMinDayWidth(3).value)
        assertEquals(230f, weeklyMinDayWidth(6).value)
        assertEquals(230f, weeklyMinDayWidth(20).value)
        assertEquals(36f, weeklyLaneWidth(Dp(230f), 6).value)
    }

    @Test
    fun extremeLaneCountNeverMeasuresNegative() {
        // 53+ lanes in a 108.dp column used to produce a zero/negative fixed width.
        assertEquals(1f, weeklyLaneWidth(Dp(108f), 53).value)
        assertEquals(1f, weeklyLaneWidth(Dp(108f), 200).value)
        assertEquals(104f, weeklyLaneWidth(Dp(108f), 1).value)
    }

    @Test
    fun gridSlackCoversMinimumHeightBlockAtGridEnd() {
        assertEquals(8f, weeklyGridSlackDp(listOf(span(0, 9, 10)), gridEnd = 10 * 60).value)
        assertEquals(8f, weeklyGridSlackDp(emptyList(), gridEnd = 10 * 60).value)
        // Zero-length at the last hour line hangs 1.5 + 30.dp below it.
        assertEquals(31.5f, weeklyGridSlackDp(listOf(WeeklySpan(0, 10 * 60, 10 * 60)), gridEnd = 10 * 60).value)
        // A 10-minute class ending at the grid end hangs about 18.17.dp below it.
        val slack = weeklyGridSlackDp(listOf(WeeklySpan(0, 9 * 60 + 50, 10 * 60)), gridEnd = 10 * 60)
        assertTrue(abs(slack.value - 18.1667f) < 0.01f, "slack was $slack")
    }

    @Test
    fun lanesFollowInputOrderNotStartOrder() {
        // Listed latest-first; the earlier class still takes the left lane.
        val spans = listOf(WeeklySpan(0, 9 * 60 + 30, 10 * 60 + 30), span(0, 9, 10))
        assertEquals(listOf(lane(1, 2, true), lane(0, 2, true)), weeklyLanes(spans))
    }

    @Test
    fun offClassSplitsLanesButNeverClashes() {
        // Lab FAT day: the theory class is off and the lab meets at the same time.
        // The template still splits lanes so both stay readable, but neither is
        // badged a clash, matching the agenda's meeting-only test.
        val spans = listOf(
            WeeklySpan(0, 9 * 60, 10 * 60, off = true),
            WeeklySpan(0, 9 * 60, 10 * 60),
            WeeklySpan(1, 9 * 60, 10 * 60, off = true),
            WeeklySpan(1, 9 * 60, 10 * 60, off = true),
        )
        assertEquals(
            listOf(lane(0, 2, false), lane(1, 2, false), lane(0, 2, false), lane(1, 2, false)),
            weeklyLanes(spans),
        )
    }

    private fun slot(day: Int, start: Int, end: Int, code: String) =
        ClassSlot(day, start, end, code, code, ClassKind.THEORY, "", "", "A1", "", null)

    private fun date(day: Int, vararg classes: DayClass) =
        TimetableDay(day, classes.toList(), null, null, false, false, true, false, emptyList(), 0, null)

    @Test
    fun shiftedDayWithNoClassesShowsNoTemplate() {
        // Saturday (day 6) follows Monday's order and Monday has no classes, so the
        // date's class list is empty: Saturday's own template must not show as held.
        val saturday = slot(day = 5, start = 540, end = 590, code = "SAT")
        val dates = (0..5).map { date(4 + it) } + date(10)
        assertEquals(emptyList(), weeklyBlocks(listOf(saturday), listOf(6), dates).map { it.slot.code })
        // With no date at all (short window) the bare template still shows.
        assertEquals(listOf("SAT"), weeklyBlocks(listOf(saturday), listOf(6), null).map { it.slot.code })
    }

    @Test
    fun shiftedDayShowsFollowedClassesWithTheirEntries() {
        val monday = slot(day = 0, start = 540, end = 590, code = "MON")
        val saturday = slot(day = 5, start = 600, end = 650, code = "SAT")
        val entry = DayClass(monday, ClassDay.HELD, false, null)
        val dates = (0..4).map { date(4 + it) } + date(9, entry)
        val blocks = weeklyBlocks(listOf(monday, saturday), listOf(6), dates)
        assertEquals(listOf("MON"), blocks.map { it.slot.code })
        assertEquals(entry, blocks.single().entry)
        assertEquals(0, blocks.single().column)
    }

    @Test
    fun dateClassesAreShownAsListedNotCompletedFromTemplate() {
        // Monday's template has two classes but the displayed Monday lists only the
        // first, off: the second must not reappear from the template as held, and
        // identical duplicate entries keep their own posted status instead of both
        // resolving to the first equal entry.
        val first = slot(day = 0, start = 540, end = 590, code = "ONE")
        val second = slot(day = 0, start = 600, end = 650, code = "TWO")
        val off = DayClass(first, ClassDay.OFF, false, null)
        val blocks = weeklyBlocks(listOf(first, second), listOf(1), listOf(date(4, off)))
        assertEquals(listOf("ONE"), blocks.map { it.slot.code })
        assertEquals(off, blocks.single().entry)
        assertTrue(blocks.single().off)

        val present = DayClass(first, ClassDay.HELD, false, ClassStatus.PRESENT)
        val absent = DayClass(first, ClassDay.HELD, false, ClassStatus.ABSENT)
        val duplicates = weeklyBlocks(listOf(first, first), listOf(1), listOf(date(4, present, absent)))
        assertEquals(listOf(present, absent), duplicates.map { it.entry })
    }

    @Test
    fun rtlMirrorsColumnsUnderTheirHeaders() {
        // Five 108.dp columns: Monday is the leftmost in LTR and the rightmost in RTL,
        // where the header Row lays it; place()/canvas x are physical either way.
        assertEquals(2f, weeklyPhysicalLeft(Dp(2f), Dp(104f), Dp(540f), rtl = false).value)
        assertEquals(434f, weeklyPhysicalLeft(Dp(2f), Dp(104f), Dp(540f), rtl = true).value)
        assertEquals(0f, weeklyPhysicalLeft(Dp(432f), Dp(108f), Dp(540f), rtl = true).value)
    }

    @Test
    fun clashUsesRawTimesNotClampedGeometry() {
        // Both clamp to midnight for geometry, but their raw ERP times overlap, so
        // they badge as a clash exactly as the agenda's raw-time test badges them.
        val before = listOf(
            WeeklySpan(0, 0, 0, rawStart = -120, rawEnd = -60),
            WeeklySpan(0, 0, 0, rawStart = -90, rawEnd = -30),
        )
        assertEquals(listOf(lane(0, 2, true), lane(1, 2, true)), weeklyLanes(before))
        // Clamped spans that touch at the day's end but whose raw times do not overlap
        // (23:30-24:30 against a 25:00-26:00 row) are no clash.
        val after = listOf(
            WeeklySpan(0, 23 * 60 + 30, 24 * 60, rawStart = 23 * 60 + 30, rawEnd = 24 * 60 + 30),
            WeeklySpan(0, 24 * 60, 24 * 60, rawStart = 25 * 60, rawEnd = 26 * 60),
        )
        assertEquals(listOf(lane(0, 1, false), lane(0, 1, false)), weeklyLanes(after))
    }

    @Test
    fun blockLinesFitHeightAndFontScale() {
        // 50-minute block (63.dp): code, room and time fit, no name line.
        assertEquals(GridBlockLines(room = true, time = true, nameLines = 0), gridBlockLines(Dp(63f), 1f, hasRoom = true))
        // 60-minute block (77.dp) earns one name line; without a room a 50-minute one does too.
        assertEquals(GridBlockLines(room = true, time = true, nameLines = 1), gridBlockLines(Dp(77f), 1f, hasRoom = true))
        assertEquals(GridBlockLines(room = false, time = true, nameLines = 1), gridBlockLines(Dp(63f), 1f, hasRoom = false))
        // Short blocks drop lines whole instead of slicing them: 40 minutes keeps
        // code+time, the 30.dp minimum keeps the code alone.
        assertEquals(GridBlockLines(room = false, time = true, nameLines = 0), gridBlockLines(Dp(50f), 1f, hasRoom = true))
        assertEquals(GridBlockLines(room = false, time = false, nameLines = 0), gridBlockLines(Dp(30f), 1f, hasRoom = true))
        // Double font scale: the room line no longer fits a 60-minute block and the
        // name does not take its place.
        assertEquals(GridBlockLines(room = false, time = true, nameLines = 0), gridBlockLines(Dp(77f), 2f, hasRoom = true))
        // A corrupt font scale falls back to 1 rather than budgeting NaN lines.
        assertEquals(gridBlockLines(Dp(63f), 1f, hasRoom = true), gridBlockLines(Dp(63f), Float.NaN, hasRoom = true))
    }

    @Test
    fun blockSemanticsCarryDayEndKindAndLiveState() {
        val lab = ClassSlot(0, 540, 590, "PHY", "Physics", ClassKind.LAB, "A1", "", "L1", "", null)
        assertEquals(
            "Mon 5, Physics, lab, 9:00 AM to 9:50 AM, room A1, now, clash",
            gridBlockSemanticsLabel("Mon 5", lab, labFat = false, live = true, clash = true, off = false, h24 = false),
        )
        // Lab FAT changes the kind wording, not the identity: the same slot
        // still reads by name (the code is only the blank-name fallback,
        // as in slotTitle), never "PHY" here and "Physics" above.
        assertEquals(
            "Tue, Physics, lab fat, 09:00 to 09:50, room A1, not held",
            gridBlockSemanticsLabel("Tue", lab, labFat = true, live = false, clash = false, off = true, h24 = true),
        )
    }

    @Test
    fun gridRangeCoversDisplayedBlocksOutsideTemplateHours() {
        val early = slot(day = 5, start = 7 * 60, end = 7 * 60 + 50, code = "EARLY")
        val template = slot(day = 0, start = 9 * 60, end = 17 * 60, code = "DAY")
        // A displayed 7:00 block sets the first hour line even though the template
        // starts at 9:00; it used to render above the grid and be clipped.
        assertEquals(7 * 60 to 8 * 60, weeklyGridRange(listOf(early), listOf(template)))
        assertEquals(9 * 60 to 17 * 60, weeklyGridRange(emptyList(), listOf(template)))
        assertEquals(9 * 60 to 10 * 60, weeklyGridRange(emptyList(), emptyList()))
        val late = slot(day = 0, start = 23 * 60 + 30, end = 23 * 60 + 59, code = "LATE")
        assertEquals(23 * 60 to 24 * 60, weeklyGridRange(listOf(late), emptyList()))
    }

    @Test
    fun examDayWithoutTitleStillNotesExam() {
        // A missing/blank calendar title must not erase the exam note (or leave
        // a blank note row); a real title shows, flagged as an exam note so the
        // header colours it as a warning, not the holiday green.
        assertEquals("Exam" to true, weeklyDayNote(CalendarMark.EXAM, null))
        assertEquals("Exam" to true, weeklyDayNote(CalendarMark.EXAM, "  "))
        assertEquals("CAT-1" to true, weeklyDayNote(CalendarMark.EXAM, "CAT-1"))
        assertEquals("Holiday" to false, weeklyDayNote(CalendarMark.HOLIDAY, "Ignored"))
        assertEquals("No class" to false, weeklyDayNote(CalendarMark.NO_CLASSES, null))
        assertNull(weeklyDayNote(CalendarMark.LAB_FAT, "Lab FAT"))
        assertNull(weeklyDayNote(null, "Exam"))
    }

    @Test
    fun blockOnlyLocationIsInSemanticsLabel() {
        // Room blank, block present: the location is still said, as the agenda
        // badge shows it, instead of the block reading as location-less.
        val blockOnly = ClassSlot(0, 540, 590, "PHY", "Physics", ClassKind.LAB, "", "CB", "L1", "", null)
        assertEquals(
            "Mon 5, Physics, lab, 9:00 AM to 9:50 AM, CB",
            gridBlockSemanticsLabel("Mon 5", blockOnly, labFat = false, live = false, clash = false, off = false, h24 = false),
        )
    }
}
