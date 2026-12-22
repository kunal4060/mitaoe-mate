package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * Bridge data source (ExamsPage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, absent
 * bridge optionals stay absent in the mirror record, and the demo
 * bundle is the clean bridge shape.
 */
class ExamsPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = "student1"))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = null))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = ""))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val exam = ExamRecord("2027-01-10", "09:00", null, null, "CS101", null, null, "Regular", false)
        assertNull(exam.courseName)
        assertNull(exam.startMin)
        val record = ExamsRecord(null, listOf(exam), 1u, 0u, 0uL)
        assertEquals(1u, record.regularCount)
    }

    @Test
    fun demoBundleIsTheCleanBridgeShape() {
        assertEquals(4, demoExams.exams.size)
        assertEquals(demoExams.exams.size.toUInt(), demoExams.regularCount)
        assertEquals(0u, demoExams.backlogCount)
        assertEquals(0uL, demoExams.fetchedAtUnix)
        assertEquals("2027-01-05", demoExams.exams.first().date)
        assertEquals("Regular", demoExams.exams.first().registrationKind)
    }
}
