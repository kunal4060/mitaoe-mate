package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse

class OdHardeningTest {
    private fun record(
        id: String?,
        from: String?,
        status: String? = "Approved",
        reason: String? = "Hackathon",
        to: String? = from,
        extra: List<OdExtraField> = emptyList(),
    ) = OdRecord(id, from, to, reason, status, extra)

    @Test
    fun applyStaysBehindItsFlag() {
        // Form captured 22 Dec 2026 and the form screen is ready, but
        // real submit turns on only on Kunal's test order with the FFI
        // gateway — never by flipping this flag alone.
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
        // Numeric day/month order is never guessed.
        assertEquals(Int.MIN_VALUE, odDateKey("05-12-2026"))
    }

    @Test
    fun periodStatesMissingFieldsAndCollapsesSameDay() {
        assertEquals("Dates not printed in ERP", record("a", null, to = null).period)
        assertEquals("5 Dec 2026", record("a", "5 Dec 2026", to = null).period)
        assertEquals("5 Dec 2026", record("a", null, to = "5 Dec 2026").period)
        // Whitespace variants of one day are one day, not a range.
        assertEquals(
            "12 Dec 2026",
            record("a", "12  Dec 2026", to = " 12 Dec 2026 ").period,
        )
        // Same day in two spellings is one day; two different
        // unparseable strings still print as a range.
        assertEquals("5 Dec 2026", record("a", "5 Dec 2026", to = "2026-12-05").period)
        assertEquals("someday – later", record("a", "someday", to = "later").period)
        assertEquals(
            "12 Dec 2026 – 13 Dec 2026",
            record("a", "12 Dec 2026", to = "13 Dec 2026").period,
        )
    }

    @Test
    fun duplicateIdsCollapseAndPaddedIdsMatch() {
        val records = listOf(
            record(" od1 ", "5 Dec 2026", to = "6 Dec 2026"),
            record("od1", "5 Dec 2026", to = "6 Dec 2026"),
            record("od2", "7 Dec 2026"),
        )
        val visible = records.visibleOdRecords()
        assertEquals(listOf("od1", "od2"), visible.map { it.routeId })
    }

    @Test
    fun blankIdsGetDistinctRoutableIdsAndExactDuplicatesCollapse() {
        val a = record(null, "5 Dec 2026", reason = "Hackathon")
        val b = record("", "6 Dec 2026", reason = "Workshop")
        val visible = listOf(a, b, a).visibleOdRecords()
        // Distinct blank-id records stay distinct (each opens its own
        // detail); the exact duplicate collapses.
        assertEquals(2, visible.size)
        assertEquals(2, visible.map { it.routeId }.distinct().size)
        assertEquals(
            visible.map { it.routeId },
            listOf(a, b).visibleOdRecords().map { it.routeId },
        )
    }

    @Test
    fun blankIdIdentityIgnoresPaddingAndDateSpellingButNotFieldBoundaries() {
        val a = record(null, "5 Dec 2026", reason = " Hackathon  finals ")
        val b = record(null, "2026-12-05", reason = "Hackathon finals")
        assertEquals(1, listOf(a, b).visibleOdRecords().size)
        val c = record(null, "5 Dec 2026", reason = "a\u0000b", status = "c")
        val d = record(null, "5 Dec 2026", reason = "a", status = "b\u0000c")
        assertEquals(2, listOf(c, d).visibleOdRecords().size)
        // Extra columns are part of identity too.
        val e = record(null, "5 Dec 2026", extra = listOf(OdExtraField("Type", "Sports")))
        val f = record(null, "5 Dec 2026", extra = listOf(OdExtraField("Type", "Workshop")))
        assertEquals(2, listOf(e, f).visibleOdRecords().size)
    }

    @Test
    fun blankReasonIsStatedNotRenderedEmpty() {
        assertEquals("OD record", record("a", null, reason = "  ").displayReason())
        assertEquals("OD record", record("a", null, reason = null).displayReason())
        assertEquals(
            "Smart India Hackathon",
            record("a", null, reason = " Smart  India   Hackathon ").displayReason(),
        )
    }
}
