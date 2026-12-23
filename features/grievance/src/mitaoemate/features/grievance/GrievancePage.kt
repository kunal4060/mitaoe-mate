package mitaoemate.features.grievance

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpGrievanceHistory
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Grievance history data source, on the AdmitCard/Notices pattern:
 * the bridge record over the page watch
 * (`rememberPage<ErpGrievanceHistory>` → Rust watch row → bridge
 * cache envelope), rendered through the same record the demo
 * bundle uses. Read-only: filing a grievance is a write action
 * with no field on the record and no path here. Fictional demo
 * rows appear only on the explicit demo account (identity first,
 * as the shell judges it — the account can name DEMO2026 before
 * its standing flips; any real identity named anywhere wins over
 * a stale Demo standing); a real account gets the watch's honest
 * Loading/Failed state until an envelope is cached, never demo
 * data. A synced-but-empty history (nothing filed) is legitimate
 * and reaches the screen's own empty state.
 */

/** Which bundle feeds the grievance screen; see the file doc. */
internal enum class GrievanceDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional history is never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun grievanceDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): GrievanceDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) GrievanceDataSource.DemoBundle else GrievanceDataSource.Bridge
}

@Composable
fun GrievancePage() {
    val account = AppStore.view.account
    when (grievanceDataSource(account.demo, account.username, LocalUser.current)) {
        GrievanceDataSource.DemoBundle -> GrievanceScreen(demoGrievanceHistory, isDemo = true)
        GrievanceDataSource.Bridge -> {
            val page = rememberPage<ErpGrievanceHistory>(PageId.GRIEVANCE_HISTORY)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // GrievanceScreen owns its empty state (a synced
                // record with no history rows is the legitimate
                // nothing-filed state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                GrievanceScreen(data.toGrievanceRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 verbatim field copy.
 * Columns are unverified beyond the form+history existing, so
 * every printed column rides in [GrievanceRowRecord.fields] under
 * its printed header and [GrievanceRowRecord.status] is the
 * status exactly as printed — never classified, mapped or
 * filled in here. Absent stays absent.
 */
internal fun ErpGrievanceHistory.toGrievanceRecord(): GrievanceRecord = GrievanceRecord(
    history = history.map { row ->
        GrievanceRowRecord(
            fields = row.fields.map { field -> GrievanceField(field.label, field.value) },
            status = row.status,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpGrievanceHistory`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the
 * Grievance Redressal history rows as generic printed columns
 * with the status lifted out. Empty is legitimate (nothing
 * filed). There is deliberately no filing field: submitting a
 * grievance is a write action this record cannot express.
 */
internal data class GrievanceRecord(
    val history: List<GrievanceRowRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One row of [GrievanceRecord] (`ErpRecordRow`). Absent stays absent. */
internal data class GrievanceRowRecord(
    val fields: List<GrievanceField>,
    /** Status exactly as ERP printed it, unclassified; null when none printed. */
    val status: String?,
)

/** One printed column, verbatim (`ErpLabelValue`). */
internal data class GrievanceField(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
