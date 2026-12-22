package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot

class WidgetScheduleTest {
    private fun slot(start: Int, end: Int, name: String = "Class") =
        ClassSlot(0, start, end, "", name, ClassKind.THEORY, "", "", "", "", null)

    private fun paper(day: Int, start: Int?, end: Int?, name: String = "Paper") =
        WidgetPaper("Exam", name, day, "", "", "", start, end)

    @Test
    fun timetableBoundaryResolvesPastAFinishedClass() {
        // Load picked the 09:00 class; by schedule time (09:55) it is over, so the
        // alarm must target the 10:00 start, not cancel as a past boundary.
        val classes = listOf(slot(540, 590), slot(600, 650))
        assertEquals(302_000, timetableBoundaryInMs(classes, day = 100, today = 100, secondOfDay = 35_700))
    }

    @Test
    fun timetableBoundaryEndsTheClassOnNow() {
        val classes = listOf(slot(540, 590), slot(600, 650))
        // 09:49:30 -> redraw just after the 09:50 end.
        assertEquals(32_000, timetableBoundaryInMs(classes, day = 100, today = 100, secondOfDay = 35_370))
        // Exactly at the 09:00 start the class is on now, so the flip is its
        // 09:50 end; exactly at that end it is over, so the flip is the
        // 10:00 start — neither may resolve to a past/2 s boundary.
        assertEquals(3_002_000, timetableBoundaryInMs(classes, day = 100, today = 100, secondOfDay = 540 * 60))
        assertEquals(602_000, timetableBoundaryInMs(classes, day = 100, today = 100, secondOfDay = 590 * 60))
    }

    @Test
    fun timetableBoundaryRedrawsSoonWhenTheDayIsOver() {
        val classes = listOf(slot(540, 590))
        assertEquals(2_000, timetableBoundaryInMs(classes, day = 100, today = 100, secondOfDay = 36_000))
        assertEquals(2_000, timetableBoundaryInMs(classes, day = 99, today = 100, secondOfDay = 36_000))
        assertEquals(2_000, timetableBoundaryInMs(emptyList(), day = 100, today = 100, secondOfDay = 36_000))
    }

    @Test
    fun timetableBoundaryStartsTheFutureDay() {
        val classes = listOf(slot(600, 650), slot(540, 590))
        // 21:00 today -> tomorrow's first class at 09:00, plus the 2 s buffer.
        assertEquals((720L * 60 + 2) * 1000, timetableBoundaryInMs(classes, day = 101, today = 100, secondOfDay = 75_600))
    }

    @Test
    fun slotLabelFallsBackToCode() {
        assertEquals("CSE1001", slotLabel(ClassSlot(0, 540, 590, " CSE1001 ", " ", ClassKind.THEORY, "", "", "", "", null)))
        assertEquals("Class", slotLabel(slot(540, 590, name = " ")))
    }

    @Test
    fun papersAheadDropsStartedPaperWithoutEnd() {
        // The core drops a no-end paper at its start; the render filter must agree,
        // or it stays "next exam today" all evening.
        val papers = listOf(paper(100, 570, null, "Morning"), paper(100, 840, 960, "Afternoon"))
        assertEquals(listOf("Afternoon"), papersAheadAt(papers, renderDay = 100, renderMinute = 600).map { it.name })
        assertEquals(listOf("Morning", "Afternoon"), papersAheadAt(papers, renderDay = 100, renderMinute = 560).map { it.name })
        // A timed paper drops at its end minute itself, not a minute later.
        val timed = listOf(paper(100, 570, 660, "Timed"))
        assertEquals(listOf("Timed"), papersAheadAt(timed, renderDay = 100, renderMinute = 659).map { it.name })
        assertEquals(emptyList<String>(), papersAheadAt(timed, renderDay = 100, renderMinute = 660).map { it.name })
    }

    @Test
    fun papersAheadSortsUntimedAfterTimedThatDay() {
        val papers = listOf(paper(100, null, null, "Untimed"), paper(100, 840, 960, "Timed"), paper(99, 540, 600, "Past"))
        assertEquals(listOf("Timed", "Untimed"), papersAheadAt(papers, renderDay = 100, renderMinute = 0).map { it.name })
    }

    @Test
    fun examsBoundaryFlipsAtPaperEndThenMidnight() {
        val today = listOf(paper(100, 570, 660))
        // 10:00 -> just after the 11:00 end.
        assertEquals((60L * 60 + 2) * 1000, examsBoundaryInMs(today, today = 100, secondOfDay = 36_000))
        val tomorrow = listOf(paper(101, 570, 660))
        // 21:00 -> midnight, when "tomorrow" becomes "today".
        assertEquals((180L * 60 + 2) * 1000, examsBoundaryInMs(tomorrow, today = 100, secondOfDay = 75_600))
        assertNull(examsBoundaryInMs(emptyList(), today = 100, secondOfDay = 36_000))
        assertNull(examsBoundaryInMs(listOf(paper(99, 570, 660)), today = 100, secondOfDay = 36_000))
    }

    @Test
    fun examsCountdownDoesNotWrapFarFutureDays() {
        assertEquals("today", examsCountdown(0))
        assertEquals("tomorrow", examsCountdown(1))
        assertEquals("in 4 days", examsCountdown(4))
        // Int.MAX_VALUE day minus a real render day, computed in Long.
        assertEquals("in ${Int.MAX_VALUE.toLong() - 20_000} days", examsCountdown(Int.MAX_VALUE.toLong() - 20_000))
    }

    @Test
    fun ellipsizeCapsLongText() {
        assertEquals("CB-225", ellipsize("CB-225", 16))
        assertEquals("A very long ven…", ellipsize("A very long venue name", 16))
    }

    @Test
    fun ellipsizeNeverSplitsASurrogatePairOrExceedsTinyCaps() {
        // The cut lands inside the emoji's surrogate pair; the whole pair goes.
        assertEquals("AB…", ellipsize("AB\uD83D\uDE00CD", 4))
        assertEquals("…", ellipsize("Long", 1))
        assertEquals("", ellipsize("Long", 0))
        // A negative cap (a width-derived cap gone wrong) hides the text
        // instead of throwing or returning it whole.
        assertEquals("", ellipsize("Long", -1))
        assertEquals("", widgetText("Long", -1))
    }

    @Test
    fun papersAheadKeepsPaperWhoseEndIsNotAfterItsStart() {
        // ERP noise: end == start (or before it) must not drop the paper
        // before it begins; it stops being next at its start, like a
        // paper with no end at all.
        val papers = listOf(paper(100, 570, 570, "SameEnd"), paper(100, 840, 800, "EarlyEnd"))
        assertEquals(listOf("SameEnd", "EarlyEnd"), papersAheadAt(papers, renderDay = 100, renderMinute = 560).map { it.name })
        assertEquals(listOf("EarlyEnd"), papersAheadAt(papers, renderDay = 100, renderMinute = 600).map { it.name })
        // The boundary flips at the start, not at the bogus end before it.
        assertEquals(602_000, examsBoundaryInMs(listOf(paper(100, 570, 540)), today = 100, secondOfDay = 33_600))
    }

    @Test
    fun chipCapsReserveChromeAndChipOverhead() {
        // Tall header, 250 dp, seat chip beside the venue: chrome 44 + venue
        // chip overhead 30 + seat reserve leaves 15 venue chars at 12 sp.
        assertEquals(15 to listOf(7), chipCaps(250f, chromeDp = 44f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 12f))
        // Short face with the cookie (chrome 86) at 11.5 sp leaves 10.
        assertEquals(10 to listOf(7), chipCaps(250f, chromeDp = 86f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 11.5f))
        // A long other chip is reserved at the 24 chars it displays at most,
        // not its full length: the venue drops rather than overflowing.
        assertEquals(0 to listOf(24), chipCaps(250f, chromeDp = 44f, venue = "AB1-204", others = listOf("x".repeat(100)), sizeSp = 12f))
    }

    @Test
    fun chipCapsDropChipsInsteadOfClippingAtMinimumWidth() {
        // 110 dp short face, no cookie (chrome 28): venue + seat cannot both
        // fit, so the seat keeps its 7 chars and the venue is dropped — the
        // old 4-char venue floor clipped the seat chip off the edge.
        assertEquals(0 to listOf(7), chipCaps(110f, chromeDp = 28f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 11.5f))
        // 110 dp tall header: time is capped in order, seat and venue hide.
        assertEquals(
            0 to listOf(4, 0),
            chipCaps(110f, chromeDp = 44f, venue = "AB1-204", others = listOf("9:30 AM", "Seat 12"), sizeSp = 12f),
        )
        // Nothing readable fits behind the cookie chrome: no chips at all.
        assertEquals(0 to listOf(0), chipCaps(110f, chromeDp = 86f, venue = "AB1-204", others = listOf("Seat 123456"), sizeSp = 11.5f))
        // Venue alone at minimum width still shows, capped to what fits.
        assertEquals(7 to emptyList<Int>(), chipCaps(110f, chromeDp = 28f, venue = "AB1-204", others = emptyList(), sizeSp = 11.5f))
        // The readable-venue floor is exactly 4 chars: at 170 dp the venue
        // gets 4 beside the seat and stays; at 163 dp it would get 3 and
        // drops instead, leaving the seat whole.
        assertEquals(4 to listOf(7), chipCaps(170f, chromeDp = 44f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 12f))
        assertEquals(0 to listOf(7), chipCaps(163f, chromeDp = 44f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 12f))
    }

    @Test
    fun rowTrailingCharsReserveRoomForTheName() {
        // 250 dp tall row: time column 66 dp leaves 12 room chars at 12 sp,
        // not the fixed 16 that squeezed the name under its reserve.
        assertEquals(12, rowTrailingChars(250f, fixedDp = 66f, maxChars = 16))
        assertEquals(15, rowTrailingChars(250f, fixedDp = 44f, maxChars = 18))
        // At the 110 dp minimum width the trailing text hides instead of
        // squeezing the name out of the row entirely.
        assertEquals(0, rowTrailingChars(110f, fixedDp = 66f, maxChars = 16))
        assertEquals(0, rowTrailingChars(110f, fixedDp = 44f, maxChars = 18))
        // The readable floor is exactly 4 chars: 192 dp leaves 4 and shows
        // them, 191 dp leaves 3 and hides the trailing text.
        assertEquals(4, rowTrailingChars(192f, fixedDp = 66f, maxChars = 16))
        assertEquals(0, rowTrailingChars(191f, fixedDp = 66f, maxChars = 16))
    }

    @Test
    fun widgetTextCapsHugeErpStrings() {
        // maxLines ellipsises on screen only; the RemoteViews parcel carries
        // the full string, so names/advice are capped before they render.
        assertEquals("Data Structures", widgetText("  Data Structures  ", 64))
        val capped = widgetText("x".repeat(10_000), 64)
        assertEquals(64, capped.length)
        assertTrue(capped.endsWith("…"))
        assertEquals(64, slotLabel(slot(540, 590, name = "y".repeat(10_000))).length)
    }

    @Test
    fun boundaryAlarmIsExactBeforeAndroid12WithoutAsking() {
        // The grant check is an Android 12+ platform call; before that exact
        // alarms need no permission and the check must not even run.
        assertTrue(boundaryExact(30) { error("must not be called") })
        assertFalse(boundaryExact(31) { false })
        assertTrue(boundaryExact(35) { true })
    }

    @Test
    fun previewRetryIsHourlyButAFutureStampIsDue() {
        val now = 1_800_000_000_000L
        assertTrue(previewRetryDue(0, now))
        assertTrue(previewRetryDue(-1, now))
        assertFalse(previewRetryDue(now - 30 * 60_000, now))
        // Due at exactly an hour, not a millisecond before it.
        assertFalse(previewRetryDue(now - 60 * 60_000 + 1, now))
        assertTrue(previewRetryDue(now - 60 * 60_000, now))
        assertTrue(previewRetryDue(now - 61 * 60_000, now))
        // Clock set back after the attempt: retry now, not in a day.
        assertTrue(previewRetryDue(now + 86_400_000, now))
    }

    @Test
    fun examsBoundaryFlipsWhenAnUntimedPaperEndsFirst() {
        // The untimed paper sorts after the timed header paper but ends at
        // 10:00, an hour before it: its row drops at 10:00, so the alarm
        // flips then, not at the header paper's 11:00 end.
        val papers = listOf(paper(100, 570, 660, "Timed"), paper(100, null, 600, "Untimed"))
        assertEquals((60L * 60 + 2) * 1000, examsBoundaryInMs(papers, today = 100, secondOfDay = 32_400))
        // A paper ending past midnight still flips at midnight, when its
        // day becomes yesterday and the render filter drops it.
        val late = listOf(paper(100, 1320, 1500, "Late"))
        assertEquals((120L * 60 + 2) * 1000, examsBoundaryInMs(late, today = 100, secondOfDay = 79_200))
    }

    @Test
    fun chipAndRowCapsWidenWithFontScale() {
        // At font scale 2 every character is twice as wide: the venue that
        // fit 15 chars beside the seat at scale 1 fits 4, and the row's
        // trailing text 6 instead of 12 — caps at scale 1 clipped both.
        assertEquals(4 to listOf(7), chipCaps(250f, chromeDp = 44f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 12f, fontScale = 2f))
        assertEquals(6, rowTrailingChars(250f, fixedDp = 66f, maxChars = 16, fontScale = 2f))
        // A non-finite or non-positive scale reads as 1, never NaN maths.
        assertEquals(15 to listOf(7), chipCaps(250f, chromeDp = 44f, venue = "AB1-204", others = listOf("Seat 12"), sizeSp = 12f, fontScale = Float.NaN))
        assertEquals(12, rowTrailingChars(250f, fixedDp = 66f, maxChars = 16, fontScale = 0f))
    }

    @Test
    fun boundaryGateOnlyLetsTheLatestScheduleLand() {
        // A schedule orphaned by its timeout claims an older generation; a
        // newer schedule (or a removal's invalidate) supersedes it.
        val gate = BoundaryGate()
        val first = gate.next()
        assertTrue(gate.isCurrent(first))
        val second = gate.next()
        assertFalse(gate.isCurrent(first))
        assertTrue(gate.isCurrent(second))
        gate.invalidate()
        assertFalse(gate.isCurrent(second))
        // A schedule claimed after the invalidation is current again; the
        // invalidated generation stays superseded.
        val third = gate.next()
        assertTrue(gate.isCurrent(third))
        assertFalse(gate.isCurrent(second))
    }

    @Test
    fun widgetRowsCapACorruptCache() {
        // Thousands of drifted rows must not parcel into one snapshot; the
        // first rows (display order) survive.
        val rows = widgetRows((1..5_000).toList())
        assertEquals(WIDGET_MAX_ROWS, rows.size)
        assertEquals(1, rows.first())
        assertEquals(WIDGET_MAX_ROWS, rows.last())
        assertEquals(listOf(1, 2), widgetRows(listOf(1, 2)))
        // Exactly at the cap nothing is dropped; one past it, one is.
        assertEquals(WIDGET_MAX_ROWS, widgetRows((1..WIDGET_MAX_ROWS).toList()).size)
        assertEquals(WIDGET_MAX_ROWS, widgetRows((1..(WIDGET_MAX_ROWS + 1)).toList()).size)
    }

    @Test
    fun eachWidgetTapHasItsOwnPendingIntentIdentity() {
        // Extras do not distinguish PendingIntents; the data URI must.
        val uris = listOf("timetable", "attendance", "exams").map { widgetOpenUri(it) }
        assertEquals(3, uris.toSet().size)
        assertEquals("mitaoemate://widget/timetable", uris[0])
    }
}
