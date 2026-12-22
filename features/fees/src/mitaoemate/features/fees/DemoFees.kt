package mitaoemate.features.fees

/**
 * Obviously fictional demo figures, in the exact bridge-record shape
 * ([FeesRecord]) so the screen renders demo and ERP data through the
 * same adapter: Applied/Paid/Excess/Outstanding per row in paise,
 * instalments with no paid flag (a settled one prints payable 0), and
 * the verdicts the bridge would resolve (outstanding sum, cleared,
 * next due date). Never presented as a real account's fees; the
 * screen labels itself demo data whenever [FeesData.isDemo].
 * [FeesRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoFeesRecord = FeesRecord(
    kind = "Academic",
    rows = listOf(
        FeeRowRecord(
            year = "2026–27",
            semester = "Semester 3",
            category = "Tuition fee",
            appliedPaise = 15_000_000,
            paidPaise = 10_000_000,
            excessPaise = 0,
            outstandingPaise = 5_000_000,
            receiptDate = "2026-07-15",
            receiptNo = "DEMO-RCPT-1",
            cancelled = "NO",
        ),
        FeeRowRecord(
            year = "2026–27",
            semester = "Semester 3",
            category = "Development fee",
            appliedPaise = 2_000_000,
            paidPaise = 1_500_000,
            excessPaise = 0,
            outstandingPaise = 500_000,
        ),
        FeeRowRecord(
            year = "2026–27",
            semester = "Semester 3",
            category = "Exam and other fees",
            appliedPaise = 1_000_000,
            paidPaise = 500_000,
            excessPaise = 0,
            outstandingPaise = 500_000,
        ),
        // A previous year is just another printed row group (F3),
        // settled here; an outstanding one would render the same way.
        FeeRowRecord(
            year = "2025–26",
            semester = null,
            category = "Tuition fee",
            appliedPaise = 17_200_000,
            paidPaise = 17_200_000,
            excessPaise = 0,
            outstandingPaise = 0,
            receiptDate = "2025-07-15",
            receiptNo = "DEMO-RCPT-0",
            cancelled = "NO",
        ),
    ),
    installments = listOf(
        FeeInstallmentRecord(label = "Instalment 1", dueDate = "2026-07-15", finePaise = null, payablePaise = 0),
        FeeInstallmentRecord(label = "Instalment 2", dueDate = "2026-10-15", finePaise = null, payablePaise = 0),
        FeeInstallmentRecord(
            label = "Instalment 3",
            dueDate = "2027-01-15",
            finePaise = null,
            payablePaise = 6_000_000,
        ),
    ),
    outstandingPaise = 6_000_000,
    isCleared = false,
    nextDueDate = "2027-01-15",
    fetchedAtUnix = 0uL,
)

/** Demo data through the same adapter real ERP records will use. */
internal val demoFees: FeesData = demoFeesRecord.toFeesData(isDemo = true)
