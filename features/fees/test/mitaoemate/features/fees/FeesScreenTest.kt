package mitaoemate.features.fees

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class FeesScreenTest {
    private fun row(
        paid: Long = 0,
        excess: Long = 0,
        outstanding: Long = 0,
        receiptDate: String? = null,
        receiptNo: String? = null,
        cancelled: String? = null,
    ) = FeeRowRecord(
        year = "2026–27",
        semester = "Semester 3",
        category = "Tuition fee",
        appliedPaise = 0,
        paidPaise = paid,
        excessPaise = excess,
        outstandingPaise = outstanding,
        receiptDate = receiptDate,
        receiptNo = receiptNo,
        cancelled = cancelled,
    )

    @Test
    fun demoLabelIsFictionalHonestyWithoutClaimingErpSyncUnwired() {
        // ERP sync is wired for real accounts; the demo label says
        // only that these figures are fictional demo data. Fees
        // stay read-only either way — no pay surface is added here.
        assertTrue(DEMO_DATA_LABEL_TEXT.contains("fictional"))
        assertTrue(DEMO_DATA_LABEL_TEXT.contains("not your ERP data"))
        assertFalse(DEMO_DATA_LABEL_TEXT.contains("isn't wired"))
    }

    @Test
    fun receiptLabelRendersPrintedNumberAndDateVerbatim() {
        assertEquals(
            "Receipt DEMO-RCPT-1 · 2026-07-15",
            row(receiptDate = "2026-07-15", receiptNo = "DEMO-RCPT-1").receiptLabel(),
        )
        assertEquals("Receipt DEMO-RCPT-1", row(receiptNo = " DEMO-RCPT-1 ").receiptLabel())
        assertEquals("Receipt dated 2026-07-15", row(receiptDate = "2026-07-15").receiptLabel())
        // Printed whitespace collapses; the values themselves are not rewritten.
        assertEquals(
            "Receipt RCPT 42 · 15 Jul 2026",
            row(receiptDate = "15  Jul 2026", receiptNo = "RCPT   42").receiptLabel(),
        )
    }

    @Test
    fun receiptLabelIsAbsentWhenErpPrintedNeitherColumn() {
        // Shape B / blank receipt columns: no line at all, never an
        // invented "not printed" receipt on every such row.
        assertNull(row().receiptLabel())
        assertNull(row(receiptDate = " ", receiptNo = "").receiptLabel())
    }

    @Test
    fun cancelledRowBadgeReadsCancelledWhateverAmountsSay() {
        // A cancelled receipt is void and excluded from totals, so its
        // badge must not claim Paid/excess/outstanding money.
        assertEquals(
            "Cancelled",
            row(paid = 900, outstanding = 900, cancelled = "YES").statusChipLabel(),
        )
        assertEquals("Cancelled", row(paid = 900, cancelled = "yes").statusChipLabel())
        assertEquals("Cancelled", row(excess = 50, cancelled = " YES ").statusChipLabel())
    }

    @Test
    fun liveRowBadgeKeepsOutstandingExcessPaidOrder() {
        assertEquals(
            "₹600 outstanding",
            row(outstanding = 60_000, cancelled = "NO").statusChipLabel(),
        )
        assertEquals("₹500 excess", row(excess = 50_000).statusChipLabel())
        assertEquals("Paid", row(paid = 10_000, cancelled = "NO").statusChipLabel())
    }
}
