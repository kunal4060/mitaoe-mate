package mitaoemate.features.assignments

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpAssignments
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Assignments data source, on the Fees/Notices pattern
 * (`FeesPage.kt` / `NoticesPage.kt`): the bridge record over the
 * page watch (`rememberPage<ErpAssignments>` → Rust watch row →
 * bridge cache envelope), rendered through the same record the
 * demo bundle uses. The fictional demo count appears only on the
 * explicit demo account (standing or identity, as the shell
 * judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing); a real account gets the bridge state, never demo
 * data, and with no cached envelope yet the watch's honest
 * Loading/Failed state.
 */

/** Which bundle feeds the assignments screen; see the file doc. */
internal enum class AssignmentsDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional count is never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun assignmentsDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): AssignmentsDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) AssignmentsDataSource.DemoBundle else AssignmentsDataSource.Bridge
}

@Composable
fun AssignmentsPage() {
    val account = AppStore.view.account
    when (assignmentsDataSource(account.demo, account.username, LocalUser.current)) {
        // isDemo follows this same judgement: the demo bundle is
        // labelled, the bridge record below never is.
        AssignmentsDataSource.DemoBundle -> AssignmentsScreen(demoAssignments, isDemo = true)
        AssignmentsDataSource.Bridge -> AssignmentsBridgeContent()
    }
}

/**
 * Real-account branch: the bridge record over the page watch.
 * The screen owns every count state — a printed 0 is data and a
 * null count is unknown, both rendered by [AssignmentsScreen] —
 * so the scaffold's empty state never replaces a fetched record.
 */
@Composable
private fun AssignmentsBridgeContent() {
    val page = rememberPage<ErpAssignments>(PageId.ASSIGNMENTS)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        isEmpty = { false },
        empty = {},
    ) { data ->
        AssignmentsScreen(data.toAssignmentsRecord(), isDemo = false)
    }
}

/** FFI record → display record: a 1:1 field copy, count verbatim. */
internal fun ErpAssignments.toAssignmentsRecord(): AssignmentsRecord = AssignmentsRecord(
    count = count,
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpAssignments`
 * (rust/mmate-domain/src/erp_pages.rs), field for field. Recon
 * verified a **count** on the dashboard only (real dashboard
 * prints `Assignments 0`, 22 Dec 2026); the detail behind it
 * (subjects, due dates, submission state) and even the count's
 * meaning (pending vs total) are unverified, so no detail fields
 * exist and the screen never labels the count pending/due/total.
 * [count] null is unknown — absent, blank or conflicting on the
 * dashboard — never silently zeroed; a printed 0 is data.
 */
internal data class AssignmentsRecord(
    val count: UInt?,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
