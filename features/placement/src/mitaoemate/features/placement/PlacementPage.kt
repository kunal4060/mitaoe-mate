package mitaoemate.features.placement

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpPlacements
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Placement data source, on the AdmitCard/Notices pattern: the bridge
 * record over the page watch (`rememberPage<ErpPlacements>` → Rust
 * watch row → bridge cache envelope), rendered through the same
 * record the demo bundle uses. Fictional demo drives appear only on
 * the explicit demo account (identity first, as the shell judges it —
 * the account can name DEMO2026 before its standing flips; any real
 * identity named anywhere wins over a stale Demo standing); a real
 * account gets the watch's honest Loading/Failed state until an
 * envelope is cached, never demo data. A synced-but-empty record (no
 * drives scheduled yet) reaches the screen's own empty state.
 */

/** Which bundle feeds the placement screen; see the file doc. */
internal enum class PlacementDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so fictional drives are never shown to a real student.
 * A signed-out account is Bridge.
 */
internal fun placementDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): PlacementDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) PlacementDataSource.DemoBundle else PlacementDataSource.Bridge
}

@Composable
fun PlacementPage() {
    val account = AppStore.view.account
    when (placementDataSource(account.demo, account.username, LocalUser.current)) {
        PlacementDataSource.DemoBundle -> PlacementScreen(demoPlacements, isDemo = true)
        PlacementDataSource.Bridge -> {
            val page = rememberPage<ErpPlacements>(PageId.PLACEMENT)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // PlacementScreen owns its empty state (a synced
                // record with no drives is the legitimate
                // no-drives-scheduled state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                PlacementScreen(data.toPlacementsRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy, in the bridge's own
 * order (by date, undated last). Nothing is filled in or coerced
 * here: salary stays the verbatim text ERP printed (a range or LPA
 * figure), never parsed into a number, and a field ERP did not print
 * stays null.
 */
internal fun ErpPlacements.toPlacementsRecord(): PlacementsRecord = PlacementsRecord(
    drives = drives.map { drive ->
        PlacementDriveRecord(
            company = drive.company,
            date = drive.date,
            salary = drive.salary,
            eligibility = drive.eligibility,
            degreeBranch = drive.degreeBranch,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpPlacements`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the ERP's
 * Placement Scheduled drives as printed, ordered by the bridge
 * converter (by date, undated last). Salary is verbatim text, never
 * a number; absent fields stay absent, never invented.
 */
internal data class PlacementsRecord(
    val drives: List<PlacementDriveRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One drive of [PlacementsRecord] (`ErpPlacementDrive`). Absent stays absent. */
internal data class PlacementDriveRecord(
    val company: String,
    /** ISO date `YYYY-MM-DD` when parseable, else raw ERP text. */
    val date: String?,
    /** Verbatim ERP text (range or LPA figure), never coerced. */
    val salary: String?,
    val eligibility: String?,
    /** Degree&Branch column, verbatim. */
    val degreeBranch: String?,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
