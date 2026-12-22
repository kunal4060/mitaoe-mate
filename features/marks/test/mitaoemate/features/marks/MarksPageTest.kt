package mitaoemate.features.marks

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * Marks page seam (MarksPage.kt): demo data only on the explicit
 * demo account, the bridge record for everyone else, absent
 * bridge optionals stay absent in the mirror record, and the demo
 * bundle is the clean bridge shape.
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
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val component = MarksComponentRecord("Quiz 1", obtained = null, max = null, isDeclared = false)
        assertNull(component.obtained)
        val course = MarksCourseRecord("CS101", null, null, listOf(component), null, 0u, 1u, null)
        assertNull(course.obtainedTotal)
        assertNull(course.percentOfDeclaredMax)
        val record = MarksRecord(null, null, listOf(course), 0uL)
        assertNull(record.semester)
    }

    @Test
    fun demoBundleIsCleanBridgeShape() {
        // Same fictional courses as the Rust demo bundle's
        // internal_marks payload, totals/percents as the bridge
        // resolves them; fetchedAtUnix 0 (never fetched).
        assertEquals("Semester 3", demoMarks.semester)
        assertEquals(0uL, demoMarks.fetchedAtUnix)
        assertEquals(4, demoMarks.courses.size)
        val first = demoMarks.courses.first()
        assertEquals("23CS301", first.courseCode)
        assertEquals(32f, first.obtainedTotal)
        assertEquals(80f, first.percentOfDeclaredMax)
        assertEquals(2u, first.declaredCount)
    }
}
