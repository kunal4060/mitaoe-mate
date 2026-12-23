package mitaoemate.features.marks

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * Marks page seam (MarksPage.kt): demo data only on the explicit
 * demo account, the bridge record for everyone else, absent
 * bridge optionals stay absent in the mirror record, and the demo
 * bundle is the clean bridge shape. Guarded multi-identity: any
 * real identity (account username or the shell's LocalUser) wins,
 * standing only when nobody is named; the same judgement gates
 * the demo label through MarksScreen's `isDemo` flag.
 */
class MarksPageTest {
    @Test
    fun demoIdentityGetsTheDemoBundleIdentityFirst() {
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoDataLabel is unconditional and the
        // caller gates it on this judgement (isDemo), so a padded
        // demo identity gets the fictional bundle and its label
        // together, never one without the other.
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            MarksDataSource.DemoBundle,
            marksDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            MarksDataSource.DemoBundle,
            marksDataSource(demoStanding = false, username = "  ", localUser = "DEMO2026"),
        )
        assertEquals(
            MarksDataSource.DemoBundle,
            marksDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
        // Nobody named: standing alone decides (null/blank is
        // transition noise, not a real account).
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = true, username = null))
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = true, username = ""))
        assertEquals(MarksDataSource.DemoBundle, marksDataSource(demoStanding = true, username = "   "))
        assertEquals(
            MarksDataSource.DemoBundle,
            marksDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            MarksDataSource.DemoBundle,
            marksDataSource(demoStanding = true, username = null, localUser = "   "),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = "student1"))
        // A named real username beats a stale Demo standing: the
        // fictional bundle must never reach a real account.
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = true, username = "student1"))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = true, username = " student1 "))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser.
        assertEquals(
            MarksDataSource.Bridge,
            marksDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            MarksDataSource.Bridge,
            marksDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            MarksDataSource.Bridge,
            marksDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            MarksDataSource.Bridge,
            marksDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = null))
        assertEquals(MarksDataSource.Bridge, marksDataSource(demoStanding = false, username = ""))
        assertEquals(
            MarksDataSource.Bridge,
            marksDataSource(demoStanding = false, username = null, localUser = "  "),
        )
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
