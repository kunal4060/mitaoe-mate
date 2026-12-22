package mitaoemate.features.exams

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (ExamsPage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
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
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = examsBridgeProblem()
        assertEquals("Exams aren't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val exam = ExamRecord("2027-01-10", "09:00", null, null, "CS101", null, null, "Regular", false)
        assertNull(exam.courseName)
        assertNull(exam.startMin)
        val record = ExamsRecord(null, listOf(exam), 1u, 0u, 0uL)
        assertEquals(1u, record.regularCount)
    }
}
