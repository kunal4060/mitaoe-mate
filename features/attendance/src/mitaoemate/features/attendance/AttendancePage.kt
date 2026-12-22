package mitaoemate.features.attendance

import androidx.compose.runtime.Composable
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Attendance data source, prepared for the bridge switch on the
 * Fees/Notices pattern (`FeesPage.kt` / `NoticesPage.kt`): fictional
 * demo figures only on the explicit demo account (standing or
 * identity, as the shell judges it — the account can name DEMO2026
 * before its standing flips); a real account gets bridge data in
 * Loading/Failed/Ready states, never the demo bundle and never the
 * legacy page record.
 *
 * Exact FFI gap (22 Dec 2026): the bridge record exists in Rust —
 * `ErpAttendance` / `ErpAttendanceCourse` in
 * `rust/mmate-core/src/erp_bridge.rs` — but unlike `ErpFees` /
 * `ErpNotices` it has not moved to
 * `rust/mmate-domain/src/erp_pages.rs`, has no
 * `#[cfg_attr(feature = "ffi", boltffi::data)]`, no `PageId` /
 * `PageContent` variant of its own (the existing
 * `PageId.Attendance` still carries the legacy
 * `mitaoemate.core.Attendance`), no watch row reading bridge cache
 * envelopes, and therefore no generated Kotlin type to feed
 * `rememberPage<ErpAttendance>(...)`. The course-history detail is
 * one step further back: there is no bridge record for it at all
 * (no `ErpAttendanceHistory`; docs/DATA-LAYER-BRIDGE.md gap 3).
 *
 * So the seam is: [AttendanceRecord] mirrors the bridge record
 * field for field, [toBridgeRecord] adapts it onto the summary /
 * Absent-OD surface the screen already renders
 * (`AttendanceSummary.kt`), and until the FFI increment lands a
 * real account gets the honest Failed state below instead of demo
 * or legacy data. When it lands, only this file's real branch
 * changes: `rememberPage<ErpAttendance>(PageId.Attendance)` +
 * `PageScaffold` Loading/Failed/Ready + a 1:1 field copy into
 * [AttendanceRecord], exactly as `FeesPage` does.
 */

/** Which bundle feeds the attendance screen; see the file doc. */
internal enum class AttendanceDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 */
internal fun attendanceDataSource(demoStanding: Boolean, username: String?): AttendanceDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        AttendanceDataSource.DemoBundle
    } else {
        AttendanceDataSource.Bridge
    }

/**
 * The real-account state until the FFI record lands: not wired,
 * not retryable (a retry cannot conjure the record), and never
 * demo figures in its place.
 */
internal fun attendanceBridgeProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Attendance isn't wired yet",
    "Your ERP attendance can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "attendance.bridge",
    retryable = false,
    userInitiated = false,
    scope = null,
)

@Composable
fun AttendancePage() {
    val account = AppStore.view.account
    when (attendanceDataSource(account.demo, account.username)) {
        // The demo bundle is legacy-shaped, so the demo account
        // keeps the existing screen (labelled demo data on it).
        AttendanceDataSource.DemoBundle -> AttendanceScreen()
        AttendanceDataSource.Bridge -> PageScaffold<AttendanceRecord>(
            PageState.Failed(attendanceBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * One course's history, same source rule as [AttendancePage]. The
 * bridge has no attendance-history record yet (see the file doc),
 * so a real account gets the same honest Failed state; the guide
 * is static text and stays reachable for everyone.
 */
@Composable
fun AttendanceDetailPage(item: String) {
    val account = AppStore.view.account
    when (attendanceDataSource(account.demo, account.username)) {
        AttendanceDataSource.DemoBundle -> CourseDetail(item)
        AttendanceDataSource.Bridge -> PageScaffold<AttendanceRecord>(
            PageState.Failed(attendanceBridgeProblem()),
            onRefresh = {},
            isEmpty = { false },
            empty = {},
        ) {}
    }
}

/**
 * Kotlin-side mirror of the bridge record `ErpAttendance`
 * (rust/mmate-core/src/erp_bridge.rs), field for field: the ERP
 * summary boxes verbatim (never the sum of the course rows) and
 * the bridge-resolved consistency flag. An absent optional stays
 * null, never 0 and never recomputed.
 */
internal data class AttendanceRecord(
    val semester: String?,
    val session: String?,
    val summaryTotal: UInt,
    val summaryPresent: UInt,
    val summaryAbsent: UInt,
    val summaryOd: UInt,
    /** Overall percent exactly as ERP printed it; null when unprinted. */
    val summaryPercent: Float?,
    val summaryMatchesCourses: Boolean,
    val courses: List<AttendanceCourseRecord>,
    val fetchedAtUnix: ULong,
)

/** One course line of [AttendanceRecord] (`ErpAttendanceCourse`). */
internal data class AttendanceCourseRecord(
    val courseCode: String,
    val courseName: String,
    /** `Theory` / `Lab` / the ERP's verbatim label. */
    val courseType: String,
    val component: String?,
    val facultyName: String?,
    val classesTotal: UInt,
    val classesPresent: UInt,
    val classesAbsent: UInt,
    /** Per-subject OD where the table prints it; null is unknown, never 0. */
    val classesOd: UInt?,
    /** The percent exactly as ERP printed it; the badge figure. */
    val erpPercent: Float?,
    /** App-derived percent, labelled extras only, never the badge. */
    val computedPercent: Float?,
    val countsAddUp: Boolean,
    /** Planner verdicts, withheld (null) while the OD rule is unmeasured. */
    val skippable: UInt?,
    val classesNeeded: UInt?,
)

// Bridge counts are u32; the summary surface renders Int. Clamp,
// never wrap a corrupt huge count into a negative figure.
private fun UInt.toCount(): Int = coerceAtMost(Int.MAX_VALUE.toUInt()).toInt()

/**
 * Bridge record → the summary / Absent-OD surface the screen
 * already renders (`AttendanceSummary.kt`): summary boxes and
 * per-course Absent/OD verbatim, unprinted OD stays null.
 */
internal fun AttendanceRecord.toBridgeRecord(): AttendanceBridgeRecord = AttendanceBridgeRecord(
    summary = AttendanceSummaryRecord(
        total = summaryTotal.toCount(),
        present = summaryPresent.toCount(),
        absent = summaryAbsent.toCount(),
        od = summaryOd.toCount(),
        percent = summaryPercent?.toDouble(),
        matchesCourses = summaryMatchesCourses,
    ),
    courses = courses.map { course ->
        CourseAbsentOdRecord(
            courseCode = course.courseCode,
            courseType = course.courseType,
            absent = course.classesAbsent.toCount(),
            od = course.classesOd?.toCount(),
        )
    },
)
