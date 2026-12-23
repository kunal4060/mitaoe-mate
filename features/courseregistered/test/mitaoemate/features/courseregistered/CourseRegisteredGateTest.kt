package mitaoemate.features.courseregistered

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class CourseRegisteredGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            CourseRegisteredDataSource.DemoBundle,
            courseRegisteredDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            CourseRegisteredDataSource.DemoBundle,
            courseRegisteredDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            CourseRegisteredDataSource.DemoBundle,
            courseRegisteredDataSource(
                demoStanding = false,
                username = null,
                localUser = "DEMO2026",
            ),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional courses are never shown to a real student.
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(
                demoStanding = true,
                username = "DEMO2026",
                localUser = "2026CS101",
            ),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun demoBundleIsInBridgeRecordShapeWithDerivedCounts() {
        // Same shape the bridge record carries; fetchedAtUnix 0 (never
        // fetched), and the total credits and audit/honor/backlog
        // counts the bridge would derive from the demo courses.
        assertEquals(0uL, demoCourseRegistered.fetchedAtUnix)
        assertTrue(demoCourseRegistered.courses.isNotEmpty())
        assertEquals(
            demoCourseRegistered.courses.count { it.isAudit }.toUInt(),
            demoCourseRegistered.auditCount,
        )
        assertEquals(
            demoCourseRegistered.courses.count { it.isHonor }.toUInt(),
            demoCourseRegistered.honorCount,
        )
        assertEquals(
            demoCourseRegistered.courses.count { it.isBacklog }.toUInt(),
            demoCourseRegistered.backlogCount,
        )
        assertEquals(
            demoCourseRegistered.courses.sumOf { (it.credits ?: 0f).toDouble() }.toFloat(),
            demoCourseRegistered.totalCredits,
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            CourseRegisteredDataSource.Bridge,
            courseRegisteredDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            CourseRegisteredDataSource.DemoBundle,
            courseRegisteredDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            CourseRegisteredDataSource.DemoBundle,
            courseRegisteredDataSource(
                demoStanding = true,
                username = "DEMO2026",
                localUser = "demo2026",
            ),
        )
    }

    @Test
    fun flagsAndZeroCountsAreNotPresentedAsVerifiedAbsence() {
        // Chips only for flags the record sets.
        val plain = demoCourseRegistered.courses.first()
        assertEquals(emptyList(), courseRegisteredFlags(plain))
        assertEquals(
            listOf("Audit"),
            courseRegisteredFlags(plain.copy(isAudit = true)),
        )
        assertEquals(
            listOf("Honor", "Backlog"),
            courseRegisteredFlags(plain.copy(isHonor = true, isBacklog = true)),
        )
        // Zero counts and a withheld slip say nothing in the summary;
        // non-zero counts and an offered slip are stated in words.
        val quiet = courseRegisteredSummary(
            demoCourseRegistered.copy(
                registrationSlipAvailable = false,
                auditCount = 0u,
                honorCount = 0u,
                backlogCount = 0u,
            ),
        )
        assertFalse(quiet.contains("audit"))
        assertFalse(quiet.contains("honor"))
        assertFalse(quiet.contains("backlog"))
        assertFalse(quiet.contains("slip", ignoreCase = true))
        val stated = courseRegisteredSummary(demoCourseRegistered)
        assertTrue(stated.contains("1 audit"))
        assertTrue(stated.contains("1 honor"))
        assertFalse(stated.contains("backlog"))
        assertTrue(stated.contains("Registration slip offered by ERP"))
    }
}
