package mitaoemate.features.marks

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Marks data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo marks only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact FFI gap (22 Dec 2026): the bridge records exist in Rust —
 * `ErpInternalMarks` / `ErpInternalMarksCourse` /
 * `ErpInternalMarkComponent`, plus the per-course popup
 * `ErpInternalMarksDetail`, in `rust/mmate-core/src/erp_bridge.rs`
 * — but unlike `ErpFees` / `ErpNotices` they have not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, have no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of their own (the existing `PageId.Marks`
 * still carries the legacy `mitaoemate.core.Marks`), no watch row
 * reading bridge cache envelopes, and therefore no generated
 * Kotlin type to feed `rememberPage<ErpInternalMarks>(...)`.
 *
 * Shape note for the switch: the real Internal Marks tab prints
 * obtained only, no maximum — [MarksCourseRecord.percentOfDeclaredMax]
 * stays null until a detail popup prints maxima, and an undeclared
 * component's obtained is null, never 0. The legacy screen's
 * theory/lab split has no bridge field either; do not derive it
 * from the course code.
 *
 * So the seam is: [MarksRecord] / [MarksDetailRecord] mirror the
 * bridge records field for field, and until the FFI increment
 * lands a real account gets the honest Failed state below instead
 * of demo or legacy data. When it lands, only this file's real
 * branch changes: `rememberPage<ErpInternalMarks>(PageId.Marks)` +
 * `PageScaffold` Loading/Failed/Ready + a 1:1 field copy into
 * [MarksRecord], exactly as `FeesPage` does.
 */

/** Which bundle feeds the marks screen; see the file doc. */
internal enum class MarksDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun marksDataSource(demoStanding: Boolean, username: String?): MarksDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        MarksDataSource.DemoBundle
    } else {
        MarksDataSource.Bridge
    }

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * demo marks in its place.
 */
internal fun marksBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Marks aren't wired yet",
    "Your ERP marks can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "marks.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun MarksPage() {
    val account = AppStore.view.account
    when (marksDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        MarksDataSource.DemoBundle -> MarksScreen()
        MarksDataSource.Bridge -> PageScaffold<MarksRecord>(
            PageState.Failed(marksBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpInternalMarks`
 * (rust/mmate-core/src/erp_bridge.rs), field for field, ERP course
 * order kept. An absent optional stays null, never 0.
 */
internal data class MarksRecord(
    val semester: String?,
    val session: String?,
    val courses: List<MarksCourseRecord>,
    val fetchedAtUnix: ULong,
)

/** One course line of [MarksRecord] (`ErpInternalMarksCourse`). */
internal data class MarksCourseRecord(
    val courseCode: String,
    val courseName: String?,
    /** The tab's own printed obtained figure; null when unprinted. */
    val obtained: Float?,
    /** Present only once the detail popup has been fetched and joined. */
    val components: List<MarksComponentRecord>,
    /** Sum over declared components only; null when nothing is declared. */
    val obtainedTotal: Float?,
    val declaredCount: UInt,
    val componentCount: UInt,
    /** Withheld (null) while any declared maximum is unprinted. */
    val percentOfDeclaredMax: Float?,
)

/** One component of a course (`ErpInternalMarkComponent`). */
internal data class MarksComponentRecord(
    val assessmentType: String,
    /** Null is "not yet declared", never 0. */
    val obtained: Float?,
    val max: Float?,
    val isDeclared: Boolean,
)

/**
 * Mirror of the detail popup record `ErpInternalMarksDetail`, one
 * course at a time; same absent-stays-absent rule as [MarksRecord].
 */
internal data class MarksDetailRecord(
    val courseCode: String,
    val courseName: String?,
    val components: List<MarksComponentRecord>,
    val obtainedTotal: Float?,
    val declaredCount: UInt,
    val componentCount: UInt,
    val percentOfDeclaredMax: Float?,
    val fetchedAtUnix: ULong,
)
