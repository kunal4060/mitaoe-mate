package mitaoemate.features.dashboard

import androidx.compose.runtime.Composable
import mitaoemate.core.ErpDashboard
import mitaoemate.core.ErpNotice
import mitaoemate.core.PageId
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.rememberPage
import mitaoemate.data.username
import mitaoemate.ui.LocalUser
import mitaoemate.ui.PageScaffold

/**
 * Dashboard data source, on the AdmitCard/Calendar pattern
 * (`AdmitCardPage.kt` / `CalendarPage.kt`): the bridge record over
 * the page watch (`rememberPage<ErpDashboard>` -> Rust watch row ->
 * dashboard bridge envelope), rendered through the same record the
 * demo bundle uses. Fictional demo widgets appear only on the
 * explicit demo account (identity first, as the shell judges it —
 * the account can name DEMO2026 before its standing flips; any real
 * identity named anywhere wins over a stale Demo standing); a real
 * account gets the watch's honest Loading/Failed state until an
 * envelope is cached, never demo data. A synced-but-empty record
 * (`ErpDashboard.isEmpty`, no widget carried anything) reaches the
 * screen's own empty state.
 *
 * Shape notes: the record is every dashboard widget recon saw in one
 * fetch. Absent stays absent end to end — an unprinted attendance
 * percent or assignments count is null, never 0 and never computed
 * from the per-subject rows, and a widget with no rows renders no
 * section. Nothing here derives a figure the ERP did not print.
 */

/** Which bundle feeds the dashboard screen; see the file doc. */
internal enum class DashboardDataSource { DemoBundle, Bridge }

/**
 * Demo only for the explicit demo account: Demo standing, or the
 * DEMO2026 identity (trimmed, any case) named before the standing
 * flips. A real identity in either slice ([username] from the
 * account, [localUser] from the shell) wins over a stale Demo
 * standing, so the fictional dashboard is never shown to a real
 * student. A signed-out account is Bridge.
 */
internal fun dashboardDataSource(
    demoStanding: Boolean,
    username: String?,
    localUser: String? = null,
): DashboardDataSource {
    val identities = listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (demoStanding || identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    return if (demoAccount) DashboardDataSource.DemoBundle else DashboardDataSource.Bridge
}

@Composable
fun DashboardPage() {
    val account = AppStore.view.account
    when (dashboardDataSource(account.demo, account.username, LocalUser.current)) {
        DashboardDataSource.DemoBundle -> DashboardScreen(demoDashboard, isDemo = true)
        DashboardDataSource.Bridge -> {
            val page = rememberPage<ErpDashboard>(PageId.DASHBOARD)
            PageScaffold(
                page.state,
                { page.refresh("pull") },
                // DashboardScreen owns its empty state (a synced
                // record whose widgets carried nothing is the
                // legitimate no-dashboard-yet state, not an error).
                isEmpty = { false },
                empty = {},
            ) { data ->
                DashboardScreen(data.toDashboardRecord(), isDemo = false)
            }
        }
    }
}

/**
 * FFI record -> display record: a 1:1 field copy, nested rows
 * included. Nothing is filled in here: an absent percent/count
 * stays null, an empty widget stays an empty list, and
 * [DashboardNoticeRecord.attachmentUrl] is carried verbatim (always
 * null — attachment URLs are never stored) and never rendered.
 */
internal fun ErpDashboard.toDashboardRecord(): DashboardRecord = DashboardRecord(
    institute = institute.map { field -> DashboardLabelValue(field.label, field.value) },
    attendanceOverallPercent = attendanceOverallPercent,
    assignmentsCount = assignmentsCount,
    announcements = announcements.map { it.toDashboardNoticeRecord() },
    notifications = notifications.map { it.toDashboardNoticeRecord() },
    todayTimetable = todayTimetable.map { entry ->
        DashboardTodayEntry(slotLabel = entry.slotLabel, courseCode = entry.courseCode)
    },
    classTimetable = classTimetable.map { slot ->
        DashboardClassSlot(
            weekday = slot.weekday,
            slotLabel = slot.slotLabel,
            startMin = slot.startMin,
            endMin = slot.endMin,
            courseCode = slot.courseCode,
            courseName = slot.courseName,
        )
    },
    attendanceBySubject = attendanceBySubject.map { row ->
        DashboardAttendanceRow(
            subject = row.subject,
            lecturesPresent = row.lecturesPresent,
            lecturesTotal = row.lecturesTotal,
            percent = row.percent,
        )
    },
    examTimetable = examTimetable.map { exam ->
        DashboardExam(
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
    placement = placement.map { drive ->
        DashboardPlacementDrive(
            company = drive.company,
            date = drive.date,
            salary = drive.salary,
            eligibility = drive.eligibility,
            degreeBranch = drive.degreeBranch,
        )
    },
    holidays = holidays.map { holiday ->
        DashboardHoliday(title = holiday.title, date = holiday.date, day = holiday.day)
    },
    notices = notices.map { it.toDashboardNoticeRecord() },
    isEmpty = isEmpty,
    fetchedAtUnix = fetchedAtUnix,
)

private fun ErpNotice.toDashboardNoticeRecord(): DashboardNoticeRecord =
    DashboardNoticeRecord(
        id = id,
        title = title,
        date = date,
        category = category,
        body = body,
        source = source,
        expiresOn = expiresOn,
        hasAttachment = hasAttachment,
        attachmentLabel = attachmentLabel,
        attachmentUrl = attachmentUrl,
    )

/**
 * Kotlin-side mirror of the bridge record `ErpDashboard`
 * (rust/mmate-domain/src/erp_pages.rs), field for field: every
 * dashboard widget in one record, in the ERP's own order within
 * each widget. [attendanceOverallPercent] is exactly as printed
 * (null when unprinted, no computed fallback) and
 * [assignmentsCount] null is "not shown", not 0. [isEmpty] is the
 * record's own verdict that no widget carried anything.
 */
internal data class DashboardRecord(
    /** Institute Details widget, generic label/value verbatim. */
    val institute: List<DashboardLabelValue>,
    val attendanceOverallPercent: Float?,
    val assignmentsCount: UInt?,
    val announcements: List<DashboardNoticeRecord>,
    val notifications: List<DashboardNoticeRecord>,
    val todayTimetable: List<DashboardTodayEntry>,
    val classTimetable: List<DashboardClassSlot>,
    val attendanceBySubject: List<DashboardAttendanceRow>,
    val examTimetable: List<DashboardExam>,
    val placement: List<DashboardPlacementDrive>,
    val holidays: List<DashboardHoliday>,
    val notices: List<DashboardNoticeRecord>,
    val isEmpty: Boolean,
    /** 0 for the demo bundle: demo data was never fetched. */
    val fetchedAtUnix: ULong,
)

/** One Institute Details label/value pair, verbatim (`ErpLabelValue`). */
internal data class DashboardLabelValue(
    val label: String,
    val value: String,
)

/**
 * One announcement/notification/notice row (`ErpNotice`), verbatim.
 * [attachmentUrl] is always null and never rendered; only
 * [attachmentLabel] survives as text.
 */
internal data class DashboardNoticeRecord(
    val id: String?,
    val title: String,
    val date: String?,
    val category: String?,
    val body: String?,
    val source: String?,
    val expiresOn: String?,
    val hasAttachment: Boolean,
    val attachmentLabel: String?,
    val attachmentUrl: String?,
)

/** One Today's Time Table row (`ErpTodayTimetableEntry`): slot + code only. */
internal data class DashboardTodayEntry(
    val slotLabel: String,
    val courseCode: String,
)

/** One Class Time Table slot (`ErpTimetableSlot`). No faculty/room exists. */
internal data class DashboardClassSlot(
    /** `Mon` … `Sun`, as printed. */
    val weekday: String,
    val slotLabel: String,
    val startMin: UShort?,
    val endMin: UShort?,
    val courseCode: String,
    /** Null until a Course Registered join fills it; never guessed. */
    val courseName: String?,
)

/**
 * One Attendance-per-subject row (`ErpDashboardAttendanceRow`).
 * [percent] is the ERP-printed figure; null when it printed none,
 * never recomputed from present/total.
 */
internal data class DashboardAttendanceRow(
    val subject: String,
    val lecturesPresent: UInt,
    val lecturesTotal: UInt,
    val percent: Float?,
)

/** One Exam Time Table sitting (`ErpExam`). No venue/seat exists here. */
internal data class DashboardExam(
    /** ISO date when parseable, else raw ERP text. */
    val date: String,
    val slotLabel: String,
    val startMin: UShort?,
    val endMin: UShort?,
    val courseCode: String,
    val courseName: String?,
    val semester: String?,
    /** `Regular` / `Backlog` / the ERP's verbatim label. */
    val registrationKind: String,
    val isBacklog: Boolean,
)

/** One placement drive (`ErpPlacementDrive`); salary stays verbatim text. */
internal data class DashboardPlacementDrive(
    val company: String,
    val date: String?,
    val salary: String?,
    val eligibility: String?,
    /** Degree&Branch column, verbatim. */
    val degreeBranch: String?,
)

/** One holiday (`ErpHoliday`); [day] as printed, never recomputed. */
internal data class DashboardHoliday(
    val title: String,
    /** ISO date when parseable, else raw ERP text. */
    val date: String,
    val day: String?,
)

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"
