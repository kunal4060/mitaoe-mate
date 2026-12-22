package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ErpResultSummary
import mitaoemate.core.ErpResults

/**
 * Bridge seam (GradesPage.kt): demo data only on the explicit
 * demo account, bridge record for everyone else, absent bridge
 * optionals stay absent in the mirror record, and the demo
 * bundle mirrors the Rust `results` payload. No planner figure
 * exists in the record to test — results are display-only.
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
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val summary = GradesSummaryRecord(null, null, null, null, null, null, null, null, null)
        assertNull(summary.sgpa)
        assertNull(summary.earnedCredits)
        val record = GradesRecord(null, null, emptyList(), listOf(summary), null, null, false, null, false, 0uL)
        assertEquals(false, record.isPublished)
        assertNull(record.totalCredits)
    }

    @Test
    fun ffiRecordCopiesFieldForField() {
        val ffi = ErpResults(
            semester = "Semester 3",
            session = "2026-27",
            courses = emptyList(),
            summaries = listOf(
                ErpResultSummary(
                    session = "2025-26",
                    section = null,
                    registeredCourses = 6u,
                    failedCourses = 0u,
                    registeredCredits = 22f,
                    earnedCredits = 22f,
                    sgpa = 8.71f,
                    cgpa = 8.56f,
                    resultDate = null,
                ),
            ),
            sgpa = 8.71f,
            cgpa = 8.56f,
            isPublished = true,
            totalCredits = 22f,
            schemaVerified = true,
            fetchedAtUnix = 42uL,
        )
        val record = ffi.toGradesRecord()
        assertEquals(8.56f, record.cgpa)
        assertEquals(1, record.summaries.size)
        assertEquals(8.71f, record.summaries[0].sgpa)
        assertNull(record.summaries[0].resultDate)
        assertTrue(record.isPublished)
        assertEquals(42uL, record.fetchedAtUnix)
    }

    @Test
    fun demoBundleMirrorsRustResultsPayload() {
        // Same fictional summaries as assets/demo.json `results`.
        assertEquals(2, demoGrades.summaries.size)
        assertEquals(8.42f, demoGrades.summaries[0].sgpa)
        assertEquals(8.56f, demoGrades.cgpa)
        assertEquals(44f, demoGrades.totalCredits)
        assertTrue(demoGrades.courses.isEmpty())
        assertEquals(0uL, demoGrades.fetchedAtUnix)
    }
}
