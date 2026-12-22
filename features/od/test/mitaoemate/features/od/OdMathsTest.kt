package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class OdMathsTest {
    private fun record(
        id: String,
        appliedOn: String,
        days: Int = 1,
        status: OdStatus = OdStatus.Approved,
        semester: String = "Semester 3",
        isDemo: Boolean = false,
        from: String = appliedOn,
        to: String = from,
    ) = OdRecord(id, id, "Type", from, to, days, status, appliedOn, semester, isDemo)

    @Test
    fun latestIsNewestAppliedOnNotFirstInList() {
        // Mock order is unsorted: od3 (applied 19 Dec, Pending) is latest, not od1.
        val sorted = mockOdRecords.sortedByLatestOd()
        assertEquals(listOf("od3", "od1", "od2", "od4"), sorted.map { it.id })
        assertEquals(OdStatus.Pending, sorted.first().status)
    }

    @Test
    fun unparseableDatesSortLast() {
        val records = listOf(record("bad", "someday"), record("good", "1 Dec 2026"))
        assertEquals(listOf("good", "bad"), records.sortedByLatestOd().map { it.id })
        // ISO is the parser's normalised form and parses; it is not
        // an unparseable date.
        assertEquals(20261201, odDateKey("2026-12-01"))
    }

    @Test
    fun approvedDaysAreScopedToSemester() {
        val records = listOf(
            record("a", "1 Dec 2026", days = 2, from = "5 Dec 2026", to = "6 Dec 2026"),
            record("b", "20 Nov 2026", days = 1, from = "24 Nov 2026"),
            record(
                "old", "1 May 2026", days = 4, semester = "Semester 2",
                from = "3 May 2026", to = "6 May 2026",
            ),
            record("pending", "19 Dec 2026", days = 3, status = OdStatus.Pending),
            record("rejected", "14 Oct 2026", days = 5, status = OdStatus.Rejected),
        )
        assertEquals(OdHeroMetric(3, isDays = true), records.odHeroMetric("Semester 3"))
        assertEquals(OdHeroMetric(4, isDays = true), records.odHeroMetric("Semester 2"))
        assertEquals(OdHeroMetric(0, isDays = true), records.odHeroMetric("Semester 4"))
    }

    @Test
    fun demoRecordsAreGatedToDemoAccount() {
        assertEquals(mockOdRecords, mockOdRecords.visibleOdRecords(demoAccount = true))
        assertTrue(mockOdRecords.visibleOdRecords(demoAccount = false).isEmpty())
        val real = record("real", "1 Dec 2026")
        assertEquals(listOf(real), (mockOdRecords + real).visibleOdRecords(demoAccount = false))
    }

    @Test
    fun heroSemesterNeverClaimsMockSemesterForRealAccount() {
        // Demo account: hero kept, scoped to the demo records' semester.
        assertEquals(MOCK_OD_SEMESTER, odHeroSemester(null, showingDemo = true, gatedDemo = false))
        // Real account, demo records gated/unsynced (as OdScreen derives it): no hero,
        // so no "0 OD days … as recorded in ERP" above the unsynced empty state —
        // not even if a semester was passed in.
        val visible = mockOdRecords.visibleOdRecords(demoAccount = false)
        val gatedDemo = visible.isEmpty() && mockOdRecords.any { it.isDemo }
        assertNull(odHeroSemester(null, showingDemo = visible.any { it.isDemo }, gatedDemo = gatedDemo))
        assertNull(odHeroSemester("Semester 5", showingDemo = false, gatedDemo = true))
        // Real account without a synced semester: the mock semester must not leak in.
        assertNull(odHeroSemester(null, showingDemo = false, gatedDemo = false))
        // Real account once ERP sync supplies the semester: hero scoped to it.
        assertEquals("Semester 5", odHeroSemester("Semester 5", showingDemo = false, gatedDemo = false))
        // Demo records on screen: the mock semester wins even when a
        // current semester is also passed, so demo approvals are not
        // counted against a semester they do not belong to.
        assertEquals(
            MOCK_OD_SEMESTER,
            odHeroSemester("Semester 5", showingDemo = true, gatedDemo = false),
        )
    }
}
