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
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoDataLabel is unconditional and the
        // caller gates it (and the demo-disabled improvement
        // entry) on this judgement via isDemo, so a padded demo
        // identity gets the fictional bundle, its label and the
        // disabled entry together, never one without the others.
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            ExamsDataSource.DemoBundle,
            examsDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            ExamsDataSource.DemoBundle,
            examsDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
        assertEquals(
            ExamsDataSource.DemoBundle,
            examsDataSource(demoStanding = true, username = " demo2026 ", localUser = "Demo2026"),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = "student1"))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = null))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = ""))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = "DEMO2027"))
        // Identity first: a real username is never demo on a stale
        // Demo standing — the fictional bundle (and its label, and
        // the demo-disabled improvement entry, both gated on the
        // same isDemo verdict) must not replace a real account's
        // bridge schedule.
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = true, username = "student1"))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = true, username = " student1 "))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser.
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = true, username = null, localUser = "DEMO2027"),
        )
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        // Null/blank identity is transition noise: standing decides.
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = true, username = null))
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = true, username = ""))
        assertEquals(ExamsDataSource.DemoBundle, examsDataSource(demoStanding = true, username = "  "))
        assertEquals(ExamsDataSource.Bridge, examsDataSource(demoStanding = false, username = "  "))
        // Both slices unnamed: standing alone decides.
        assertEquals(
            ExamsDataSource.DemoBundle,
            examsDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            ExamsDataSource.Bridge,
            examsDataSource(demoStanding = false, username = null, localUser = "  "),
        )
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
