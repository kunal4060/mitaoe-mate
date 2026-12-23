package mitaoemate.features.attendance

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/**
 * Bridge-switch seam (AttendancePage.kt): demo data only on the
 * explicit demo account, bridge states for everyone else, and the
 * mirror record adapts onto the summary / Absent-OD surface
 * verbatim — unprinted OD stays unknown, never 0.
 */
class AttendancePageTest {
    @Test
    fun demoStandingAndDemoIdentityGetTheDemoBundle() {
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = true, username = "DEMO2026"))
        // Identity named before the standing flips, padded or not,
        // in either slice. DemoBundle is the judgement
        // AttendancePage/AttendanceDetailPage pass as the screens'
        // `demo` flag, so these figures carry the label.
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = false, username = "DEMO2026"))
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = false, username = " demo2026 "))
        assertEquals(
            AttendanceDataSource.DemoBundle,
            attendanceDataSource(demoStanding = false, username = null, localUser = " demo2026 "),
        )
        assertEquals(
            AttendanceDataSource.DemoBundle,
            attendanceDataSource(demoStanding = false, username = "DEMO2026", localUser = "  "),
        )
        assertEquals(
            AttendanceDataSource.DemoBundle,
            attendanceDataSource(demoStanding = false, username = "  ", localUser = "DEMO2026"),
        )
    }

    @Test
    fun realAndSignedOutAccountsGetTheBridgeNeverDemo() {
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = false, username = "student1"))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = false, username = null))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = false, username = ""))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = false, username = "  "))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = false, username = "DEMO2027"))
        // Identity first: a real username is never demo on a stale
        // Demo standing (the canonical AccountIdentity judging) —
        // fictional attendance must not replace a real account's
        // bridge figures, and no demo label rides on them.
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = true, username = "student1"))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = true, username = " student1 "))
        assertEquals(AttendanceDataSource.Bridge, attendanceDataSource(demoStanding = true, username = "DEMO2027"))
        // Guarded multi-identity: a real identity in either slice
        // wins — a real LocalUser beats a stale Demo standing and
        // a DEMO2026 account username, and a real account username
        // beats a DEMO2026 LocalUser, so no demo label rides on a
        // real account's bridge figures or detail history.
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = true, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = true, username = null, localUser = " student1 "),
        )
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = false, username = "DEMO2026", localUser = "student1"),
        )
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = true, username = "student1", localUser = "DEMO2026"),
        )
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = false, username = null, localUser = "DEMO2027"),
        )
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        // Null/blank is transition noise, not a real account: the
        // Demo standing still gets its labelled bundle.
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = true, username = null))
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = true, username = ""))
        assertEquals(AttendanceDataSource.DemoBundle, attendanceDataSource(demoStanding = true, username = "  "))
        assertEquals(
            AttendanceDataSource.DemoBundle,
            attendanceDataSource(demoStanding = true, username = "  ", localUser = null),
        )
        assertEquals(
            AttendanceDataSource.DemoBundle,
            attendanceDataSource(demoStanding = true, username = null, localUser = "  "),
        )
        // Signed out in both slices is Bridge, never demo.
        assertEquals(
            AttendanceDataSource.Bridge,
            attendanceDataSource(demoStanding = false, username = "  ", localUser = null),
        )
    }

    private fun record() = AttendanceRecord(
        semester = null,
        session = null,
        summaryTotal = 40u,
        summaryPresent = 34u,
        summaryAbsent = 4u,
        summaryOd = 2u,
        summaryPercent = 85.0f,
        summaryMatchesCourses = true,
        courses = listOf(
            AttendanceCourseRecord(
                courseCode = "CS101",
                courseName = "Computing",
                courseType = "Theory",
                component = null,
                facultyName = null,
                classesTotal = 20u,
                classesPresent = 17u,
                classesAbsent = 2u,
                // Shape A prints no per-subject OD: unknown, not 0.
                classesOd = null,
                erpPercent = 85.0f,
                computedPercent = 85.0f,
                countsAddUp = true,
                skippable = null,
                classesNeeded = null,
            ),
            AttendanceCourseRecord(
                courseCode = "CS102",
                courseName = "Computing Lab",
                courseType = "Lab",
                component = null,
                facultyName = null,
                classesTotal = 20u,
                classesPresent = 17u,
                classesAbsent = 2u,
                // Shape B printed OD, and a printed 1 is a real count.
                classesOd = 1u,
                erpPercent = null,
                computedPercent = 85.0f,
                countsAddUp = true,
                skippable = null,
                classesNeeded = null,
            ),
        ),
        fetchedAtUnix = 0uL,
    )

    @Test
    fun mirrorAdaptsOntoSummarySurfaceVerbatim() {
        val bridge = record().toBridgeRecord()
        assertEquals(40, bridge.summary.total)
        assertEquals(34, bridge.summary.present)
        assertEquals(4, bridge.summary.absent)
        assertEquals(2, bridge.summary.od)
        assertEquals(85.0, bridge.summary.percent)
        assertEquals(true, bridge.summary.matchesCourses)
        assertEquals(2, bridge.courses[0].absent)
        assertNull(bridge.courses[0].od)
        assertEquals(1, bridge.courses[1].od)
    }

    @Test
    fun absentBridgeOptionalsStayAbsentInTheMirror() {
        val course = record().courses[1]
        assertNull(course.erpPercent)
        assertNull(course.skippable)
        assertNull(course.classesNeeded)
        assertNull(record().semester)
    }
}

class AttendancePlannerLineTest {
    private fun course(skippable: UInt?, needed: UInt?) = AttendanceCourseRecord(
        courseCode = "CS101",
        courseName = "Computing",
        courseType = "Theory",
        component = null,
        facultyName = null,
        classesTotal = 40u,
        classesPresent = 34u,
        classesAbsent = 6u,
        classesOd = null,
        erpPercent = 85.0f,
        computedPercent = 85.0f,
        countsAddUp = true,
        skippable = skippable,
        classesNeeded = needed,
    )

    @Test
    fun unknownRuleMeansNoPlannerLine() {
        // Threshold/OD rule unmeasured: verdicts are null and no
        // skip/attend line is derived from a guessed target.
        assertNull(plannerLine(course(skippable = null, needed = null)))
    }

    @Test
    fun measuredVerdictRendersAsIs() {
        assertEquals("Can skip 2", plannerLine(course(skippable = 2u, needed = 0u)))
        assertEquals("Don't skip", plannerLine(course(skippable = 0u, needed = 0u)))
        assertEquals(
            "Attend 3 in a row to reach the threshold",
            plannerLine(course(skippable = 0u, needed = 3u)),
        )
    }
}
