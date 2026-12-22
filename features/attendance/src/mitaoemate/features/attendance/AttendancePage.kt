package mitaoemate.features.attendance

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpAttendance
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Attendance data source, on the Fees/Notices pattern
 * (`FeesPage.kt` / `NoticesPage.kt`): the bridge record over the
 * page watch (`rememberPage<ErpAttendance>` → Rust watch row →
 * bridge cache envelope under the stored current term), rendered
 * through the 1:1 adapter below. Fictional demo figures appear
 * only on the explicit demo account (standing or identity, as the
 * shell judges it — the account can name DEMO2026 before its
 * standing flips), read from its seeded demo-namespace envelope
 * through the same watch and labelled demo data on screen; a real
 * account with no cached envelope yet gets the watch's honest
 * Loading/Failed state, never demo data and never the legacy page
 * record.
 *
 * Shape notes: the summary boxes are ERP's own, never the sum of
 * the course rows; the percent badge is the ERP-printed figure
 * (`erpPercent`), with the app-computed one kept apart; and
 * planner verdicts (`skippable` / `classesNeeded`) stay null
 * while MITAOE's threshold and OD-counting rule are unmeasured —
 * unknown rule means no verdict, and no threshold is hard-coded
 * on this path. The class-by-class history has no bridge record
 * yet, so the detail page is the honest Failed state below.
 */

/** Which bundle feeds the attendance screen; see the file doc. */
internal enum class AttendanceDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real username, and a signed-out account, are Bridge.
 * Both read the watch; this only decides the demo label.
 */
internal fun attendanceDataSource(demoStanding: Boolean, username: String?): AttendanceDataSource =
    if (demoStanding || username?.trim().equals("DEMO2026", ignoreCase = true)) {
        AttendanceDataSource.DemoBundle
    } else {
        AttendanceDataSource.Bridge
    }

@Composable
fun AttendancePage() {
    val account = AppStore.view.account
    val demoAccount = attendanceDataSource(account.demo, account.username) ==
        AttendanceDataSource.DemoBundle
    val page = rememberPage<ErpAttendance>(PageId.Attendance)
    PageScaffold(
        page.state,
        { page.refresh("pull") },
        // AttendanceScreen owns its empty state (a summary with no
        // course rows is still ERP data, and the demo label rides
        // along).
        isEmpty = { false },
        empty = {},
    ) { data ->
        AttendanceScreen(data.toAttendanceRecord(), demo = demoAccount)
    }
}

/**
 * The class-history state until a bridge history record exists:
 * not wired, not retryable (a retry cannot conjure the record),
 * and never demo or legacy figures in its place.
 */
internal fun attendanceHistoryProblem(): Problem = Problem(
    ProblemKind.UNEXPECTED,
    "Class history isn't wired yet",
    "Your per-class attendance history can't be shown in the app yet. Nothing here is demo data — check the ERP for now.",
    "attendance.history",
    retryable = false,
    userInitiated = false,
    scope = null,
)

/**
 * One course's history. The bridge has no attendance-history
 * record yet (see the file doc), so every account gets the same
 * honest Failed state; the guide is static text and stays
 * reachable for everyone.
 */
@Composable
fun AttendanceDetailPage(item: String) {
    PageScaffold<AttendanceRecord>(
        PageState.Failed(attendanceHistoryProblem()),
        onRefresh = {},
        isEmpty = { false },
        empty = {},
    ) {}
}

/** FFI record → display record: a 1:1 field copy, absent stays absent. */
internal fun ErpAttendance.toAttendanceRecord(): AttendanceRecord = AttendanceRecord(
    semester = semester,
    session = session,
    summaryTotal = summaryTotal,
    summaryPresent = summaryPresent,
    summaryAbsent = summaryAbsent,
    summaryOd = summaryOd,
    summaryPercent = summaryPercent,
    summaryMatchesCourses = summaryMatchesCourses,
    courses = courses.map { course ->
        AttendanceCourseRecord(
            courseCode = course.courseCode,
            courseName = course.courseName,
            courseType = course.courseType,
            component = course.component,
            facultyName = course.facultyName,
            classesTotal = course.classesTotal,
            classesPresent = course.classesPresent,
            classesAbsent = course.classesAbsent,
            classesOd = course.classesOd,
            erpPercent = course.erpPercent,
            computedPercent = course.computedPercent,
            countsAddUp = course.countsAddUp,
            skippable = course.skippable,
            classesNeeded = course.classesNeeded,
        )
    },
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpAttendance`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the ERP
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
    /** Planner verdicts, withheld (null) while the rule is unmeasured. */
    val skippable: UInt?,
    val classesNeeded: UInt?,
)

// Bridge counts are u32; the summary surface renders Int. Clamp,
// never wrap a corrupt huge count into a negative figure.
private fun UInt.toCount(): Int = coerceAtMost(Int.MAX_VALUE.toUInt()).toInt()

/**
 * Bridge record → the summary / Absent-OD surface the screen
 * renders (`AttendanceSummary.kt`): summary boxes and per-course
 * Absent/OD verbatim, unprinted OD stays null.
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
