package mitaoemate.features.attendance

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import mitaoemate.core.ErpAttendance
import mitaoemate.core.ErpAttendanceDetail
import mitaoemate.core.ErpAttendanceStatus
import mitaoemate.core.PageActivity
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.PageState
import mitaoemate.data.Problem
import mitaoemate.data.ProblemKind
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold
import mitaoemate.ui.SkeletonList
import mitaoemate.ui.Space
import mitaoemate.ui.TermLoadingLine
import mitaoemate.ui.appStrings
import mitaoemate.ui.termUnknownState

/**
 * Attendance data source, on the Fees/Notices pattern
 * (`FeesPage.kt` / `NoticesPage.kt`): the bridge record over the
 * page watch (`rememberPage<ErpAttendance>` → Rust watch row →
 * bridge cache envelope under the stored current term), rendered
 * through the 1:1 adapter below. Fictional demo figures appear
 * only on the explicit demo account (identity first, as the shell
 * judges it — the account can name DEMO2026 before its standing
 * flips; any real identity named anywhere wins over a stale Demo
 * standing), read from its seeded demo-namespace envelope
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
 * on this path. One course's class-by-class history is the
 * detail page below: the same watch pattern over
 * `ErpAttendanceDetail`, keyed by the raw course code.
 *
 * Semester choice is per-page, as in the ERP (no global picker):
 * the screen's semester row is local to Attendance and currently
 * current-only/disabled, because the attendance request builder
 * cannot yet ask the ERP for an earlier semester — see
 * `AttendanceSemester.kt`. Nothing here reads or moves any
 * app-wide semester pick for the choice itself.
 */

/** Which bundle feeds the attendance screen; see the file doc. */
internal enum class AttendanceDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional figures are never shown to a real
 * student. Standing decides only when nobody is named (null/blank
 * is transition noise, not a real account); a signed-out account
 * is Bridge. Both read the watch; this judgement is what drives
 * the demo label.
 */
internal fun attendanceDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): AttendanceDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) AttendanceDataSource.DemoBundle else AttendanceDataSource.Bridge
}

private const val DEMO_USERNAME = "DEMO2026"

@Composable
fun AttendancePage() {
    val account = AppStore.view.account
    val demoAccount = attendanceDataSource(account.demo, account.username, LocalUser.current) ==
        AttendanceDataSource.DemoBundle
    val page = rememberPage<ErpAttendance>(PageId.ATTENDANCE)
    PageScaffold(
        // Term undiscovered degrades in place (inline retry), never a
        // choose-a-semester gate: attendance opens on the ERP's
        // current semester, and its per-page selector above is local
        // to this screen (design TermState.kt).
        termUnknownState(page.state, appStrings),
        { page.refresh("pull") },
        // AttendanceScreen owns its empty state (a summary with no
        // course rows is still ERP data, and the demo label rides
        // along).
        isEmpty = { false },
        empty = {},
        loading = { Column { TermLoadingLine(); SkeletonList(Modifier.padding(Space.page)) } },
    ) { data ->
        AttendanceScreen(data.toAttendanceRecord(), demo = demoAccount)
    }
}

/**
 * Honest remap for a class-history problem, wherever the watch
 * surfaces it ([attendanceDetailState]). The ERP popup's
 * postback mechanics are unverified, so until that fetch is
 * captured only an already-stored envelope (or a seeded demo one)
 * can answer; where nothing can, the watch fails UNEXPECTED.
 * That one kind becomes the plain not-available state — not
 * retryable, because a retry cannot conjure the record, and with
 * demo/real copy kept apart so neither account is told the
 * other's story. Every other kind passes through untouched: a
 * SIGN_IN_NEEDED (or offline, or ERP-down) failure is never
 * masked as "not available yet", because signing in (or waiting)
 * is exactly what would fix it.
 */
internal fun attendanceDetailProblem(problem: Problem, demo: Boolean): Problem =
    if (problem.kind != ProblemKind.UNEXPECTED) {
        problem
    } else {
        problem.copy(
            title = "Class history isn't available yet",
            message = if (demo) {
                "The demo data has no class-by-class history for this course yet. " +
                    "Nothing here is your ERP data."
            } else {
                "Your per-class attendance history can't be shown in the app yet. " +
                    "Nothing here is demo data — check the ERP for now."
            },
            retryable = false,
        )
    }

/**
 * [attendanceDetailProblem] over the whole watch state, so the
 * remap reaches every problem `PageScaffold` can surface: the
 * full-screen [PageState.Failed] when nothing is cached, and the
 * stale-refresh toast when a cached envelope kept the history on
 * screen ([PageState.Ready] + [PageActivity.Stale] after a pull
 * whose fetch the transport still refuses). Without the stale
 * arm that toast kept the raw generic UNEXPECTED copy and its
 * retry action, though the history rendered and a retry cannot
 * conjure a fresher one. Data, counts and `updatedAt` ride
 * through verbatim; only the problem is rewritten, and a problem
 * the remap leaves alone (every kind but UNEXPECTED) keeps the
 * state itself untouched.
 */
internal fun attendanceDetailState(
    state: PageState<ErpAttendanceDetail>,
    demo: Boolean,
): PageState<ErpAttendanceDetail> = when (state) {
    is PageState.Failed ->
        PageState.Failed(attendanceDetailProblem(state.problem, demo))
    is PageState.Ready -> {
        val activity = state.activity
        if (activity is PageActivity.Stale) {
            val problem = attendanceDetailProblem(activity.problem, demo)
            if (problem === activity.problem) {
                state
            } else {
                state.copy(activity = PageActivity.Stale(problem))
            }
        } else {
            state
        }
    }
    is PageState.Loading -> state
}

/**
 * One course's class-by-class history, on the same source rule as
 * [AttendancePage]: identity-first demo judgement
 * ([attendanceDataSource]) drives the demo label, and both
 * accounts read the watch — `ATTENDANCE_DETAIL` keyed by [item],
 * the raw ERP course code the course row opened with, no prefix.
 * A real account with no envelope yet gets the watch's honest
 * Loading/Failed state, never demo or legacy figures; with a
 * cached envelope the history renders and a failed pull lands
 * Ready+Stale. Either way an UNEXPECTED problem is remapped by
 * [attendanceDetailState] before `PageScaffold` shows it; the
 * guide is static text and stays reachable for everyone.
 */
@Composable
fun AttendanceDetailPage(item: String) {
    val account = AppStore.view.account
    val demoAccount = attendanceDataSource(account.demo, account.username, LocalUser.current) ==
        AttendanceDataSource.DemoBundle
    val page = rememberPage<ErpAttendanceDetail>(PageId.ATTENDANCE_DETAIL, item)
    val state = termUnknownState(attendanceDetailState(page.state, demoAccount), appStrings)
    PageScaffold(
        state,
        { page.refresh("pull") },
        // AttendanceDetailScreen owns its empty state (a history
        // with no entries still shows its header, counts and the
        // demo label).
        isEmpty = { false },
        empty = {},
    ) { data ->
        AttendanceDetailScreen(data.toAttendanceDetailRecord(), demo = demoAccount)
    }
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

/**
 * One class-history status, classified from the ERP's printed
 * label. [Other] is a printed label the ERP did not define as
 * present/absent/OD (leave, holiday, …): it rides verbatim in
 * [AttendanceDetailEntryRecord.label] and is never guessed into
 * a known status.
 */
internal enum class AttendanceDetailStatus { Present, Absent, Od, Other }

/**
 * One date-wise class-history row of [AttendanceDetailRecord]
 * (`ErpAttendanceDetailEntry`). [date] is ISO `YYYY-MM-DD` when
 * parseable, else the raw ERP text — rendered verbatim either
 * way. [slot] / [sessionType] are the popup's Slot+type cell
 * verbatim, null when the ERP printed none, never invented.
 * [label] is the ERP's own status label verbatim, null when
 * unprinted (the screen then falls back to the canonical word
 * for [status]).
 */
internal data class AttendanceDetailEntryRecord(
    val date: String,
    val slot: String?,
    val sessionType: String?,
    val status: AttendanceDetailStatus,
    val label: String?,
)

/**
 * Kotlin-side mirror of the bridge record `ErpAttendanceDetail`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: entries
 * in the ERP's printed order, duplicate rows included, and the
 * bridge-derived `*Count` figures as given — never recounted
 * here, and no percent, streak or planner verdict is derived
 * from them. An absent optional stays null.
 */
internal data class AttendanceDetailRecord(
    val courseCode: String,
    /** Null when the popup printed no course name. */
    val courseName: String?,
    val entries: List<AttendanceDetailEntryRecord>,
    val presentCount: UInt,
    val absentCount: UInt,
    val odCount: UInt,
    val otherCount: UInt,
    val fetchedAtUnix: ULong,
)

/** FFI record → display record: a 1:1 field copy, absent stays absent. */
internal fun ErpAttendanceDetail.toAttendanceDetailRecord(): AttendanceDetailRecord =
    AttendanceDetailRecord(
        courseCode = courseCode,
        courseName = courseName,
        entries = entries.map { entry ->
            AttendanceDetailEntryRecord(
                date = entry.date,
                slot = entry.slot,
                sessionType = entry.sessionType,
                status = when (entry.status) {
                    ErpAttendanceStatus.PRESENT -> AttendanceDetailStatus.Present
                    ErpAttendanceStatus.ABSENT -> AttendanceDetailStatus.Absent
                    ErpAttendanceStatus.OD -> AttendanceDetailStatus.Od
                    ErpAttendanceStatus.OTHER -> AttendanceDetailStatus.Other
                },
                label = entry.label,
            )
        },
        presentCount = presentCount,
        absentCount = absentCount,
        odCount = odCount,
        otherCount = otherCount,
        fetchedAtUnix = fetchedAtUnix,
    )
