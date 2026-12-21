package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import mitaoemate.core.AttendanceCourse
import mitaoemate.core.ClassKind

private fun course(percent: Double, reported: Double?) = AttendanceCourse(
    "CSE1001.theory", "AP2026", "ETH", "CSE1001", "Course", ClassKind.THEORY, "PC", "Faculty",
    3, 4, 4, 3, 4, 0, percent, reported, true, 0, 0, "", false, null, null, "",
)

class DisplayLabelsTest {
    @Test
    fun legacyExamNamesReadAsExams() {
        assertEquals("Exam", examDisplayName("CAT-II"))
        assertEquals("Exam", examDisplayName("CAT - I"))
        assertEquals("Exam", examDisplayName("FAT"))
        assertEquals("Lab exam", examDisplayName("Lab FAT"))
        assertEquals("Debarred for Exam · Clear for Exam", examDisplayName("Debarred for CAT-II · Clear for FAT"))
    }

    @Test
    fun realNamesAndLookalikesPassThrough() {
        assertEquals("MSE", examDisplayName("MSE"))
        assertEquals("Catalogue day", examDisplayName("Catalogue day"))
        // A longer name, not CAT-2 with a stray letter: no "Exam-2A".
        assertEquals("CAT-2A", examDisplayName("CAT-2A"))
        assertEquals("Fatima festival", examDisplayName("Fatima festival"))
    }

    @Test
    fun nonFinitePercentIsNoFigure() {
        assertEquals("–", course(Double.NaN, Double.NaN).percentLabel)
        assertEquals("–", course(Double.NaN, Double.NaN).reportedPercentLabel)
        assertEquals("–", course(75.0, Double.POSITIVE_INFINITY).reportedPercentLabel)
        assertEquals("75%", course(75.0, 75.0).percentLabel)
        assertEquals("75%", course(75.0, 75.0).reportedPercentLabel)
    }

    @Test
    fun outOfRangePercentClampsToTheBar() {
        // Drifted figures clamp like AttendanceLine's fill and the
        // outlook max, instead of a "104%" badge over a full bar.
        assertEquals("100%", course(104.0, 104.0).percentLabel)
        assertEquals("100%", course(104.0, 104.0).reportedPercentLabel)
        assertEquals("0%", course(-3.0, -3.0).percentLabel)
        assertEquals("0%", course(-3.0, -3.0).reportedPercentLabel)
    }
}
