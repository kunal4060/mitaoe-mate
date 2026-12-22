package mitaoemate.features.marks

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

/**
 * Bridge-switch seam (MarksPage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and
 * absent bridge optionals stay absent in the mirror record.
 */
class MarksPageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not.
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = false, username = " demo2026 "))
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = "student1"))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = null))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = ""))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = "DEMO2027"))
    }

    @Test
    fun bridgeProblemIsHonestAndNotRetryable() {
        val problem = marksBridgeProblem()
        assertEquals("Marks aren't wired yet", problem.title)
        assertFalse(problem.retryable)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val component = MarksComponentRecord("Quiz 1", obtained = null, max = null, isDeclared = false)
        assertNull(component.obtained)
        val course = MarksCourseRecord("CS101", null, null, listOf(component), null, 0u, 1u, null)
        assertNull(course.obtainedTotal)
        assertNull(course.percentOfDeclaredMax)
        val record = MarksRecord(null, null, listOf(course), 0uL)
        assertNull(record.semester)
    }
}
