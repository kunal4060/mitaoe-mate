package mitaoemate.features.od

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.Lucide
import mitaoemate.core.ErpOdRecords
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.Space

/**
 * OD records data source, on the Exams/Fees/Notices pattern: the
 * bridge record over the page watch
 * (`rememberPage<ErpOdRecords>(PageId.OD_RECORDS)` → Rust watch row
 * → bridge cache envelope), rendered through the same record the
 * demo bundle uses. Fictional demo records appear only on the
 * explicit demo account (identity first, as the shell judges it —
 * the account can name DEMO2026 before its standing flips, and any
 * real identity named anywhere wins over a stale Demo standing); a
 * real account gets the watch's honest Loading/Failed state or its
 * own ERP records, never demo data.
 *
 * Read display only: applying for OD is a separate write seam
 * (OdApplySchema.kt / OdApplyFormScreen.kt) and stays disabled —
 * see [OD_APPLY_ENABLED]. No submit path is wired here, and no
 * payment surface exists on this screen or downstream of it.
 * Status is carried and shown verbatim, unclassified: the ERP's
 * status vocabulary is unverified, so no approved/pending verdict
 * is derived from it anywhere in this feature.
 */

/** Which bundle feeds the OD screens; see the file doc. */
internal enum class OdDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so fictional records are never shown to a real student.
 * A signed-out account is Bridge.
 */
internal fun odDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): OdDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) OdDataSource.DemoBundle else OdDataSource.Bridge
}

@Composable
fun OdPage() {
    val account = AppStore.view.account
    when (odDataSource(account.demo, account.username, LocalUser.current)) {
        OdDataSource.DemoBundle -> OdScreen(demoOdRecords, isDemo = true)
        OdDataSource.Bridge -> {
            val page = rememberPage<ErpOdRecords>(PageId.OD_RECORDS)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // OdScreen owns its empty state (a synced page with no
                // records is data: "No OD records in ERP").
                isEmpty = { false },
                empty = {},
            ) { data ->
                OdScreen(data.toOdRecordsRecord(), isDemo = false)
            }
        }
    }
}

/** One OD record, routed by the id the list handed out (see OdModel.kt). */
@Composable
fun OdDetailPage(item: String) {
    val account = AppStore.view.account
    when (odDataSource(account.demo, account.username, LocalUser.current)) {
        OdDataSource.DemoBundle -> {
            val record = demoOdRecords.records.visibleOdRecords()
                .firstOrNull { it.routeId == item }
            if (record == null) {
                OdEmptyState(
                    title = "OD record not found",
                    message = null,
                    tag = "od.detail.empty",
                )
            } else {
                OdDetailScreen(record, isDemo = true)
            }
        }
        OdDataSource.Bridge -> {
            // Same watch as the list: the detail resolves [item]
            // against the synced bridge record, so a real account
            // never resolves a demo record id into fictional data.
            val page = rememberPage<ErpOdRecords>(PageId.OD_RECORDS)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                isEmpty = { false },
                empty = {},
            ) { data ->
                val record = data.toOdRecordsRecord().records.visibleOdRecords()
                    .firstOrNull { it.routeId == item }
                if (record == null) {
                    OdEmptyState(
                        title = "OD record not found",
                        message = "This record isn't in the OD records synced from ERP.",
                        tag = "od.detail.empty",
                    )
                } else {
                    OdDetailScreen(record, isDemo = false)
                }
            }
        }
    }
}

@Composable
private fun OdEmptyState(title: String, message: String?, tag: String) {
    // Scrollable with the list's bottom padding: at large font scales
    // the empty state is taller than the space above the floating
    // nav bar, and a plain Column clipped its message.
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState())
            .padding(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        EmptyView(Lucide.CalendarCheck, title, Modifier.testTag(tag), message = message)
    }
}

/**
 * FFI record → display record: a 1:1 field copy. Absent stays
 * absent, `extra` rides verbatim under its printed headers, and
 * status is copied exactly as printed — never renamed, classified
 * or given a meaning the ERP did not state.
 */
internal fun ErpOdRecords.toOdRecordsRecord(): OdRecordsRecord = OdRecordsRecord(
    records = records.map { record ->
        OdRecord(
            id = record.id,
            fromDate = record.fromDate,
            toDate = record.toDate,
            reason = record.reason,
            status = record.status,
            extra = record.extra.map { field ->
                OdExtraField(label = field.label, value = field.value)
            },
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpOdRecords`
 * (rust/mmate-domain/src/erp_pages.rs), field for field, so the
 * demo bundle and the ERP record render through the same path.
 * The read side only: submitting the OD Apply form is a separate
 * user-confirmed write, never a sync step.
 */
internal data class OdRecordsRecord(
    val records: List<OdRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/**
 * One OD record as the ERP record table prints it. Every typed
 * column is optional — columns beyond Status were never verified
 * against a populated table, so an absent column stays null, never
 * invented, and unmapped columns ride verbatim in [extra]. There is
 * no typed type/days/applied-on/semester field: if the ERP prints
 * them, they arrive in [extra] under their printed headers.
 */
internal data class OdRecord(
    val id: String?,
    /** ISO date `YYYY-MM-DD` when parseable, else raw ERP text. */
    val fromDate: String?,
    val toDate: String?,
    val reason: String?,
    /** Status verbatim as the record table prints it; unclassified. */
    val status: String?,
    val extra: List<OdExtraField> = emptyList(),
)

/** One unmapped printed column, verbatim (`ErpLabelValue`). */
internal data class OdExtraField(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
