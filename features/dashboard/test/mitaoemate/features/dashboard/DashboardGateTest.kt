package mitaoemate.features.dashboard

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Dashboard bridge switch (DashboardPage.kt): demo data only on the
 * explicit demo account, the bridge record for everyone else, and
 * absent bridge figures stay absent in the mirror record — an
 * unprinted percent/count is null, never 0 and never computed.
 */
class DashboardGateTest {
    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        // Demo standing, and the DEMO2026 identity named before its
        // standing flips (trimmed, any case).
        assertEquals(
            DashboardDataSource.DemoBundle,
            dashboardDataSource(demoStanding = true, username = null),
        )
        assertEquals(
            DashboardDataSource.DemoBundle,
            dashboardDataSource(demoStanding = false, username = " demo2026 "),
        )
        assertEquals(
            DashboardDataSource.DemoBundle,
            dashboardDataSource(demoStanding = false, username = null, localUser = "DEMO2026"),
        )
        // A real identity anywhere wins over a stale Demo standing:
        // the fictional dashboard is never shown to a real student.
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = true, username = "2026CS101"),
        )
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = true, username = "DEMO2026", localUser = "2026CS101"),
        )
        // Signed out / real account: bridge, never demo data.
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = false, username = null),
        )
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = false, username = "2026CS101"),
        )
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = false, username = "  ", localUser = ""),
        )
        assertEquals(
            DashboardDataSource.Bridge,
            dashboardDataSource(demoStanding = false, username = null, localUser = null),
        )
    }

    @Test
    fun demoIdentityIsTrimmedAndCaseInsensitiveInEitherSlice() {
        assertEquals(
            DashboardDataSource.DemoBundle,
            dashboardDataSource(demoStanding = false, username = "\tDeMo2026\n"),
        )
        assertEquals(
            DashboardDataSource.DemoBundle,
            dashboardDataSource(demoStanding = true, username = "DEMO2026", localUser = "demo2026"),
        )
    }

    @Test
    fun absentFiguresStayAbsentInTheMirror() {
        val empty = DashboardRecord(
            institute = emptyList(),
            attendanceOverallPercent = null,
            assignmentsCount = null,
            announcements = emptyList(),
            notifications = emptyList(),
            todayTimetable = emptyList(),
            classTimetable = emptyList(),
            attendanceBySubject = emptyList(),
            examTimetable = emptyList(),
            placement = emptyList(),
            holidays = emptyList(),
            notices = emptyList(),
            isEmpty = true,
            fetchedAtUnix = 1uL,
        )
        assertNull(empty.attendanceOverallPercent)
        assertNull(empty.assignmentsCount)
        assertFalse(empty.hasContent())
        // A present count of zero is a printed figure, distinct
        // from absent: it is content and renders its card.
        val zeroCount = empty.copy(assignmentsCount = 0u, isEmpty = false)
        assertEquals(0u, zeroCount.assignmentsCount)
        assertTrue(zeroCount.hasContent())
    }

    @Test
    fun percentLabelKeepsErpPrecisionAndRejectsDrift() {
        assertEquals("86.5%", dashboardPercentLabel(86.5f))
        assertEquals("85%", dashboardPercentLabel(85f))
        assertEquals("89.23%", dashboardPercentLabel(89.23f))
        assertEquals("0%", dashboardPercentLabel(0f))
        assertEquals("100%", dashboardPercentLabel(100f))
        // Drifted figures read as no figure, never NaN% or clamped.
        assertNull(dashboardPercentLabel(Float.NaN))
        assertNull(dashboardPercentLabel(-1f))
        assertNull(dashboardPercentLabel(101f))
    }

    @Test
    fun summaryHeroSupportingNamesProvenance() {
        // Demo figures are never dressed as ERP-printed, and the
        // real subline claims only what the dashboard printed.
        assertEquals(
            "Fictional demo figures — not printed in ERP",
            dashboardSummarySupporting(isDemo = true),
        )
        assertEquals(
            "Headline figures as printed on your ERP dashboard",
            dashboardSummarySupporting(isDemo = false),
        )
    }

    @Test
    fun demoDashboardIsFictionalAndNeverFetched() {
        // Same shape the bridge record carries; fetchedAtUnix 0
        // (never fetched), not empty, and one attendance row keeps
        // its percent absent rather than computing one.
        assertEquals(0uL, demoDashboard.fetchedAtUnix)
        assertFalse(demoDashboard.isEmpty)
        assertTrue(demoDashboard.hasContent())
        assertTrue(demoDashboard.attendanceBySubject.any { it.percent == null })
        assertTrue(
            (demoDashboard.announcements + demoDashboard.notifications + demoDashboard.notices)
                .all { it.attachmentUrl == null },
        )
    }
}
