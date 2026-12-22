package mitaoemate.features.exams

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Exams data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo schedule only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpExamSchedule` / `ErpExam` in
 * `rust/mmate-core/src/erp_bridge.rs` — but unlike `ErpFees` /
 * `ErpNotices` it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing `PageId.Exams`
 * still carries the legacy `mitaoemate.core.Exams`), no watch row
 * reading bridge cache envelopes, and therefore no generated
 * Kotlin type to feed `rememberPage<ErpExamSchedule>(...)`.
 *
 * Shape note for the switch: the bridge record has no venue/seat
 * fields to invent, and no semester picker source of its own —
 * [ExamsRecord.semester] is the record's printed semester, not a
 * list to pick from. The improvement-exam write seam
 * (`ImprovementExamSeam.kt`) is untouched by this switch: demo
 * stays disabled unconditionally, and no gateway is wired here.
 *
 * So the seam is: [ExamsRecord] mirrors the bridge record field
 * for field, and until the FFI increment lands a real account
 * gets the honest Failed state below instead of demo or legacy
 * data. When it lands, only this file's real branch changes:
 * `rememberPage<ErpExamSchedule>(PageId.Exams)` + `PageScaffold`
 * Loading/Failed/Ready + a 1:1 field copy into [ExamsRecord],
 * exactly as `FeesPage` does.
 */

/** Which bundle feeds the exams screen; see the file doc. */
internal enum class ExamsDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun examsDataSource(demoStanding: Boolean, username: String?): ExamsDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        ExamsDataSource.DemoBundle
    } else {
        ExamsDataSource.Bridge
    }

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * a demo schedule in its place.
 */
internal fun examsBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Exams aren't wired yet",
    "Your ERP exam schedule can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "exams.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun ExamsPage() {
    val account = AppStore.view.account
    when (examsDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        ExamsDataSource.DemoBundle -> ExamsScreen()
        ExamsDataSource.Bridge -> PageScaffold<ExamsRecord>(
            PageState.Failed(examsBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpExamSchedule`
 * (rust/mmate-core/src/erp_bridge.rs), field for field: sittings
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
