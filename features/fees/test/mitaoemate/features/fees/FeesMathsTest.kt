package mitaoemate.features.fees

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FeesMathsTest {
    @Test
    fun rupeesUsesIndianGroupingAndKeepsCreditSignOutside() {
        assertEquals("₹0", rupees(0))
        assertEquals("₹999", rupees(999))
        assertEquals("₹1,000", rupees(1_000))
        assertEquals("₹1,00,000", rupees(100_000))
        assertEquals("₹1,23,45,678", rupees(12_345_678))
        assertEquals("-₹500", rupees(-500))
        assertEquals("-₹1,80,000", rupees(-180_000))
    }

    @Test
    fun rupeesTerminatesAtLongExtremes() {
        // -Long.MIN_VALUE wraps to itself, so magnitude must come from the
        // digit string, never negation/abs: both extremes render, no recursion.
        assertEquals("₹92,23,37,20,36,85,47,75,807", rupees(Long.MAX_VALUE))
        assertEquals("-₹92,23,37,20,36,85,47,75,808", rupees(Long.MIN_VALUE))
        assertEquals("₹92,23,37,20,36,85,47,75,808", rupeesAbs(Long.MIN_VALUE))
        assertEquals("₹500", rupeesAbs(-500))
        assertEquals("₹500", rupeesAbs(500))
        // Saturating sums can legitimately land on MIN_VALUE (corrupt ERP
        // amounts); that balance must still render as credit, not hang.
        val data = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = listOf(FeeHead("Tuition fee", total = Long.MIN_VALUE, paid = Long.MAX_VALUE)),
            instalments = emptyList(),
            previousYears = emptyList(),
        )
        assertEquals(Long.MIN_VALUE, data.balance)
        assertEquals(Long.MIN_VALUE, data.heads.single().due)
        assertEquals("₹92,23,37,20,36,85,47,75,808", rupeesAbs(data.balance))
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
        // "15 Jan 2147483647" came out as day -1627438742, i.e. long overdue
        // and sorted ahead of every real instalment. Absurd years are now
        // unreadable (null: shown as printed, no next/overdue claim).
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
        // An absurd-year instalment must not hijack next-due from a real one.
        val data = fees(
            listOf(
                FeeInstalment("absurd", 10, "15 Jan 2147483647", paid = false),
                FeeInstalment("real", 10, "15 Jan 2027", paid = false),
            ),
        )
        assertEquals("real", data.nextDue?.label)
    }

    private fun fees(instalments: List<FeeInstalment>) = FeesData(
        academicYear = "2026–27",
        semester = "Semester 3",
        heads = listOf(FeeHead("Tuition fee", total = 100, paid = 40)),
        instalments = instalments,
        previousYears = emptyList(),
    )

    @Test
    fun nextDueIsEarliestUnpaidByDateNotListOrder() {
        val data = fees(
            listOf(
                FeeInstalment("later", 10, "15 Jan 2027", paid = false),
                FeeInstalment("paid-earliest", 10, "15 Jul 2026", paid = true),
                FeeInstalment("sooner", 10, "15 Oct 2026", paid = false),
            ),
        )
        assertEquals("sooner", data.nextDue?.label)
    }

    @Test
    fun nextDueSortsUnparseableDatesLastButStillShowsThem() {
        val mixed = fees(
            listOf(
                FeeInstalment("unreadable", 10, "when ERP says", paid = false),
                FeeInstalment("readable", 10, "15 Jan 2027", paid = false),
            ),
        )
        assertEquals("readable", mixed.nextDue?.label)
        val onlyUnreadable = fees(listOf(FeeInstalment("unreadable", 10, "TBD", paid = false)))
        assertEquals("unreadable", onlyUnreadable.nextDue?.label)
        assertNull(fees(listOf(FeeInstalment("done", 10, "15 Jul 2026", paid = true))).nextDue)
        assertNull(fees(emptyList()).nextDue)
    }

    @Test
    fun overpaymentIsNegativeBalanceNeverDue() {
        val data = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = listOf(FeeHead("Tuition fee", total = 100, paid = 150)),
            instalments = emptyList(),
            previousYears = emptyList(),
        )
        assertEquals(-50, data.balance)
        assertEquals(-50, data.heads.single().due)
    }

    @Test
    fun allPaidNeverNetsCreditAgainstADueHeadOrInstalment() {
        fun data(heads: List<FeeHead>, instalments: List<FeeInstalment> = emptyList()) = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = heads,
            instalments = instalments,
            previousYears = emptyList(),
        )
        // Net balance is a credit, but one head is still due.
        val masked = data(listOf(FeeHead("A", total = 100, paid = 200), FeeHead("B", total = 100, paid = 50)))
        assertEquals(-50, masked.balance)
        assertEquals(false, masked.allPaid)
        // Heads settled, but an unpaid instalment (or its fine) is still due.
        val settled = listOf(FeeHead("A", total = 100, paid = 100))
        assertEquals(false, data(settled, listOf(FeeInstalment("I1", 10, "15 Jan 2027", paid = false))).allPaid)
        assertEquals(
            false,
            data(settled, listOf(FeeInstalment("I1", 0, "15 Jan 2027", paid = false, fine = 5))).allPaid,
        )
        assertEquals(true, data(settled, listOf(FeeInstalment("I1", 10, "15 Jan 2027", paid = true))).allPaid)
        assertEquals(true, data(listOf(FeeHead("A", total = 100, paid = 150))).allPaid)
        // Nothing printed is not "all paid".
        assertEquals(false, data(emptyList()).allPaid)
    }

    @Test
    fun nextDueSkipsUnpaidInstalmentsWithNothingDue() {
        // allPaid treats amount<=0 with no fine as settled; nextDue must
        // agree, or a zero instalment dated earlier hijacks next/overdue
        // (and the reminder row) from the instalment actually due.
        val data = fees(
            listOf(
                FeeInstalment("zero", 0, "15 Jul 2026", paid = false),
                FeeInstalment("credit", -500, "15 Aug 2026", paid = false, fine = -5),
                FeeInstalment("real", 10, "15 Jan 2027", paid = false),
            ),
        )
        assertEquals("real", data.nextDue?.label)
        // A fine-only instalment is still due and still next.
        val fineOnly = fees(
            listOf(
                FeeInstalment("zero", 0, "15 Jul 2026", paid = false),
                FeeInstalment("fine", 0, "15 Jan 2027", paid = false, fine = 5),
            ),
        )
        assertEquals("fine", fineOnly.nextDue?.label)
        assertNull(fees(listOf(FeeInstalment("zero", 0, "15 Jul 2026", paid = false))).nextDue)
    }

    @Test
    fun feeSumsAreExactThenClampedNotOrderDependent() {
        fun data(heads: List<FeeHead>) = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = heads,
            instalments = emptyList(),
            previousYears = emptyList(),
        )
        // A saturating fold gave total 0 here (MAX saturates, then
        // -MAX cancels the clamped value, not the true 2*MAX).
        val extremes = data(
            listOf(
                FeeHead("A", total = Long.MAX_VALUE, paid = Long.MAX_VALUE),
                FeeHead("B", total = Long.MAX_VALUE, paid = 0),
                FeeHead("C", total = -Long.MAX_VALUE, paid = 0),
            ),
        )
        assertEquals(Long.MAX_VALUE, extremes.total)
        assertEquals(Long.MAX_VALUE, extremes.paid)
        // True balance is MAX - MAX + MAX - MAX = 0 only by exact
        // arithmetic; clamped total-paid would also say 0, so pin a
        // case where they differ: total past MAX, MAX of it paid.
        val pastMax = data(
            listOf(
                FeeHead("A", total = Long.MAX_VALUE, paid = Long.MAX_VALUE),
                FeeHead("B", total = Long.MAX_VALUE, paid = 0),
            ),
        )
        assertEquals(Long.MAX_VALUE, pastMax.total)
        assertEquals(Long.MAX_VALUE, pastMax.balance)
        // Mirror image at the negative bound, and MIN_VALUE paid
        // (negating it must not wrap the balance back to credit).
        val pastMin = data(
            listOf(
                FeeHead("A", total = Long.MIN_VALUE, paid = Long.MIN_VALUE),
                FeeHead("B", total = Long.MIN_VALUE, paid = 0),
            ),
        )
        assertEquals(Long.MIN_VALUE, pastMin.total)
        assertEquals(Long.MIN_VALUE, pastMin.balance)
        val minPaid = data(listOf(FeeHead("A", total = 0, paid = Long.MIN_VALUE)))
        assertEquals(Long.MAX_VALUE, minPaid.balance)
    }

    @Test
    fun fineBesideAPaidInstalmentIsStillDue() {
        // `paid` settles the amount, not a printed fine (Rust is_cleared:
        // a positive fine blocks cleared whatever the payable says).
        val settled = listOf(FeeHead("A", total = 100, paid = 100))
        fun data(instalments: List<FeeInstalment>) = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = settled,
            instalments = instalments,
            previousYears = emptyList(),
        )
        val fineDue = data(listOf(FeeInstalment("I1", 100, "15 Jan 2027", paid = true, fine = 5)))
        assertEquals(false, fineDue.allPaid)
        assertEquals("I1", fineDue.nextDue?.label)
        assertEquals(true, data(listOf(FeeInstalment("I1", 100, "15 Jan 2027", paid = true))).allPaid)
        // Negative magnitudes are drift, not credit: due -100 off a
        // -100 total must not read all paid.
        val drift = FeesData(
            academicYear = "2026–27",
            semester = "Semester 3",
            heads = listOf(FeeHead("A", total = -100, paid = 0)),
            instalments = emptyList(),
            previousYears = emptyList(),
        )
        assertEquals(false, drift.allPaid)
    }

    @Test
    fun mockFeesAreInternallyConsistentAndLabelledDemo() {
        assertTrue(mockFees.isDemo)
        assertEquals(180_000, mockFees.total)
        assertEquals(120_000, mockFees.paid)
        assertEquals(60_000, mockFees.balance)
        assertEquals(mockFees.paid, mockFees.instalments.filter { it.paid }.sumOf { it.amount })
        assertEquals(mockFees.balance, mockFees.nextDue?.amount)
        assertEquals("Instalment 3", mockFees.nextDue?.label)
    }
}
