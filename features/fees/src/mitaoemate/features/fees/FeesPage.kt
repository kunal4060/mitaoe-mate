package mitaoemate.features.fees

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpFees
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Fees data source: the bridge record over the page watch
 * (`rememberPage<ErpFees>` → Rust watch row → bridge cache envelope),
 * rendered read-only through the same adapter the demo bundle uses.
 * Fictional demo figures appear only on the explicit demo account
 * (standing or identity, as the shell judges it — the account can
 * name DEMO2026 before its standing flips); a real account with no
 * cached envelope yet gets the watch's honest Loading/Failed state,
 * never demo data. There is no pay button, link or hand-off here or
 * anywhere downstream: payment happens outside the app.
 */
@Composable
fun FeesPage() {
    val account = AppStore.view.account
    val demoAccount = account.demo || account.username.equals("DEMO2026", ignoreCase = true)
    if (demoAccount) {
        FeesScreen(demoFees)
        return
    }
    val page = rememberPage<ErpFees>(PageId.FEES)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        // FeesScreen owns its empty state (instalments alone are data).
        isEmpty = { false },
        empty = {},
    ) { data ->
        FeesScreen(data.toFeesRecord().toFeesData(isDemo = false))
    }
}

/** FFI record → display record: a 1:1 field copy, paise throughout. */
internal fun ErpFees.toFeesRecord(): FeesRecord = FeesRecord(
    kind = kind,
    rows = rows.map { row ->
        FeeRowRecord(
            year = row.year,
            semester = row.semester,
            category = row.category,
            appliedPaise = row.appliedPaise,
            paidPaise = row.paidPaise,
            excessPaise = row.excessPaise,
            outstandingPaise = row.outstandingPaise,
            receiptDate = row.receiptDate,
            receiptNo = row.receiptNo,
            cancelled = row.cancelled,
        )
    },
    installments = installments.map { installment ->
        FeeInstallmentRecord(
            label = installment.label,
            dueDate = installment.dueDate,
            finePaise = installment.finePaise,
            payablePaise = installment.payablePaise,
        )
    },
    outstandingPaise = outstandingPaise,
    isCleared = isCleared,
    nextDueDate = nextDueDate,
    fetchedAtUnix = fetchedAtUnix,
)
