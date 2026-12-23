package mitaoemate.features.assignments

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ErpAssignments

class AssignmentsGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            AssignmentsDataSource.DemoBundle,
            assignmentsDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            AssignmentsDataSource.DemoBundle,
            assignmentsDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            AssignmentsDataSource.DemoBundle,
            assignmentsDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional count is never shown to a real student.
        assertEquals(
            AssignmentsDataSource.Bridge,
            assignmentsDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            AssignmentsDataSource.Bridge,
            assignmentsDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            AssignmentsDataSource.Bridge,
            assignmentsDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            AssignmentsDataSource.Bridge,
            assignmentsDataSource(demoStanding = false, username = "2026CS101"),
        )
        assertEquals(
            AssignmentsDataSource.Bridge,
            assignmentsDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
    }

    @Test
    fun demoBundleIsCountOnlyInBridgeRecordShape() {
        // Same shape the bridge record carries; fetchedAtUnix 0
        // (never fetched), and a count with no invented detail.
        assertEquals(0uL, demoAssignments.fetchedAtUnix)
        assertEquals(3u, demoAssignments.count)
    }

    @Test
    fun printedZeroIsDataAndUnknownIsNeverZeroed() {
        // The real dashboard prints `Assignments 0`: that is a
        // count, not an empty/unknown state.
        assertEquals("0 assignments", assignmentsHeadline(0u))
        assertEquals(
            "Count as printed on your ERP dashboard",
            assignmentsSupporting(0u, isDemo = false),
        )
        // Absent/blank/conflicting count is unknown, stated as
        // such — never rendered as 0.
        assertEquals("Assignments", assignmentsHeadline(null))
        assertTrue(assignmentsSupporting(null, isDemo = false).contains("didn't print"))
        assertFalse(assignmentsHeadline(null).contains("0"))
    }

    @Test
    fun countMeaningIsNeverLabelledPendingDueOrTotal() {
        // The dashboard label is plain `Assignments`; pending vs
        // total semantics are unverified, so no copy may claim
        // either — for any count, demo or real.
        for (count in listOf(null, 0u, 1u, 3u, 42u)) {
            for (isDemo in listOf(false, true)) {
                val copy = listOf(
                    assignmentsHeadline(count),
                    assignmentsSupporting(count, isDemo),
                    assignmentsNote(isDemo),
                ).joinToString(" ").lowercase()
                assertFalse(copy.contains("pending"), "$count/$isDemo: $copy")
                // "due dates" in the note names the unverified
                // detail; what is banned is labelling the count
                // itself due.
                assertFalse(copy.contains("due assignment"), "$count/$isDemo: $copy")
                assertFalse(copy.contains("assignments due"), "$count/$isDemo: $copy")
                assertFalse(copy.contains("total"), "$count/$isDemo: $copy")
            }
        }
        assertEquals("1 assignment", assignmentsHeadline(1u))
        assertEquals("42 assignments", assignmentsHeadline(42u))
    }

    @Test
    fun bridgeRecordCopiesCountVerbatim() {
        // 1:1 adapter (AssignmentsPage.kt): a printed 0 stays 0
        // (data, rendered as a count), an absent count stays null
        // (unknown, never zeroed), and fetchedAtUnix rides along.
        val zero = ErpAssignments(count = 0u, fetchedAtUnix = 42uL).toAssignmentsRecord()
        assertEquals(0u, zero.count)
        assertEquals(42uL, zero.fetchedAtUnix)
        assertEquals("0 assignments", assignmentsHeadline(zero.count))

        val unknown = ErpAssignments(count = null, fetchedAtUnix = 42uL).toAssignmentsRecord()
        assertNull(unknown.count)
        assertEquals(42uL, unknown.fetchedAtUnix)
        assertEquals("Assignments", assignmentsHeadline(unknown.count))

        val seven = ErpAssignments(count = 7u, fetchedAtUnix = 1uL).toAssignmentsRecord()
        assertEquals(7u, seven.count)
        assertEquals(1uL, seven.fetchedAtUnix)
    }

    @Test
    fun demoCopyNeverClaimsErpPrintedIt() {
        assertTrue(assignmentsSupporting(3u, isDemo = true).contains("Fictional"))
        assertTrue(assignmentsNote(isDemo = true).contains("Demo"))
        assertTrue(assignmentsNote(isDemo = false).contains("isn't verified"))
    }
}
