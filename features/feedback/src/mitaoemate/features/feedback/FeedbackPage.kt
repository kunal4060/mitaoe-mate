package mitaoemate.features.feedback

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpFeedback
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Feedback history data source, on the Notices/AdmitCard pattern: the
 * bridge record over the page watch (`rememberPage<ErpFeedback>` →
 * Rust watch row → bridge cache envelope), rendered through the same
 * record the demo bundle uses. Read-only: this page only ever shows
 * the history ERP already holds — there is no submit path, button or
 * form here, and none is added by the screen. Fictional demo rows
 * appear only on the explicit demo account (identity first, as the
 * shell judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing); a real account gets the watch's honest Loading/Failed
 * state until an envelope is cached, never demo data. A
 * synced-but-empty record (no feedback rows yet) reaches the screen's
 * own empty state.
 */

/** Which bundle feeds the feedback screen; see the file doc. */
internal enum class FeedbackDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional rows are never shown to a real student.
 * A signed-out account is Bridge.
 */
internal fun feedbackDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): FeedbackDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) FeedbackDataSource.DemoBundle else FeedbackDataSource.Bridge
}

@Composable
fun FeedbackPage() {
    val account = AppStore.view.account
    when (feedbackDataSource(account.demo, account.username, LocalUser.current)) {
        FeedbackDataSource.DemoBundle -> FeedbackScreen(demoFeedback, isDemo = true)
        FeedbackDataSource.Bridge -> {
            val page = rememberPage<ErpFeedback>(PageId.FEEDBACK)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // FeedbackScreen owns its empty state (a synced
                // record with no rows is the legitimate
                // no-feedback-yet state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                FeedbackScreen(data.toFeedbackRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy, verbatim. The
 * feedback grid's columns are unverified, so every printed field
 * rides through under its own label and [FeedbackRowRecord.status]
 * is copied exactly as lifted by the bridge — never classified,
 * mapped or reworded here.
 */
internal fun ErpFeedback.toFeedbackRecord(): FeedbackRecord = FeedbackRecord(
    rows = rows.map { row ->
        FeedbackRowRecord(
            fields = row.fields.map { field -> FeedbackField(field.label, field.value) },
            status = row.status,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpFeedback`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the Student
 * Feedback Form table's read side. Columns are unverified, so rows
 * are generic label/value fields as printed; there is no field here
 * a submission could ride on.
 */
internal data class FeedbackRecord(
    val rows: List<FeedbackRowRecord>,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One row of [FeedbackRecord] (`ErpRecordRow`). Absent stays absent. */
internal data class FeedbackRowRecord(
    val fields: List<FeedbackField>,
    /**
     * The row's `Status` field lifted out by the bridge, verbatim;
     * null when ERP printed none (or conflicting duplicates). The
     * status field itself also stays in [fields] as printed.
     */
    val status: String?,
)

/** One printed column, verbatim (`ErpLabelValue`). */
internal data class FeedbackField(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
