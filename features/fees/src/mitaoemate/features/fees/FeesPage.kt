package mitaoemate.features.fees

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpFees
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Fees data source: the bridge record over the page watch
 * (`rememberPage<ErpFees>` → Rust watch row → bridge cache envelope),
 * rendered read-only through the same adapter the demo bundle uses.
 * Fictional demo figures appear only on the explicit demo account
 * (identity first, as the shell judges it — the account can name
 * DEMO2026 before its standing flips; any real identity named
 * anywhere wins over a stale Demo standing); a real account with
 * no cached envelope yet gets the watch's honest Loading/Failed state, never
 * demo data. There is no pay button, link or hand-off here or
 * anywhere downstream: payment happens outside the app.
 */

/** Which bundle feeds the fees screen; see the file doc. */
internal enum class FeesDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional figures are never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account); a signed-out account
 * is Bridge. This one judgement feeds both the data source and,
 * through [FeesData.isDemo], the demo label — the label is never
 * re-judged from the account downstream.
 */
internal fun feesDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): FeesDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) FeesDataSource.DemoBundle else FeesDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

@Composable
fun FeesPage() {
    val account = AppStore.view.account
    when (feesDataSource(account.demo, account.username, LocalUser.current)) {
        // demoFees carries isDemo = true, so the demo label follows
        // this same judgement; the bridge record below isDemo = false.
        FeesDataSource.DemoBundle -> FeesScreen(demoFees)
        FeesDataSource.Bridge -> {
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
