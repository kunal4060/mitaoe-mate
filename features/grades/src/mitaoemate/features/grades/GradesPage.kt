package mitaoemate.features.grades

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpResults
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.PageScaffold

/**
 * Grades data source, on the Fees/Notices pattern (`FeesPage.kt` /
 * `NoticesPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpResults>` → Rust watch row → bridge cache
 * envelope under the stored current term), rendered through the
 * same record the demo bundle uses. Fictional demo results appear
 * only on the explicit demo account (standing or identity, as the
 * shell judges it — the account can name DEMO2026 before its
 * standing flips); a real account with no cached envelope yet gets
 * the watch's honest Loading/Failed state, never demo data and
 * never the legacy page records.
 *
 * Shape notes: the real Result Details tab prints per-semester
 * summary rows ([GradesSummaryRecord]), not per-course rows —
 * [GradesRecord.courses] is the legacy/mock shape and may
 * legitimately arrive empty beside real summaries. The summaries
 * are the history; there is no separate grade-history page.
 * SGPA/CGPA are the ERP's printed figures, never recomputed, and
 * there is no GPA planner: MITAOE's grade-point scale and CGPA
 * rules are unverified, so results are display-only rather than
 * planned from invented rules. [GradesRecord.schemaVerified]
 * false is the bridge's own provisional-schema flag, rendered
 * as-is.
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

@Composable
fun GradesPage() {
    val account = AppStore.view.account
    when (gradesDataSource(account.demo, account.username)) {
        GradesDataSource.DemoBundle -> GradesScreen(demoGrades, isDemo = true)
        GradesDataSource.Bridge -> {
            val page = rememberPage<ErpResults>(PageId.GRADES)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // GradesScreen owns its empty state.
                isEmpty = { false },
                empty = {},
            ) { data ->
                GradesScreen(data.toGradesRecord(), isDemo = false)
            }
        }
    }
}

/** FFI record → display record: a 1:1 field copy. */
internal fun ErpResults.toGradesRecord(): GradesRecord = GradesRecord(
    semester = semester,
    session = session,
    courses = courses.map { course ->
        GradesCourseRecord(
            courseCode = course.courseCode,
            courseName = course.courseName,
            credits = course.credits,
            grade = course.grade,
            gradePoints = course.gradePoints,
            totalMarks = course.totalMarks,
        )
    },
    summaries = summaries.map { summary ->
        GradesSummaryRecord(
            session = summary.session,
            section = summary.section,
            registeredCourses = summary.registeredCourses,
            failedCourses = summary.failedCourses,
            registeredCredits = summary.registeredCredits,
            earnedCredits = summary.earnedCredits,
            sgpa = summary.sgpa,
            cgpa = summary.cgpa,
            resultDate = summary.resultDate,
        )
    },
    sgpa = sgpa,
    cgpa = cgpa,
    isPublished = isPublished,
    totalCredits = totalCredits,
    schemaVerified = schemaVerified,
    fetchedAtUnix = fetchedAtUnix,
)

/**
 * Kotlin-side mirror of the bridge record `ErpResults`
 * (rust/mmate-domain/src/erp_pages.rs), field for field. Empty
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
    /** Only when every summary (or course) printed credits. */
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
