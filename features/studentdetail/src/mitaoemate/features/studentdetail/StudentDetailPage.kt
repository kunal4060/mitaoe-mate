package mitaoemate.features.studentdetail

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpStudentDetail
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Student detail data source, on the AdmitCard pattern
 * (`AdmitCardPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpStudentDetail>` → Rust watch row → bridge cache
 * envelope), rendered through the same record the demo bundle uses.
 * Fictional demo sections appear only on the explicit demo account
 * (identity first, as the shell judges it — the account can name
 * DEMO2026 before its standing flips; any real identity named
 * anywhere wins over a stale Demo standing); a real account gets
 * the watch's honest Loading/Failed state until an envelope is
 * cached, never demo data. A synced-but-empty record (no sections
 * printed yet) reaches the screen's own empty state.
 *
 * Privacy: this is the signed-in student's own identity record and
 * nothing else — the watch is account-bound in Rust, the cache
 * stays on-device, and the screen offers no share/export action.
 * Field values are never logged here; the screen reports section
 * and field counts only.
 */

/** Which bundle feeds the student detail screen; see the file doc. */
internal enum class StudentDetailDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional detail is never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun studentDetailDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): StudentDetailDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) StudentDetailDataSource.DemoBundle else StudentDetailDataSource.Bridge
}

@Composable
fun StudentDetailPage() {
    val account = AppStore.view.account
    when (studentDetailDataSource(account.demo, account.username, LocalUser.current)) {
        StudentDetailDataSource.DemoBundle -> StudentDetailScreen(demoStudentDetail, isDemo = true)
        StudentDetailDataSource.Bridge -> {
            val page = rememberPage<ErpStudentDetail>(PageId.STUDENT_DETAIL)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // StudentDetailScreen owns its empty state (a synced
                // record with no sections yet is the legitimate
                // nothing-printed state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                StudentDetailScreen(data.toStudentDetailRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy. Sections and
 * their label/value fields ride verbatim in printed order; nothing
 * is renamed, dropped, filled in or derived here, and no field
 * exists on either side beyond what the ERP printed.
 */
internal fun ErpStudentDetail.toStudentDetailRecord(): StudentDetailRecord = StudentDetailRecord(
    sections = sections.map { section ->
        StudentDetailSectionRecord(
            title = section.title,
            fields = section.fields.map { field ->
                StudentDetailFieldRecord(label = field.label, value = field.value)
            },
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpStudentDetail`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the
 * Student Complete Detail identity tabs (Student Info, Personal,
 * Address, Qualification) as generic sections, ready to render —
 * all data, no invented columns.
 */
internal data class StudentDetailRecord(
    val sections: List<StudentDetailSectionRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One titled block of label/value fields (`ErpDetailSection`), as printed. */
internal data class StudentDetailSectionRecord(
    val title: String,
    val fields: List<StudentDetailFieldRecord>,
)

/** One printed label/value field, verbatim (`ErpLabelValue`). */
internal data class StudentDetailFieldRecord(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
