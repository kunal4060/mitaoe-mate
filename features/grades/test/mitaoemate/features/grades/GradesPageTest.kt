package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (GradesPage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
 */
class GradesPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(GradesDataSource.DemoBundle, gradesDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(GradesDataSource.DemoBundle, gradesDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(GradesDataSource.DemoBundle, gradesDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(GradesDataSource.Bridge, gradesDataSource(demoStanding = false, username = "student1"))
        assertEquals(GradesDataSource.Bridge, gradesDataSource(demoStanding = false, username = null))
        assertEquals(GradesDataSource.Bridge, gradesDataSource(demoStanding = false, username = ""))
        assertEquals(GradesDataSource.Bridge, gradesDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = gradesBridgeProblem()
        assertEquals("Grades aren't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val summary = GradesSummaryRecord(null, null, null, null, null, null, null, null, null)
        assertNull(summary.sgpa)
        assertNull(summary.earnedCredits)
        val record = GradesRecord(null, null, emptyList(), listOf(summary), null, null, false, null, false, 0uL)
        assertEquals(false, record.isPublished)
        assertNull(record.totalCredits)
    }
}
