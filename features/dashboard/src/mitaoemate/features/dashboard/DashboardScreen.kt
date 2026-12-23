package mitaoemate.features.dashboard

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Award
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.House
import com.composables.icons.lucide.Megaphone
import com.composables.icons.lucide.PartyPopper
import com.composables.icons.lucide.SquareCheckBig
import com.composables.icons.lucide.Lucide
import kotlin.math.roundToInt
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space

/**
 * Dashboard, the whole widget record rendered read-only
 * (`ErpDashboard` via [DashboardRecord]): a summary card for each
 * headline figure the ERP actually printed (attendance overall %,
 * assignments count), then one section per widget that carried
 * rows, in the record's own order. A figure or widget the ERP did
 * not show renders nothing — no 0, no computed percent, no empty
 * section heading. [data] comes from DashboardPage: the bridge
 * record over the page watch for a real account, the labelled demo
 * bundle only on the explicit demo account. Nothing here is
 * tappable: the dedicated pages carry the deeper grain.
 */
@Composable
internal fun DashboardScreen(data: DashboardRecord, isDemo: Boolean) {
    Column(Modifier.fillMaxSize()) {
        // First, above the list: the label must stay visible
        // however far the fictional widgets are scrolled.
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
            )
        }
        if (data.isEmpty || !data.hasContent()) {
            // Inside the list, not a bare Column: PageScaffold's
            // pull-to-refresh only engages through a scrollable
            // child, so an empty dashboard in a plain Column could
            // not be pulled to retry.
            LazyColumn(Modifier.fillMaxSize().testTag("dashboard.list")) {
                item("dashboard.empty.item") {
                    Column(
                        Modifier.fillMaxWidth(),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        EmptyView(
                            Lucide.House,
                            "No dashboard yet",
                            Modifier.testTag("dashboard.empty"),
                            message = "Your ERP dashboard widgets will appear here once ERP publishes them.",
                        )
                    }
                }
            }
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("dashboard.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            // Summary cards only for present fields: an unprinted
            // percent or count is absent, never a 0 card.
            val attendanceLabel = data.attendanceOverallPercent?.let { dashboardPercentLabel(it) }
            if (attendanceLabel != null || data.assignmentsCount != null) {
                item("dashboard.summary") {
                    ListGroup(title = "Summary") {
                        attendanceLabel?.let { label ->
                            GroupItem(
                                title = "Attendance",
                                tag = "dashboard.summary.attendance",
                                icon = Lucide.SquareCheckBig,
                                supporting = label,
                            )
                        }
                        data.assignmentsCount?.let { count ->
                            GroupItem(
                                title = "Assignments",
                                tag = "dashboard.summary.assignments",
                                icon = Lucide.ClipboardList,
                                supporting = count.toString(),
                            )
                        }
                    }
                }
            }
            if (data.institute.isNotEmpty()) {
                item("dashboard.institute") {
                    ListGroup(title = "Institute") {
                        data.institute.forEachIndexed { index, field ->
                            GroupItem(
                                title = field.label.ifBlank { "Detail" },
                                tag = "dashboard.institute.$index",
                                icon = Lucide.GraduationCap,
                                supporting = field.value.takeIf { it.isNotBlank() },
                            )
                        }
                    }
                }
            }
            if (data.todayTimetable.isNotEmpty()) {
                item("dashboard.today") {
                    ListGroup(title = "Today's timetable") {
                        data.todayTimetable.forEachIndexed { index, entry ->
                            GroupItem(
                                title = entry.courseCode.ifBlank { "Class" },
                                tag = "dashboard.today.$index",
                                icon = Lucide.CalendarDays,
                                supporting = entry.slotLabel.takeIf { it.isNotBlank() },
                            )
                        }
                    }
                }
            }
            if (data.classTimetable.isNotEmpty()) {
                item("dashboard.class_timetable") {
                    ListGroup(title = "Class timetable") {
                        data.classTimetable.forEachIndexed { index, slot ->
                            GroupItem(
                                title = slot.courseName?.takeIf { it.isNotBlank() }
                                    ?: slot.courseCode.ifBlank { "Class" },
                                tag = "dashboard.class_timetable.$index",
                                icon = Lucide.CalendarDays,
                                supporting = listOfNotNull(
                                    slot.weekday.takeIf { it.isNotBlank() },
                                    slot.slotLabel.takeIf { it.isNotBlank() },
                                    slot.courseCode.takeIf {
                                        it.isNotBlank() && !slot.courseName.isNullOrBlank()
                                    },
                                ).joinToString(" · ").takeIf { it.isNotEmpty() },
                            )
                        }
                    }
                }
            }
            if (data.attendanceBySubject.isNotEmpty()) {
                item("dashboard.attendance_by_subject") {
                    ListGroup(title = "Attendance by subject") {
                        data.attendanceBySubject.forEachIndexed { index, row ->
                            GroupItem(
                                title = row.subject.ifBlank { "Subject" },
                                tag = "dashboard.attendance_by_subject.$index",
                                icon = Lucide.BookOpen,
                                supporting = listOfNotNull(
                                    "${row.lecturesPresent}/${row.lecturesTotal} lectures",
                                    row.percent?.let { dashboardPercentLabel(it) },
                                ).joinToString(" · "),
                            )
                        }
                    }
                }
            }
            noticeSection("Announcements", "dashboard.announcements", data.announcements)
            noticeSection("Notifications", "dashboard.notifications", data.notifications)
            noticeSection("Notices", "dashboard.notices", data.notices)
            if (data.examTimetable.isNotEmpty()) {
                item("dashboard.exam_timetable") {
                    ListGroup(title = "Exam timetable") {
                        data.examTimetable.forEachIndexed { index, exam ->
                            GroupItem(
                                title = exam.courseName?.takeIf { it.isNotBlank() }
                                    ?: exam.courseCode.ifBlank { "Exam" },
                                tag = "dashboard.exam_timetable.$index",
                                icon = Lucide.CalendarCheck,
                                supporting = listOfNotNull(
                                    exam.date.takeIf { it.isNotBlank() },
                                    exam.slotLabel.takeIf { it.isNotBlank() },
                                    exam.courseCode.takeIf {
                                        it.isNotBlank() && !exam.courseName.isNullOrBlank()
                                    },
                                    exam.semester?.takeIf { it.isNotBlank() },
                                    exam.registrationKind.takeIf { it.isNotBlank() },
                                ).joinToString(" · ").takeIf { it.isNotEmpty() },
                            )
                        }
                    }
                }
            }
            if (data.placement.isNotEmpty()) {
                item("dashboard.placement") {
                    ListGroup(title = "Placement") {
                        data.placement.forEachIndexed { index, drive ->
                            GroupItem(
                                title = drive.company.ifBlank { "Placement drive" },
                                tag = "dashboard.placement.$index",
                                icon = Lucide.Award,
                                supporting = listOfNotNull(
                                    drive.date?.takeIf { it.isNotBlank() },
                                    drive.salary?.takeIf { it.isNotBlank() },
                                    drive.eligibility?.takeIf { it.isNotBlank() },
                                    drive.degreeBranch?.takeIf { it.isNotBlank() },
                                ).joinToString(" · ").takeIf { it.isNotEmpty() },
                            )
                        }
                    }
                }
            }
            if (data.holidays.isNotEmpty()) {
                item("dashboard.holidays") {
                    ListGroup(title = "Holidays") {
                        data.holidays.forEachIndexed { index, holiday ->
                            GroupItem(
                                title = holiday.title.ifBlank { "Holiday" },
                                tag = "dashboard.holidays.$index",
                                icon = Lucide.PartyPopper,
                                supporting = listOfNotNull(
                                    holiday.date.takeIf { it.isNotBlank() },
                                    holiday.day?.takeIf { it.isNotBlank() },
                                ).joinToString(" · ").takeIf { it.isNotEmpty() },
                            )
                        }
                    }
                }
            }
        }
    }
}

/** One notice-widget section, only when the widget carried rows. */
private fun LazyListScope.noticeSection(
    title: String,
    tagPrefix: String,
    notices: List<DashboardNoticeRecord>,
) {
    if (notices.isEmpty()) return
    item(tagPrefix) {
        ListGroup(title = title) {
            notices.forEachIndexed { index, notice ->
                GroupItem(
                    title = notice.title.ifBlank { "Notice" },
                    tag = "$tagPrefix.$index",
                    icon = Lucide.Megaphone,
                    supporting = listOfNotNull(
                        notice.date?.takeIf { it.isNotBlank() },
                        notice.category?.takeIf { it.isNotBlank() },
                        notice.source?.takeIf { it.isNotBlank() },
                        notice.expiresOn?.takeIf { it.isNotBlank() }?.let { "Expires $it" },
                        notice.attachmentLabel?.takeIf {
                            it.isNotBlank() && notice.hasAttachment
                        },
                        notice.body?.takeIf { it.isNotBlank() },
                    ).joinToString(" · ").takeIf { it.isNotEmpty() },
                )
            }
        }
    }
}

/**
 * True when any widget or headline figure is present. The record's
 * own [DashboardRecord.isEmpty] decides the empty state; this only
 * guards a drifted record that claims content but carries none, so
 * the screen shows its empty state instead of a blank list.
 */
internal fun DashboardRecord.hasContent(): Boolean =
    attendanceOverallPercent != null || assignmentsCount != null ||
        institute.isNotEmpty() || announcements.isNotEmpty() ||
        notifications.isNotEmpty() || todayTimetable.isNotEmpty() ||
        classTimetable.isNotEmpty() || attendanceBySubject.isNotEmpty() ||
        examTimetable.isNotEmpty() || placement.isNotEmpty() ||
        holidays.isNotEmpty() || notices.isNotEmpty()

/**
 * An ERP-printed percent at ERP precision ("86.5%"), trailing zeros
 * the ERP did not print not invented (85.0 reads "85%"). Callers
 * only pass a present percent — absent renders no card at all — so
 * a non-finite or out-of-range figure (drifted data; the parser
 * already rejects both) reads as no figure, never "NaN%" and never
 * clamped into an invented 0%/100%. Same labelling as the
 * attendance feature's `erpPercentLabel`, copied because features
 * cannot depend on each other.
 */
internal fun dashboardPercentLabel(reported: Float): String? {
    val value = reported.toDouble().takeIf { it.isFinite() && it in 0.0..100.0 } ?: return null
    val hundredths = (value * 100).roundToInt()
    val whole = hundredths / 100
    val fraction = hundredths % 100
    return when {
        fraction == 0 -> "$whole%"
        fraction % 10 == 0 -> "$whole.${fraction / 10}%"
        else -> "$whole.${fraction.toString().padStart(2, '0')}%"
    }
}
