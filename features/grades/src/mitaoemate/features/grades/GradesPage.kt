package mitaoemate.features.grades

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Grades data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo grades only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page records.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpResults` / `ErpResultCourse` / `ErpResultSummary` in
 * `rust/mmate-core/src/erp_bridge.rs` — but unlike `ErpFees` /
 * `ErpNotices` it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing `PageId.Grades`
 * and `PageId.GradeHistory` still carry the legacy
 * `mitaoemate.core.Grades` / `GradeHistory`), no watch row reading
 * bridge cache envelopes, and therefore no generated Kotlin type
 * to feed `rememberPage<ErpResults>(...)`.
 *
 * Shape notes for the switch: the real Result Details tab prints
 * per-semester summary rows ([GradesSummaryRecord]), not per-course
 * rows — [GradesRecord.courses] is the legacy/mock shape and may
 * legitimately arrive empty beside real summaries. SGPA/CGPA are
 * the ERP's printed figures, never recomputed; the planner view
 * has no bridge source at all and must not be fed from this
 * record by derivation. [GradesRecord.schemaVerified] false is
 * the bridge's own provisional-schema flag, rendered as-is.
 *
 * So the seam is: [GradesRecord] mirrors the bridge record field
 * for field, and until the FFI increment lands a real account
 * gets the honest Failed state below instead of demo or legacy
 * data. When it lands, only this file's real branch changes:
 * `rememberPage<ErpResults>(PageId.Grades)` + `PageScaffold`
 * Loading/Failed/Ready + a 1:1 field copy into [GradesRecord],
 * exactly as `FeesPage` does.
 */

/** Which bundle feeds the grades screen; see the file doc. */
internal enum class GradesDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun gradesDataSource(demoStanding: Boolean, username: String?): GradesDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        GradesDataSource.DemoBundle
    } else {
        GradesDataSource.Bridge
    }

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * demo grades in its place.
 */
internal fun gradesBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Grades aren't wired yet",
    "Your ERP results can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "grades.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun GradesPage() {
    val account = AppStore.view.account
    when (gradesDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        GradesDataSource.DemoBundle -> GradesScreen()
        GradesDataSource.Bridge -> PageScaffold<GradesRecord>(
            PageState.Failed(gradesBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpResults`
 * (rust/mmate-core/src/erp_bridge.rs), field for field. Empty
 * (nothing published) is legitimate: [isPublished] false, totals
 * null, never invented zeros.
 */
internal data class GradesRecord(
    val semester: String?,
    val session: String?,
    val courses: List<GradesCourseRecord>,
    val summaries: List<GradesSummaryRecord>,
    /** ERP-printed figures, mirrored from the last summary row. */
    val sgpa: Float?,
    val cgpa: Float?,
    val isPublished: Boolean,
    /** Only when every course printed credits; otherwise null. */
    val totalCredits: Float?,
    /** The bridge's provisional-schema flag, verbatim. */
    val schemaVerified: Boolean,
    val fetchedAtUnix: ULong,
)

/** One course line of [GradesRecord] (`ErpResultCourse`). */
internal data class GradesCourseRecord(
    val courseCode: String,
    val courseName: String?,
    val credits: Float?,
    val grade: String?,
    val gradePoints: Float?,
    val totalMarks: Float?,
)

/**
 * One per-semester summary row as Result Details prints it
 * (`ErpResultSummary`): registered and earned credits stay
 * separate, absent stays null, never zero.
 */
internal data class GradesSummaryRecord(
    val session: String?,
    val section: String?,
    val registeredCourses: UInt?,
    val failedCourses: UInt?,
    val registeredCredits: Float?,
    val earnedCredits: Float?,
    val sgpa: Float?,
    val cgpa: Float?,
    val resultDate: String?,
)
