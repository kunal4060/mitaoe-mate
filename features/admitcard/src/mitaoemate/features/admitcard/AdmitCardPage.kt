package mitaoemate.features.admitcard

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpAdmitCard
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Admit card data source, on the Exams/Fees pattern (`ExamsPage.kt` /
 * `FeesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpAdmitCard>` → Rust watch row → bridge cache
 * envelope), rendered through the same record the demo bundle uses.
 * Fictional demo rows appear only on the explicit demo account
 * (identity first, as the shell judges it — the account can name
 * DEMO2026 before its standing flips; any real identity named
 * anywhere wins over a stale Demo standing); a real account gets
 * the watch's honest Loading/Failed state until an envelope is
 * cached, never demo data. A synced-but-empty record (no card
 * issued yet) reaches the screen's own empty state.
 */

/** Which bundle feeds the admit card screen; see the file doc. */
internal enum class AdmitCardDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional card is never shown to a real student.
 * A signed-out account is Bridge.
 */
internal fun admitCardDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): AdmitCardDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) AdmitCardDataSource.DemoBundle else AdmitCardDataSource.Bridge
}

@Composable
fun AdmitCardPage() {
    val account = AppStore.view.account
    when (admitCardDataSource(account.demo, account.username, LocalUser.current)) {
        AdmitCardDataSource.DemoBundle -> AdmitCardScreen(demoAdmitCard, isDemo = true)
        AdmitCardDataSource.Bridge -> {
            val page = rememberPage<ErpAdmitCard>(PageId.ADMIT_CARD)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // AdmitCardScreen owns its empty state (a synced
                // record with no rows and no download is the
                // legitimate no-card-yet state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                AdmitCardScreen(data.toAdmitCardRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy. Nothing is filled
 * in here: the real ADMIT CARD table prints no Seat No (and no
 * course code) column, so those stay null as the parser left them,
 * and [ErpAdmitCard.downloadAvailable] is only whether the ERP
 * offers the hall-ticket download — no URL exists on the record
 * to store or show.
 */
internal fun ErpAdmitCard.toAdmitCardRecord(): AdmitCardRecord = AdmitCardRecord(
    rows = rows.map { row ->
        AdmitCardRowRecord(
            courseCode = row.courseCode,
            courseName = row.courseName,
            examName = row.examName,
            seatNo = row.seatNo,
            extra = row.extra.map { field -> AdmitExtraField(field.label, field.value) },
        )
    },
    downloadAvailable = downloadAvailable,
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpAdmitCard`
 * (rust/mmate-domain/src/erp_pages.rs), field for field. Rows are
 * the Examination → ADMIT CARD table as verified on the real page
 * (headers Session | Registration Type | Semester | Course | Exam
 * Type | Download): Course/Exam Type are the typed fields, Session
 * / Registration Type / Semester ride verbatim in
 * [AdmitCardRowRecord.extra] under their printed headers, and there
 * is no Seat No column on the real page — [AdmitCardRowRecord.seatNo]
 * stays null there, never invented. [downloadAvailable] is only
 * whether the ERP offers the hall-ticket download; the href is
 * never retained and the document itself is a host download
 * through the session, not parsed here.
 */
internal data class AdmitCardRecord(
    val rows: List<AdmitCardRowRecord>,
    val downloadAvailable: Boolean,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One row of [AdmitCardRecord] (`ErpAdmitCardRow`). Absent stays absent. */
internal data class AdmitCardRowRecord(
    val courseCode: String?,
    val courseName: String?,
    val examName: String?,
    val seatNo: String?,
    val extra: List<AdmitExtraField> = emptyList(),
)

/** One unmapped printed column, verbatim (`ErpLabelValue`). */
internal data class AdmitExtraField(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
