package mitaoemate.features.courseregistered

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpCourseRegistered
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Registered courses data source, on the Admit Card pattern
 * (`AdmitCardPage.kt`): the bridge record over the page watch
 * (`rememberPage<ErpCourseRegistered>` → Rust watch row → bridge
 * cache envelope), rendered through the same record the demo bundle
 * uses. Fictional demo courses appear only on the explicit demo
 * account (identity first, as the shell judges it — the account can
 * name DEMO2026 before its standing flips; any real identity named
 * anywhere wins over a stale Demo standing); a real account gets
 * the watch's honest Loading/Failed state until an envelope is
 * cached, never demo data. A synced-but-empty record (no courses
 * printed yet) reaches the screen's own empty state. Read-only:
 * nothing here registers, submits or pays, and the Registration
 * Slip stays a flag — no URL or download target exists on the
 * record to open.
 */

/** Which bundle feeds the registered courses screen; see the file doc. */
internal enum class CourseRegisteredDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional courses are never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun courseRegisteredDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): CourseRegisteredDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) {
        CourseRegisteredDataSource.DemoBundle
    } else {
        CourseRegisteredDataSource.Bridge
    }
}

@Composable
fun CourseRegisteredPage() {
    val account = AppStore.view.account
    when (courseRegisteredDataSource(account.demo, account.username, LocalUser.current)) {
        CourseRegisteredDataSource.DemoBundle ->
            CourseRegisteredScreen(demoCourseRegistered, isDemo = true)
        CourseRegisteredDataSource.Bridge -> {
            val page = rememberPage<ErpCourseRegistered>(PageId.COURSE_REGISTERED)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // CourseRegisteredScreen owns its empty state (a
                // synced record with no courses is the legitimate
                // nothing-printed-yet state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                CourseRegisteredScreen(data.toCourseRegisteredRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record → display record: a 1:1 field copy, verbatim. Nothing
 * is filled in here: an absent session, semester, credit or course
 * field stays absent as the parser left it, the audit/honor/backlog
 * flags and the bridge's derived counts ride as derived, and
 * [CourseRegisteredRecord.registrationSlipAvailable] is only
 * whether the ERP offers the Registration Slip download — no URL
 * exists on the record to store or show.
 */
internal fun ErpCourseRegistered.toCourseRegisteredRecord(): CourseRegisteredRecord =
    CourseRegisteredRecord(
        session = session,
        semester = semester,
        courses = courses.map { course ->
            RegisteredCourseRecord(
                courseCode = course.courseCode,
                courseName = course.courseName,
                credits = course.credits,
                isAudit = course.isAudit,
                isHonor = course.isHonor,
                isBacklog = course.isBacklog,
                courseType = course.courseType,
                session = course.session,
                semester = course.semester,
                section = course.section,
                courseStatus = course.courseStatus,
                examType = course.examType,
                registrationType = course.registrationType,
            )
        },
        registrationSlipAvailable = registrationSlipAvailable,
        totalCredits = totalCredits,
        auditCount = auditCount,
        honorCount = honorCount,
        backlogCount = backlogCount,
        fetchedAtUnix = fetchedAtUnix,
    )

/**
 * Kotlin-side mirror of the bridge record `ErpCourseRegistered`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: the Course
 * Registered page in ERP order. [registrationSlipAvailable] is an
 * affordance flag only — no slip URL or download target exists on
 * this record. [totalCredits] is the bridge's derived sum, present
 * only when every course printed a credit; a partial sum is never
 * presented as a total. The audit/honor/backlog counts are derived
 * at read and rendered, never recomputed.
 */
internal data class CourseRegisteredRecord(
    val session: String?,
    val semester: String?,
    val courses: List<RegisteredCourseRecord>,
    /** True when the ERP offers the Registration Slip download. */
    val registrationSlipAvailable: Boolean,
    val totalCredits: Float?,
    val auditCount: UInt,
    val honorCount: UInt,
    val backlogCount: UInt,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/**
 * One course of [CourseRegisteredRecord] (`ErpRegisteredCourse`).
 * Absent stays absent: [credits] is as printed (a printed 0 for an
 * audit course stays 0, an unprinted credit stays null), and
 * [courseType], [section], [courseStatus], [examType] and
 * [registrationType] are the ERP's verbatim labels when printed.
 */
internal data class RegisteredCourseRecord(
    val courseCode: String,
    val courseName: String,
    val credits: Float?,
    val isAudit: Boolean,
    val isHonor: Boolean,
    val isBacklog: Boolean,
    val courseType: String?,
    val session: String?,
    val semester: String?,
    val section: String?,
    val courseStatus: String?,
    val examType: String?,
    val registrationType: String?,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
