package mitaoemate.features.examregistration

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpExamRegistration
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Exam registration data source, on the Exams/Admit Card pattern
 * (`ExamsPage.kt` / `AdmitCardPage.kt`): the bridge record over the
 * page watch (`rememberPage<ErpExamRegistration>` → Rust watch row →
 * bridge cache envelope), rendered through the same record the demo
 * bundle uses. Fictional demo rows appear only on the explicit demo
 * account (identity first, as the shell judges it — the account can
 * name DEMO2026 before its standing flips; any real identity named
 * anywhere wins over a stale Demo standing); a real account gets the
 * watch's honest Loading/Failed state until an envelope is cached,
 * never demo data. A synced-but-empty record (no rows printed yet)
 * reaches the screen's own empty state. Read-only: nothing here
 * registers, submits or pays — that stays on the ERP itself.
 */

/** Which bundle feeds the exam registration screen; see the file doc. */
internal enum class ExamRegistrationDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional registration is never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account). A signed-out account
 * is Bridge.
 */
internal fun examRegistrationDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): ExamRegistrationDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) {
        ExamRegistrationDataSource.DemoBundle
    } else {
        ExamRegistrationDataSource.Bridge
    }
}

@Composable
fun ExamRegistrationPage() {
    val account = AppStore.view.account
    when (examRegistrationDataSource(account.demo, account.username, LocalUser.current)) {
        ExamRegistrationDataSource.DemoBundle ->
            ExamRegistrationScreen(demoExamRegistration, isDemo = true)
        ExamRegistrationDataSource.Bridge -> {
            val page = rememberPage<ErpExamRegistration>(PageId.EXAM_REGISTRATION)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // ExamRegistrationScreen owns its empty state (a
                // synced record with no rows is the legitimate
                // nothing-printed-yet state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                ExamRegistrationScreen(data.toExamRegistrationRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy. Nothing is filled
 * in here: an absent semester, session, course field or status
 * stays absent as the parser left it, the status rides verbatim
 * and unclassified, and [ExamRegistrationRecord.registeredCount]
 * is the bridge's derived count, rendered never recomputed.
 */
internal fun ErpExamRegistration.toExamRegistrationRecord(): ExamRegistrationRecord =
    ExamRegistrationRecord(
        semester = semester,
        session = session,
        rows = rows.map { row ->
            ExamRegistrationRowRecord(
                courseCode = row.courseCode,
                courseName = row.courseName,
                semester = row.semester,
                status = row.status,
                extra = row.extra.map { field ->
                    ExamRegistrationExtraField(field.label, field.value)
                },
            )
        },
        registeredCount = registeredCount,
        fetchedAtUnix = fetchedAtUnix,
    )

/**
 * Kotlin-side mirror of the bridge record `ErpExamRegistration`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the
 * Examination → EXAM REGISTRATION grid in ERP order, with the
 * bridge's registered count rendered, never recomputed.
 */
internal data class ExamRegistrationRecord(
    val semester: String?,
    val session: String?,
    val rows: List<ExamRegistrationRowRecord>,
    /** Rows whose printed status is `REGISTERED`, derived by the bridge. */
    val registeredCount: UInt,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/**
 * One row of [ExamRegistrationRecord] (`ErpExamRegistrationRow`).
 * Absent stays absent; [status] is verbatim (`REGISTERED`, …) and
 * unclassified, and columns beyond the named ones ride in [extra]
 * verbatim under their printed headers.
 */
internal data class ExamRegistrationRowRecord(
    val courseCode: String?,
    val courseName: String?,
    val semester: String?,
    val status: String?,
    val extra: List<ExamRegistrationExtraField> = emptyList(),
)

/** One unmapped printed column, verbatim (`ErpLabelValue`). */
internal data class ExamRegistrationExtraField(
    val label: String,
    val value: String,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
