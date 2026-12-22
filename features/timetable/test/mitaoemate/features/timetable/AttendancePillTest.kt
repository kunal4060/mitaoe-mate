package mitaoemate.features.timetable

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind
import mitaoemate.core.ClassSlot

private fun course(
    total: Int,
    sessionsHeld: Int = total,
    safe: Boolean = true,
    canSkip: Int = 0,
    mustAttend: Int = 0,
    percent: Double = 0.0,
    reportedPercent: Double? = null,
    advice: String = "",
    debarred: Boolean = false,
    attended: Int = 0,
    sessionsAttended: Int = 0,
    faculty: String = "Faculty",
    code: String = "CSE1001",
) = AttendanceCourse(
    "$code.theory", "AP2026", "ETH", code, "Course", ClassKind.THEORY, "PC", faculty,
    attended, total, total, sessionsAttended, sessionsHeld, 0, percent, reportedPercent, safe, canSkip, mustAttend, advice, debarred, null, null, "",
)

class AttendancePillTest {
    @Test
    fun noClassesYetNeverReadsDontSkip() {
        // The producer reads none-held as safe with canSkip 0; the pill must
        // not turn that into the on-the-line "don't skip".
        val none = course(total = 0)
        assertTrue(noClassesYet(none))
        assertEquals("no classes yet", skipHint(none))
    }

    @Test
    fun corruptCountedZeroNeverReadsDontSkip() {
        // Positive total but no counted session (corrupt cache): same reading.
        val corrupt = course(total = 4, sessionsHeld = 0)
        assertTrue(noClassesYet(corrupt))
        assertEquals("no classes yet", skipHint(corrupt))
    }

    @Test
    fun watchExcludesNoClassesYet() {
        // AttendanceWatch: a corrupt counted-zero course (total > 0, nothing
        // counted) must not enter the watch list as "0% · don't skip", nor
        // become the "lowest" course; counted courses stay, lowest first.
        val corrupt = course(total = 4, sessionsHeld = 0)
        val none = course(total = 0)
        val low = course(total = 10, percent = 60.0)
        val high = course(total = 10, percent = 90.0)
        assertEquals(listOf(low, high), countedCourses(listOf(high, corrupt, none, low)))
        assertTrue(countedCourses(listOf(corrupt, none)).isEmpty())
    }

    @Test
    fun sheetBigPercentNeverZeroForNoClassesYet() {
        // ClassSheet's big ring number: "–", never the placeholder 0.
        assertEquals("–", bigPercentText(course(total = 0)))
        assertEquals("–", bigPercentText(course(total = 4, sessionsHeld = 0)))
        // A computed figure floors, never rounds across the 75% line:
        // 74.6% reads "74" / "74% est.", not "75" beside a "need N" hint.
        assertEquals("74", bigPercentText(course(total = 4, percent = 74.6)))
        assertEquals("74% est.", percentLabel(course(total = 4, percent = 74.6)))
    }

    @Test
    fun sheetAttendedLineHiddenForNoClassesYet() {
        // ClassSheet's count line: hidden under "No classes yet" / "–", both
        // early-semester (total 0) and corrupt (total > 0, nothing counted);
        // a genuine 0 of counted classes still shows.
        assertNull(attendedLineText(course(total = 0)))
        assertNull(attendedLineText(course(total = 4, sessionsHeld = 0)))
        assertEquals("0 of 4 attended", attendedLineText(course(total = 4)))
    }

    @Test
    fun sheetTitleNeverAdviceForNoClassesYet() {
        // ClassSheet's box title: advice is computed from total alone, so a
        // corrupt total > 0 with nothing counted must not title the "–" ring
        // "Don't skip" / "Attend N" with skip advice on (nor plain
        // "Attendance" off); counted courses keep both readings.
        assertEquals("No classes yet", attendanceBoxTitle(course(total = 4, sessionsHeld = 0, advice = "Don't skip"), skips = true))
        assertEquals("No classes yet", attendanceBoxTitle(course(total = 4, sessionsHeld = 0, safe = false, advice = "Attend 2"), skips = true))
        assertEquals("No classes yet", attendanceBoxTitle(course(total = 4, sessionsHeld = 0, advice = "Don't skip"), skips = false))
        assertEquals("No classes yet", attendanceBoxTitle(course(total = 0, advice = "No classes yet"), skips = true))
        assertEquals("Don't skip", attendanceBoxTitle(course(total = 4, advice = "Don't skip"), skips = true))
        assertEquals("Attendance", attendanceBoxTitle(course(total = 4, advice = "Don't skip"), skips = false))
    }

    @Test
    fun debarredNeverReadsSkip() {
        // A debarred course can still be "safe" with skips in hand: the pill,
        // the watch list and the sheet title must say debarred, never "skip N"
        // / "Can skip N", and it is watched even with no counted class yet.
        val safeDebarred = course(total = 40, percent = 90.0, canSkip = 8, advice = "Can skip 8", debarred = true)
        assertEquals("debarred", skipHint(safeDebarred))
        assertEquals("Debarred", attendanceBoxTitle(safeDebarred, skips = true))
        assertEquals("Debarred", attendanceBoxTitle(safeDebarred, skips = false))
        val noneDebarred = course(total = 0, debarred = true)
        assertEquals("debarred", skipHint(noneDebarred))
        assertEquals("Debarred", attendanceBoxTitle(noneDebarred, skips = true))
        val low = course(total = 10, percent = 60.0, safe = false, mustAttend = 2)
        assertEquals(listOf(safeDebarred, low), watchCourses(listOf(low, safeDebarred), skips = false))
        assertEquals(listOf(noneDebarred), watchCourses(listOf(noneDebarred), skips = true))
    }

    @Test
    fun nonFinitePercentHasNoFigure() {
        // Drifted core data: roundToInt throws on NaN/Infinity, so the pill,
        // watch and sheet read "–" and the ring stays empty; the course is
        // watched rather than hidden behind "all at or above 75%".
        val nan = course(total = 10, percent = Double.NaN, canSkip = 2)
        val inf = course(total = 10, percent = Double.POSITIVE_INFINITY, canSkip = 2)
        assertNull(percentDigits(nan))
        assertNull(percentDigits(inf))
        assertEquals("–", bigPercentText(nan))
        assertEquals(0f, progressFraction(nan))
        assertEquals(1f, progressFraction(course(total = 10, percent = 150.0)))
        assertEquals(0f, progressFraction(course(total = 10, percent = -5.0)))
        assertEquals(listOf(nan), watchCourses(listOf(nan), skips = true))
    }

    @Test
    fun ringIsEmptyForNoClassesYet() {
        // The "–" must not sit inside a partial arc drawn from a corrupt
        // nonzero percent (pill, sheet box and watch share progressFraction);
        // a counted course keeps its fill.
        assertEquals(0f, progressFraction(course(total = 0, percent = 75.0)))
        assertEquals(0f, progressFraction(course(total = 4, sessionsHeld = 0, percent = 75.0)))
        assertEquals(0f, progressFraction(course(total = 4, sessionsHeld = 0, percent = 75.0, debarred = true)))
        assertEquals(0.75f, progressFraction(course(total = 4, percent = 75.0)))
    }

    @Test
    fun sheetAttendedLineReadsSessions() {
        // Raw attended/total counts unposted classes (and double lab periods):
        // 8 of 12 under a 100% ring would contradict it. Sessions are the pair
        // the percentage is over.
        val lab = course(total = 12, attended = 8, sessionsHeld = 4, sessionsAttended = 4, percent = 100.0)
        assertEquals("4 of 4 attended", attendedLineText(lab))
        // Drifted session counts never print raw: no "12 of 4" / "-1 of 4".
        assertEquals("4 of 4 attended", attendedLineText(course(total = 4, sessionsHeld = 4, sessionsAttended = 12)))
        assertEquals("0 of 4 attended", attendedLineText(course(total = 4, sessionsHeld = 4, sessionsAttended = -1)))
    }

    @Test
    fun forSlotPicksFacultyAmongDuplicates() {
        // Duplicate code+kind rows are kept apart by course id, which a slot
        // does not carry: the faculty match wins over list order, and the
        // slot's raw code still matches trimmed/case-insensitively.
        val first = course(total = 10, faculty = "First Teacher")
        val second = course(total = 10, faculty = "Second Teacher")
        val slot = ClassSlot(0, 540, 590, " cse1001 ", "Course", ClassKind.THEORY, "", "", "A1", "second teacher", null)
        assertEquals(second, listOf(first, second).forSlot(slot))
        val noFaculty = ClassSlot(0, 540, 590, "CSE1001", "Course", ClassKind.THEORY, "", "", "A1", "", null)
        assertEquals(first, listOf(first, second).forSlot(noFaculty))
    }

    @Test
    fun sheetWeekdayAndCreditsDrift() {
        assertEquals("Monday", weekdayName(0))
        assertEquals("Sunday", weekdayName(6))
        assertEquals("Day 8", weekdayName(7))
        assertEquals("Unknown day", weekdayName(-1))
        assertEquals("4 credits", creditsText(4.0))
        assertEquals("1 credit", creditsText(1.0))
        assertEquals("1.5 credits", creditsText(1.5))
        assertEquals("0.3 credits", creditsText(0.1 + 0.2))
        assertNull(creditsText(null))
        assertNull(creditsText(0.0))
        assertNull(creditsText(Double.NaN))
        assertNull(creditsText(Double.POSITIVE_INFINITY))
        assertNull(creditsText(1e21))
        // Positive but rounds to zero at three decimals: never "0 credits".
        assertNull(creditsText(0.0004))
    }

    @Test
    fun driftedCountsAndPercentNeverPrintRaw() {
        // Out-of-range percent clamps with the ring; negative skip/need counts
        // read as "don't skip", and a negative canSkip is still watched.
        assertEquals("100", percentDigits(course(total = 10, percent = 140.0)))
        assertEquals("0", percentDigits(course(total = 10, percent = -5.0)))
        assertEquals("don't skip", skipHint(course(total = 10, canSkip = -1)))
        assertEquals("don't skip", skipHint(course(total = 10, safe = false, mustAttend = 0)))
        val negative = course(total = 10, percent = 80.0, canSkip = -1)
        assertEquals(listOf(negative), watchCourses(listOf(negative), skips = true))
    }

    @Test
    fun erpPercentKeepsVerbatimPrecision() {
        // ERP's printed figure wins over the computed one and keeps ERP's
        // precision: 89.23% never rounds to 89%, trailing zeros ERP did not
        // print are not invented, and the sheet ring reads the same digits.
        val erp = course(total = 40, percent = 85.0, reportedPercent = 89.23)
        assertEquals("89.23", percentDigits(erp))
        assertEquals("89.23%", percentLabel(erp))
        assertEquals("89.23", bigPercentText(erp))
        assertFalse(isComputedPercent(erp))
        assertNull(estimatedPercentText(erp))
        assertEquals("71.05%", percentLabel(course(total = 40, percent = 71.05, reportedPercent = 71.05)))
        assertEquals("85.5%", percentLabel(course(total = 40, percent = 85.5, reportedPercent = 85.5)))
        assertEquals("85%", percentLabel(course(total = 40, percent = 85.0, reportedPercent = 85.0)))
        // Drifted ERP figures clamp with the ring, like the computed ones.
        assertEquals("100%", percentLabel(course(total = 40, percent = 104.0, reportedPercent = 104.0)))
        assertEquals("0%", percentLabel(course(total = 40, percent = -3.0, reportedPercent = -3.0)))
        // A drifted computed percent does not hide ERP's printed figure,
        // in the label or the ring fill.
        val driftedComputed = course(total = 40, percent = Double.NaN, reportedPercent = 75.0)
        assertEquals("75%", percentLabel(driftedComputed))
        assertEquals(0.75f, progressFraction(driftedComputed))
    }

    @Test
    fun computedPercentIsLabelledEstimated() {
        // ERP printed none: the computed whole percent shows only as a
        // labelled estimate — pill/watch "85% est.", sheet "Estimated".
        val computed = course(total = 40, percent = 85.4)
        assertEquals("85", percentDigits(computed))
        assertEquals("85% est.", percentLabel(computed))
        assertTrue(isComputedPercent(computed))
        assertEquals("Estimated", estimatedPercentText(computed))
        // A non-finite reported figure is absent, not "NaN%": the computed
        // figure fills in, still labelled.
        assertEquals("85% est.", percentLabel(course(total = 40, percent = 85.0, reportedPercent = Double.NaN)))
    }

    @Test
    fun absentPercentIsDash() {
        // Neither ERP-printed nor computed: "–", empty ring, no estimate
        // label — and no counted class dashes even beside a printed figure
        // (the corrupt-cache reading the pill has always taken).
        val absent = course(total = 40, percent = Double.NaN)
        assertNull(percentDigits(absent))
        assertEquals("–", percentLabel(absent))
        assertEquals("–", bigPercentText(absent))
        assertFalse(isComputedPercent(absent))
        assertNull(estimatedPercentText(absent))
        assertEquals(0f, progressFraction(absent))
        assertEquals("–", percentLabel(course(total = 40, percent = Double.POSITIVE_INFINITY, reportedPercent = Double.POSITIVE_INFINITY)))
        assertEquals("–", percentLabel(course(total = 0, percent = 89.23, reportedPercent = 89.23)))
        assertEquals("–", percentLabel(course(total = 40, sessionsHeld = 0, percent = 89.23, reportedPercent = 89.23)))
    }

    @Test
    fun watchReadsTheDisplayedFigure() {
        // Ordering and the figure-less watch follow the displayed figure
        // (ERP print first), not the raw computed percent: a safe course
        // whose computed percent drifted to NaN beside ERP's 90% is not
        // watched, a counted course with no figure at all still is, and
        // "lowest" is by ERP's 60% even when its computed figure is 90.
        val erpLow = course(total = 40, percent = 90.0, reportedPercent = 60.0, code = "AAA1001")
        val computedMid = course(total = 40, percent = 70.0, code = "BBB1001")
        assertEquals(listOf(erpLow, computedMid), countedCourses(listOf(computedMid, erpLow)))
        val safeErp = course(total = 40, percent = Double.NaN, reportedPercent = 90.0, canSkip = 2)
        assertTrue(watchCourses(listOf(safeErp), skips = false).isEmpty())
        val figureless = course(total = 40, percent = Double.NaN, canSkip = 2)
        assertEquals(listOf(figureless), watchCourses(listOf(figureless), skips = false))
    }

    @Test
    fun countedCoursesKeepTheirHints() {
        assertFalse(noClassesYet(course(total = 4)))
        assertEquals("don't skip", skipHint(course(total = 4, canSkip = 0)))
        assertEquals("skip 2", skipHint(course(total = 10, canSkip = 2)))
        assertEquals("need 3", skipHint(course(total = 10, safe = false, mustAttend = 3)))
    }
}
