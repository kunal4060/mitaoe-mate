package mitaoemate.features.fees

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FeesModelTest {
    @Test
    fun rupeesPaiseUsesIndianGroupingAndKeepsPaiseRemainder() {
        assertEquals("₹0", rupeesPaise(0))
        assertEquals("₹0.50", rupeesPaise(50))
        assertEquals("₹9.99", rupeesPaise(999))
        assertEquals("₹1,000", rupeesPaise(100_000))
        assertEquals("₹1,00,000", rupeesPaise(10_000_000))
        assertEquals("₹60,000.50", rupeesPaise(6_000_050))
        assertEquals("₹1,23,45,678.91", rupeesPaise(1_234_567_891))
        assertEquals("-₹500", rupeesPaise(-50_000))
        assertEquals("-₹1,80,000", rupeesPaise(-18_000_000))
    }

    @Test
    fun rupeesPaiseTerminatesAtLongExtremes() {
        // -Long.MIN_VALUE wraps to itself, so magnitude must come from the
        // digit string, never negation/abs: both extremes render, no recursion.
        assertEquals("₹92,23,37,20,36,85,47,758.07", rupeesPaise(Long.MAX_VALUE))
        assertEquals("-₹92,23,37,20,36,85,47,758.08", rupeesPaise(Long.MIN_VALUE))
        assertEquals("₹92,23,37,20,36,85,47,758.08", rupeesPaiseAbs(Long.MIN_VALUE))
        assertEquals("₹500", rupeesPaiseAbs(-50_000))
        assertEquals("₹500", rupeesPaiseAbs(50_000))
    }

    @Test
    fun feeDueDayReadsOnlyUnambiguousPrintedFormats() {
        // 15 Jan 2027 is epoch day 20833 in every accepted spelling.
        assertEquals(20_833, feeDueDay("15 Jan 2027"))
        assertEquals(20_833, feeDueDay("15-Jan-2027"))
        assertEquals(20_833, feeDueDay("2027-01-15"))
        assertEquals(20_833, feeDueDay(" 15 January 2027 "))
        assertEquals(19_782, feeDueDay("29 Feb 2024")) // leap year
        assertNull(feeDueDay("29 Feb 2026")) // not a leap year
        assertNull(feeDueDay("31 Apr 2026"))
        assertNull(feeDueDay("2027-13-01"))
        assertNull(feeDueDay("15/01/2027")) // slash order is never guessed
        assertNull(feeDueDay("someday"))
        assertNull(feeDueDay(""))
    }

    @Test
    fun feeDueDayRejectsAbsurdYearsInsteadOfWrapping() {
        // Regression: unbounded years wrapped the Int epoch-day maths —
        // "15 Jan 2147483647" came out as day -1627438742, i.e. long overdue.
        // Absurd years are unreadable (null: shown as printed, no overdue claim).
        assertNull(feeDueDay("15 Jan 2147483647"))
        assertNull(feeDueDay("15-Jan-2147483647"))
        assertNull(feeDueDay("15 Jan 999999999"))
        assertNull(feeDueDay("15 Jan 5882000")) // first wrap-to-negative range
        assertNull(feeDueDay("15 Jan 9999"))
        assertNull(feeDueDay("9999-01-15"))
        assertNull(feeDueDay("15 Jan 1066")) // ancient print is not "overdue"
        assertNull(feeDueDay("0001-01-15"))
        assertNull(feeDueDay("15 Jan -2027")) // sign is not a separator
        assertNull(feeDueDay("-15 Jan 2027"))
        // The 1970..2100 bounds themselves still read exactly.
        assertEquals(0, feeDueDay("1 Jan 1970"))
        assertEquals(47_846, feeDueDay("31 Dec 2100"))
        assertNull(feeDueDay("31 Dec 1969"))
        assertNull(feeDueDay("1 Jan 2101"))
    }

    private fun row(
        year: String = "2026–27",
        semester: String? = "Semester 3",
        category: String = "Tuition fee",
        applied: Long = 0,
        paid: Long = 0,
        excess: Long = 0,
        outstanding: Long = 0,
        cancelled: String? = null,
    ) = FeeRowRecord(
        year, semester, category, applied, paid, excess, outstanding,
        cancelled = cancelled,
    )

    private fun record(
        rows: List<FeeRowRecord> = emptyList(),
        installments: List<FeeInstallmentRecord> = emptyList(),
        outstandingPaise: Long = 0,
        isCleared: Boolean = false,
        nextDueDate: String? = null,
    ) = FeesRecord("Academic", rows, installments, outstandingPaise, isCleared, nextDueDate, 0uL)

    @Test
    fun adapterRendersBridgeVerdictsWithoutRecomputing() {
        // The bridge resolved outstanding/cleared/next-due in Rust
        // (per-row, never netted); the adapter passes them through
        // even where a Kotlin recomputation would disagree.
        val data = record(
            rows = listOf(row(applied = 100, paid = 200, excess = 100, outstanding = 0)),
            outstandingPaise = 42,
            isCleared = false,
            nextDueDate = "2027-01-15",
        ).toFeesData()
        assertEquals(42, data.outstandingPaise)
        assertFalse(data.isCleared)
        assertEquals("2027-01-15", data.nextDueDate)
        assertFalse(data.isDemo)
        assertTrue(record().toFeesData(isDemo = true).isDemo)
    }

    @Test
    fun instalmentDueStateNeverInventsPaid() {
        fun instalment(fine: Long?, payable: Long?) =
            FeeInstallmentRecord(label = null, dueDate = null, finePaise = fine, payablePaise = payable)
        // Printed payable 0 with no fine: settled, "nothing due".
        assertTrue(instalment(fine = null, payable = 0).isSettled)
        assertTrue(instalment(fine = 0, payable = -500).isSettled)
        // Unprinted payable is unknown, never zero and never paid.
        assertTrue(instalment(fine = null, payable = null).hasAmountDue)
        // A positive fine beside a zero/absent payable is still due
        // (the Rust is_cleared rule).
        assertTrue(instalment(fine = 500, payable = 0).hasAmountDue)
        assertTrue(instalment(fine = 500, payable = null).hasAmountDue)
        assertTrue(instalment(fine = null, payable = 1).hasAmountDue)
    }

    @Test
    fun rowGroupsKeepPrintedYearSemesterAndOrder() {
        val data = record(
            rows = listOf(
                row(year = "2026–27", semester = "Semester 3", category = "Tuition"),
                row(year = "2026–27", semester = "Semester 3", category = "Exam"),
                row(year = "2025–26", semester = null, category = "Tuition", outstanding = 700),
                row(year = "2026–27", semester = "Semester 3", category = "Late head"),
                row(year = " ", semester = " ", category = " "),
            ),
        ).toFeesData()
        // An outstanding previous year is its own group; a recurring
        // year heads a new block where it sits, never reordered up.
        assertEquals(
            listOf(
                "2026–27 · Semester 3" to 2,
                "2025–26" to 1,
                "2026–27 · Semester 3" to 1,
                "Year not printed" to 1,
            ),
            data.rowGroups.map { it.first to it.second.size },
        )
        assertEquals("Fee category not printed", data.rows.last().displayCategory())
    }

    @Test
    fun columnTotalsAreExactThenClampedNotOrderDependent() {
        // A saturating fold gave 0 here (MAX saturates, then -MAX
        // cancels the clamped value, not the true 2*MAX).
        val extremes = record(
            rows = listOf(
                row(applied = Long.MAX_VALUE, paid = Long.MAX_VALUE),
                row(applied = Long.MAX_VALUE),
                row(applied = -Long.MAX_VALUE),
            ),
        ).toFeesData()
        assertEquals(Long.MAX_VALUE, extremes.appliedPaiseTotal)
        assertEquals(Long.MAX_VALUE, extremes.paidPaiseTotal)
        val pastMin = record(
            rows = listOf(
                row(applied = Long.MIN_VALUE),
                row(applied = Long.MIN_VALUE),
            ),
        ).toFeesData()
        assertEquals(Long.MIN_VALUE, pastMin.appliedPaiseTotal)
        assertEquals(0, record().toFeesData().excessPaiseTotal)
    }

    @Test
    fun columnTotalsExcludeCancelledRows() {
        // A cancelled receipt is void (Rust FeeRow::is_cancelled: exact
        // YES, case-insensitive); its amounts must not inflate totals.
        val data = record(
            rows = listOf(
                row(applied = 100, paid = 40, excess = 0, outstanding = 60, cancelled = "NO"),
                row(applied = 900, paid = 900, excess = 50, outstanding = 900, cancelled = "YES"),
                row(applied = 10, paid = 10, excess = 0, outstanding = 0, cancelled = "yes"),
            ),
        ).toFeesData()
        assertEquals(100, data.appliedPaiseTotal)
        assertEquals(40, data.paidPaiseTotal)
        assertEquals(0, data.excessPaiseTotal)
        assertTrue(data.rows[1].isCancelled)
        assertFalse(data.rows[0].isCancelled)
    }

    @Test
    fun demoFeesAreBridgeShapedConsistentAndLabelledDemo() {
        assertTrue(demoFees.isDemo)
        assertEquals("Academic", demoFees.kind)
        // Printed columns sum to the bridge verdicts the demo carries.
        assertEquals(
            demoFees.outstandingPaise,
            demoFees.rows.sumOf { it.outstandingPaise },
        )
        assertEquals(6_000_000, demoFees.outstandingPaise)
        assertFalse(demoFees.isCleared)
        assertEquals("2027-01-15", demoFees.nextDueDate)
        // Settled instalments print payable 0; the due one carries the
        // outstanding amount. No paid flag exists to assert on.
        assertEquals(
            listOf(true, true, false),
            demoFees.instalments.map { it.isSettled },
        )
        assertEquals(demoFees.outstandingPaise, demoFees.instalments.last().payablePaise)
        // Previous year is a settled row group, not a separate list.
        assertEquals(
            listOf("2026–27 · Semester 3", "2025–26"),
            demoFees.rowGroups.map { it.first },
        )
    }
}
