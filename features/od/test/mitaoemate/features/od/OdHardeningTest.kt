package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull

class OdHardeningTest {
    private fun record(
        id: String,
        appliedOn: String,
        days: Int = 1,
        status: OdStatus = OdStatus.Approved,
        semester: String = "Semester 3",
        from: String = appliedOn,
        to: String = from,
    ) = OdRecord(id, id, "Type", from, to, days, status, appliedOn, semester)

    @Test
    fun applyStaysBehindItsFlag() {
        // Write-later (docs/SCREENS.md #20): flipping this needs the
        // verified apply form + two-step confirm, not just the flag.
        assertFalse(OD_APPLY_ENABLED)
    }

    @Test
    fun dateKeyAcceptsPrintedVariantsAndIso() {
        val expected = odDateKey("5 Dec 2026")
        assertEquals(expected, odDateKey("5 december 2026"))
        assertEquals(expected, odDateKey("5th Dec. 2026"))
        assertEquals(expected, odDateKey("  5   Dec   2026 "))
        assertEquals(expected, odDateKey("2026-12-05"))
        assertEquals(odDateKey("1 Sep 2026"), odDateKey("1 Sept 2026"))
    }

    @Test
    fun impossibleDatesSortLastNeverWrap() {
        assertEquals(Int.MIN_VALUE, odDateKey("31 Feb 2026"))
        assertEquals(Int.MIN_VALUE, odDateKey("29 Feb 2026"))
        assertEquals(20240229, odDateKey("29 Feb 2024"))
        assertEquals(Int.MIN_VALUE, odDateKey("99 Jan 2026"))
        assertEquals(Int.MIN_VALUE, odDateKey("5 Dec 99999"))
        assertEquals(Int.MIN_VALUE, odDateKey("2026-13-01"))
    }

    @Test
    fun approvedDaysIgnoreCaseAndNegativeCounts() {
        val records = listOf(
            record(
                "a", "1 Dec 2026", days = 2, semester = " semester 3 ",
                from = "5 Dec 2026", to = "6 Dec 2026",
            ),
            record("c", "7 Dec 2026", days = 3, semester = "Semester 4"),
        )
        assertEquals(OdHeroMetric(2, isDays = true), records.odHeroMetric("Semester 3"))
        // A negative printed count disagrees with its span: records, not days.
        val negative = listOf(record("b", "6 Dec 2026", days = -4))
        assertEquals(OdHeroMetric(1, isDays = false), negative.odHeroMetric("Semester 3"))
    }

    @Test
    fun duplicateIdsDoNotDoubleCount() {
        val records = listOf(
            record("od1", "1 Dec 2026", days = 2, from = "5 Dec 2026", to = "6 Dec 2026"),
            record("od1", "1 Dec 2026", days = 2, from = "5 Dec 2026", to = "6 Dec 2026"),
        )
        val visible = records.visibleOdRecords(demoAccount = true)
        assertEquals(1, visible.size)
        assertEquals(OdHeroMetric(2, isDays = true), visible.odHeroMetric("Semester 3"))
    }

    @Test
    fun latestIsNullWhenNoAppliedDateParses() {
        assertNull(listOf(record("a", "someday"), record("b", "")).latestOdRecord())
        assertEquals(
            "b",
            listOf(record("a", "someday"), record("b", "1 Dec 2026")).latestOdRecord()?.id,
        )
    }

    @Test
    fun periodAndDaysLabelStateMissingFields() {
        assertEquals("Dates not printed in ERP", record("a", "", from = "", to = "").period)
        assertEquals("5 Dec 2026", record("a", "", from = "5 Dec 2026", to = "").period)
        // Whitespace variants of one day are one day, not a range.
        assertEquals(
            "12 Dec 2026",
            record("a", "", from = "12  Dec 2026", to = " 12 Dec 2026 ").period,
        )
        // Same day in two spellings is one day, not a range; two
        // different unparseable strings still print as a range.
        assertEquals(
            "5 Dec 2026",
            record("a", "", from = "5 Dec 2026", to = "2026-12-05").period,
        )
        assertEquals(
            "someday – later",
            record("a", "", from = "someday", to = "later").period,
        )
        assertEquals("Not printed in ERP", odDaysLabel(0))
        assertEquals("Not printed in ERP", odDaysLabel(-1))
        assertEquals("1 day", odDaysLabel(1))
        assertEquals("3 days", odDaysLabel(3))
    }
    @Test
    fun blankIdsGetDistinctRoutableIdsAndExactDuplicatesCollapse() {
        val a = record("", "5 Dec 2026").copy(reason = "Hackathon")
        val b = record("", "6 Dec 2026").copy(reason = "Workshop")
        val visible = listOf(a, b, a).visibleOdRecords(demoAccount = true)
        // Distinct blank-id records stay distinct (each opens its own
        // detail); the exact duplicate collapses so days never double.
        assertEquals(2, visible.size)
        assertEquals(2, visible.map { it.id }.distinct().size)
        assertEquals(visible.map { it.id }, listOf(a, b).visibleOdRecords(true).map { it.id })
    }

    @Test
    fun absurdDayCountsFallBackToRecordsInsteadOfPrintingVerbatim() {
        val records = listOf(
            record("a", "5 Dec 2026", days = Int.MAX_VALUE),
            record("b", "6 Dec 2026", days = Int.MAX_VALUE),
        )
        assertEquals(OdHeroMetric(2, isDays = false), records.odHeroMetric("Semester 3"))
    }

    @Test
    fun overlappingOrUnprovableSpansCountRecordsNeverInventedDays() {
        // Two approvals over the same two days are not "4 OD days".
        val overlapping = listOf(
            record("a", "1 Dec 2026", days = 2, from = "5 Dec 2026", to = "6 Dec 2026"),
            record("b", "2 Dec 2026", days = 2, from = "6 Dec 2026", to = "7 Dec 2026"),
        )
        assertEquals(OdHeroMetric(2, isDays = false), overlapping.odHeroMetric("Semester 3"))
        // Adjacent, non-overlapping spans still prove their days,
        // across a month boundary and in ISO spelling.
        val adjacent = listOf(
            record("a", "1 Dec 2026", days = 2, from = "30 Nov 2026", to = "1 Dec 2026"),
            record("b", "2 Dec 2026", days = 1, from = "2026-12-02", to = "2026-12-02"),
        )
        assertEquals(OdHeroMetric(3, isDays = true), adjacent.odHeroMetric("Semester 3"))
        // Unparseable, reversed, or span-disagreeing (half-day) records
        // each demote the hero to a record count.
        for (bad in listOf(
            record("x", "1 Dec 2026", days = 1, from = "someday", to = "someday"),
            record("x", "1 Dec 2026", days = 1, from = "6 Dec 2026", to = "5 Dec 2026"),
            record("x", "1 Dec 2026", days = 1, from = "5 Dec 2026", to = "6 Dec 2026"),
            record("x", "1 Dec 2026", days = 0, from = "5 Dec 2026", to = "5 Dec 2026"),
        )) {
            assertEquals(OdHeroMetric(1, isDays = false), listOf(bad).odHeroMetric("Semester 3"))
        }
    }

    @Test
    fun blankHeroSemesterIsNoSemesterAndLatestIsScoped() {
        assertNull(odHeroSemester("", showingDemo = false, gatedDemo = false))
        assertNull(odHeroSemester("   ", showingDemo = false, gatedDemo = false))
        assertEquals(MOCK_OD_SEMESTER, odHeroSemester(" ", showingDemo = true, gatedDemo = false))
        assertEquals("Semester 5", odHeroSemester(" Semester 5 ", false, false))
        val records = listOf(
            record("cur", "1 Dec 2026", semester = "Semester 3"),
            record("newer-old-sem", "19 Dec 2026", semester = "Semester 2"),
        )
        assertEquals("cur", records.latestOdRecord("Semester 3")?.id)
        assertEquals("newer-old-sem", records.latestOdRecord()?.id)
    }

    @Test
    fun paddedDuplicateIdDoesNotDoubleCountAndSemesterWhitespaceMatches() {
        // The Rust parser retains cell whitespace: " od1 " is the same
        // duplicated row as "od1", and "Semester  3" is Semester 3 —
        // trim-only matching double-counted the days / zeroed the hero.
        val records = listOf(
            record(
                " od1 ", "1 Dec 2026", days = 2, semester = "Semester  3",
                from = "5 Dec 2026", to = "6 Dec 2026",
            ),
            record(
                "od1", "1 Dec 2026", days = 2, semester = "Semester  3",
                from = "5 Dec 2026", to = "6 Dec 2026",
            ),
        )
        val visible = records.visibleOdRecords(demoAccount = true)
        assertEquals(listOf("od1"), visible.map { it.id })
        assertEquals(OdHeroMetric(2, isDays = true), visible.odHeroMetric("Semester 3"))
        assertEquals("od1", visible.latestOdRecord(" semester\t3 ")?.id)
        assertEquals("Semester 3", odHeroSemester(" Semester  3 ", false, false))
    }

    @Test
    fun gatedDemoMatchesSyntheticId() {
        val blankDemo = record("", "5 Dec 2026").copy(isDemo = true)
        val routed = listOf(blankDemo).visibleOdRecords(demoAccount = true).single().id
        assertEquals(true, listOf(blankDemo).isGatedDemoOdRecord(routed))
        assertEquals(false, listOf(blankDemo).isGatedDemoOdRecord("other"))
    }

    @Test
    fun blankIdIdentityIgnoresPaddingAndDateSpellingButNotFieldBoundaries() {
        val a = record("", "1 Dec 2026", from = "5 Dec 2026", to = "5 Dec 2026")
            .copy(reason = " Hackathon  finals ", semester = "Semester 3")
        val b = record("", "2026-12-01", from = "2026-12-05", to = "2026-12-05")
            .copy(reason = "Hackathon finals", semester = "semester 3")
        assertEquals(1, listOf(a, b).visibleOdRecords(demoAccount = true).size)
        val c = record("", "1 Dec 2026").copy(reason = "a\u0000b", type = "c")
        val d = record("", "1 Dec 2026").copy(reason = "a", type = "b\u0000c")
        assertEquals(2, listOf(c, d).visibleOdRecords(demoAccount = true).size)
    }

}
