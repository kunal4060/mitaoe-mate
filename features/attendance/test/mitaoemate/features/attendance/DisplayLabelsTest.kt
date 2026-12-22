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
        // Same legacy names past V, with en-dash separators, and numbered.
        assertEquals("Exam", examDisplayName("CAT-VI"))
        assertEquals("Exam", examDisplayName("CAT–II"))
        assertEquals("Lab exam", examDisplayName("Lab-FAT"))
        assertEquals("Lab exam", examDisplayName("Lab FAT-2"))
        assertEquals("Exam", examDisplayName("FAT-1"))
        assertEquals("Exam", examDisplayName("  FAT  "))
        // Slash separates every legacy name, not just CAT.
        assertEquals("Exam", examDisplayName("CAT/II"))
        assertEquals("Exam", examDisplayName("FAT/1"))
        assertEquals("Lab exam", examDisplayName("Lab/FAT"))
        assertEquals("Lab exam", examDisplayName("Lab FAT/2"))
        // A sentence-ending dot still maps.
        assertEquals("Exam. Next", examDisplayName("CAT-II. Next"))
    }

    @Test
    fun realNamesAndLookalikesPassThrough() {
        assertEquals("MSE", examDisplayName("MSE"))
        assertEquals("Catalogue day", examDisplayName("Catalogue day"))
        // A longer name, not CAT-2 with a stray letter: no "Exam-2A".
        assertEquals("CAT-2A", examDisplayName("CAT-2A"))
        assertEquals("Fatima festival", examDisplayName("Fatima festival"))
        assertEquals("FAT-2A", examDisplayName("FAT-2A"))
        assertEquals("Lab FAT-2A", examDisplayName("Lab FAT-2A"))
        assertEquals("Lab FAT/2A", examDisplayName("Lab FAT/2A"))
        // A dotted longer token is not the exam name plus a suffix:
        // no "Exam.5" / "Exam.II".
        assertEquals("CAT-1.5", examDisplayName("CAT-1.5"))
        assertEquals("FAT-1.5", examDisplayName("FAT-1.5"))
        assertEquals("CAT.II", examDisplayName("CAT.II"))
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
    fun erpPercentKeepsErpPrecision() {
        // ERP prints two decimals (89.23% overall, 22 Dec 2026 check);
        // the badge must show that figure, never a rounded 89%.
        assertEquals("89.23%", course(89.23, 89.23).percentLabel)
        assertEquals("71.05%", course(71.05, 71.05).reportedPercentLabel)
        assertEquals("85.5%", course(85.5, 85.5).percentLabel)
        // Trailing zeros ERP did not print are not invented.
        assertEquals("85%", course(85.0, 85.0).percentLabel)
    }

    @Test
    fun computedPercentNeverTakesTheBadge() {
        // ERP printed a figure that disagrees with the computed one
        // (OD counted as attended): the printed figure wins.
        assertEquals("87.5%", course(85.0, 87.5).percentLabel)
        // ERP printed none: no figure in the badge, even though a
        // computed percent exists for the calculator extras.
        assertEquals("–", course(85.0, null).percentLabel)
        assertEquals("–", course(85.0, null).reportedPercentLabel)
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
