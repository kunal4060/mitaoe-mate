package mitaoemate.features.exams

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpExamSchedule
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Exams data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpExamSchedule>` → Rust watch row → bridge cache
 * envelope under the stored current term), rendered through the
 * same record the demo bundle uses. Fictional demo sittings appear
 * only on the explicit demo account (identity first, as the shell
 * judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing); a real account with no cached envelope yet gets
 * the watch's honest Loading/Failed state, never demo data and
 * never the legacy page record.
 *
 * Shape notes: the bridge record has no venue/seat fields to
 * invent, and no semester picker source of its own —
 * [ExamsRecord.semester] is the record's printed semester, not a
 * list to pick from. The improvement-exam write seam
 * (`ImprovementExamSeam.kt`) is untouched by this switch: demo
 * stays disabled unconditionally, and no gateway is wired here.
 */

/** Which bundle feeds the exams screen; see the file doc. */
internal enum class ExamsDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional sittings are never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account); a signed-out account
 * is Bridge. This one judgement feeds the data source and,
 * through `isDemo`, both the demo label and the demo-disabled
 * improvement-exam entry — neither is re-judged downstream.
 */
internal fun examsDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): ExamsDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) ExamsDataSource.DemoBundle else ExamsDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

@Composable
fun ExamsPage() {
    val account = AppStore.view.account
    when (examsDataSource(account.demo, account.username, LocalUser.current)) {
        // isDemo follows this same judgement: the demo bundle is
        // labelled (and demo-disabled), the bridge record never is.
        ExamsDataSource.DemoBundle -> ExamsScreen(demoExams, isDemo = true)
        ExamsDataSource.Bridge -> {
            val page = rememberPage<ErpExamSchedule>(PageId.EXAMS)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // ExamsScreen owns its empty state.
                isEmpty = { false },
                empty = {},
            ) { data ->
                ExamsScreen(data.toExamsRecord(), isDemo = false)
            }
        }
    }
}

/** FFI record → display record: a 1:1 field copy. */
internal fun ErpExamSchedule.toExamsRecord(): ExamsRecord = ExamsRecord(
    semester = semester,
    exams = exams.map { exam ->
        ExamRecord(
            date = exam.date,
            slotLabel = exam.slotLabel,
            startMin = exam.startMin,
            endMin = exam.endMin,
            courseCode = exam.courseCode,
            courseName = exam.courseName,
            semester = exam.semester,
            registrationKind = exam.registrationKind,
            isBacklog = exam.isBacklog,
        )
    },
    regularCount = regularCount,
    backlogCount = backlogCount,
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpExamSchedule`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: sittings
 * ordered date→start by the bridge, with its regular/backlog
 * counts rendered, never recomputed.
 */
internal data class ExamsRecord(
    val semester: String?,
    val exams: List<ExamRecord>,
    val regularCount: UInt,
    val backlogCount: UInt,
    val fetchedAtUnix: ULong,
)

/** One sitting of [ExamsRecord] (`ErpExam`). No venue/seat exists. */
internal data class ExamRecord(
    val date: String,
    val slotLabel: String,
    /** Minutes from midnight; null when the slot label carries no time. */
    val startMin: UShort?,
    val endMin: UShort?,
    val courseCode: String,
    val courseName: String?,
    val semester: String?,
    val registrationKind: String,
    val isBacklog: Boolean,
)
