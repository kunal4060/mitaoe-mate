package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class OdMathsTest {
    private fun record(
        id: String?,
        from: String?,
        status: String? = "Approved",
        reason: String? = id,
        to: String? = from,
        extra: List<OdExtraField> = emptyList(),
    ) = OdRecord(id, from, to, reason, status, extra)

    @Test
    fun demoBundleOnlyForExplicitDemoAccount() {
        assertEquals(OdDataSource.DemoBundle, odDataSource(true, null))
        assertEquals(OdDataSource.DemoBundle, odDataSource(false, " demo2026 "))
        assertEquals(OdDataSource.DemoBundle, odDataSource(false, null, "DEMO2026"))
        // A real identity anywhere wins over a stale Demo standing.
        assertEquals(OdDataSource.Bridge, odDataSource(true, "2026CS101"))
        assertEquals(OdDataSource.Bridge, odDataSource(true, "DEMO2026", "2026CS101"))
        assertEquals(OdDataSource.Bridge, odDataSource(false, null))
        assertEquals(OdDataSource.Bridge, odDataSource(false, "2026CS101"))
        // Demo bundle is in bridge-record shape, never fetched.
        assertEquals(0uL, demoOdRecords.fetchedAtUnix)
        assertTrue(demoOdRecords.records.isNotEmpty())
    }

    @Test
    fun latestIsNewestStartDateNotFirstInList() {
        // Demo order is unsorted: od3 (from 9 Jan 2027, Pending) is latest.
        val sorted = demoOdRecords.records.sortedByLatestOd()
        assertEquals(listOf("od3", "od1", "od2", "od4"), sorted.map { it.id })
        // Status rides verbatim, unclassified.
        assertEquals("Pending", sorted.first().displayStatus())
        assertEquals("od3", demoOdRecords.records.latestOdRecord()?.id)
    }

    @Test
    fun unparseableDatesSortLastAndNeverCrownLatest() {
        val records = listOf(record("bad", "someday"), record("good", "1 Dec 2026"))
        assertEquals(listOf("good", "bad"), records.sortedByLatestOd().map { it.id })
        // ISO is the parser's normalised form and parses.
        assertEquals(20261201, odDateKey("2026-12-01"))
        assertNull(listOf(record("a", "someday"), record("b", null)).latestOdRecord())
    }

    @Test
    fun filterOptionsAreExactPrintedStatusesNeverClassified() {
        val records = listOf(
            record("a", "1 Dec 2026", status = "Approved"),
            record("b", "2 Dec 2026", status = "APPROVED"),
            record("c", "3 Dec 2026", status = "Pending Approval"),
            record("d", "4 Dec 2026", status = "Not Approved"),
            record("e", "5 Dec 2026", status = "Forwarded to HOD"),
            record("f", "6 Dec 2026", status = "Approved"),
            record("g", "7 Dec 2026", status = null),
        )
        // Verbatim chips in first-printed order: case variants stay
        // distinct, nothing is bucketed as approved/pending/rejected,
        // and a blank status is stated, not dropped or guessed.
        assertEquals(
            listOf(
                "All", "Approved", "APPROVED", "Pending Approval",
                "Not Approved", "Forwarded to HOD", "Status not printed",
            ),
            records.odFilterOptions(),
        )
        // Filtering is exact printed text only.
        assertEquals(
            listOf("a", "f"),
            records.odRecordsWithStatus("Approved").map { it.id },
        )
        assertEquals(
            listOf("b"),
            records.odRecordsWithStatus("APPROVED").map { it.id },
        )
        assertEquals(
            listOf("g"),
            records.odRecordsWithStatus("Status not printed").map { it.id },
        )
        assertTrue(records.odRecordsWithStatus("Rejected").isEmpty())
    }

    @Test
    fun statusTextIsVerbatimWithBlankStated() {
        assertEquals("Not Approved", record("a", null, status = " Not  Approved ").displayStatus())
        assertEquals("Seen by mentor", record("a", null, status = "Seen by mentor").displayStatus())
        assertEquals("Status not printed", record("a", null, status = " ").displayStatus())
        assertEquals("Status not printed", record("a", null, status = null).displayStatus())
    }

    @Test
    fun signedOutAndBlankIdentitiesAreBridge() {
        assertEquals(OdDataSource.Bridge, odDataSource(false, "  ", ""))
        assertEquals(OdDataSource.Bridge, odDataSource(false, null, null))
        assertEquals(OdDataSource.DemoBundle, odDataSource(false, "\tDeMo2026\n"))
    }
}
