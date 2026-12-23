package mitaoemate.features.dashboard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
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
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatTile
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Dashboard, the whole widget record rendered read-only
 * (`ErpDashboard` via [DashboardRecord]): a summary hero whose
 * stat tiles carry each headline figure the ERP actually printed
 * (attendance overall %, assignments count) as the emphasized
 * figure, then one section per widget that carried
 * rows, in the record's own order. A figure or widget the ERP did
 * not show renders nothing — no 0, no computed percent, no empty
 * section heading. [data] comes from DashboardPage: the bridge
 * record over the page watch for a real account, the labelled demo
 * bundle only on the explicit demo account. Nothing here is
 * tappable: the dedicated pages carry the deeper grain.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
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
            LazyColumn(
                Modifier.fillMaxSize().testTag("dashboard.list"),
                contentPadding = PaddingValues(
                    bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
                ),
            ) {
                item("dashboard.empty.item") {
                    Column(
                        Modifier.fillMaxWidth().animateItem(),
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
                item("updated") { UpdatedFooter(Modifier.animateItem()) }
            }
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("dashboard.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            // Summary hero only for present fields: an unprinted
            // percent or count is absent, never a 0 tile, and with
            // neither figure there is no hero at all.
            val attendanceLabel = data.attendanceOverallPercent?.let { dashboardPercentLabel(it) }
            if (attendanceLabel != null || data.assignmentsCount != null) {
                item("dashboard.summary") {
                    SummaryHero(
                        attendanceLabel = attendanceLabel,
                        assignmentsCount = data.assignmentsCount,
                        isDemo = isDemo,
                        modifier = Modifier.animateItem(),
                    )
                }
            }
            if (data.institute.isNotEmpty()) {
                item("dashboard.institute") {
                    ListGroup(title = "Institute", modifier = Modifier.animateItem()) {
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
                    ListGroup(title = "Today's timetable", modifier = Modifier.animateItem()) {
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
                    ListGroup(title = "Class timetable", modifier = Modifier.animateItem()) {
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
                    ListGroup(title = "Attendance by subject", modifier = Modifier.animateItem()) {
                        data.attendanceBySubject.forEachIndexed { index, row ->
                            GroupItem(
                                title = row.subject.ifBlank { "Subject" },
                                tag = "dashboard.attendance_by_subject.$index",
                                icon = Lucide.BookOpen,
                                supporting = "${row.lecturesPresent}/${row.lecturesTotal} lectures",
                                // The printed percent is the row's
                                // figure, emphasized at the trailing
                                // edge — not buried in the supporting
                                // line. Unprinted stays absent: no
                                // dash, never computed from the counts.
                                trailing = row.percent?.let { dashboardPercentLabel(it) }?.let { label ->
                                    {
                                        Text(
                                            label,
                                            Modifier.testTag(
                                                "dashboard.attendance_by_subject.$index.percent",
                                            ),
                                            style = MaterialTheme.typography.titleMediumEmphasized.nums(),
                                            color = MaterialTheme.colorScheme.onSurface,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                },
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
                    ListGroup(title = "Exam timetable", modifier = Modifier.animateItem()) {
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
                    ListGroup(title = "Placement", modifier = Modifier.animateItem()) {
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
                    ListGroup(title = "Holidays", modifier = Modifier.animateItem()) {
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
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/**
 * Summary hero (the Assignments/AdmitCard hero pattern): accent
 * surface, hero badge, provenance subline and chip, then one
 * [StatTile] per headline figure the ERP printed — the figure
 * itself emphasized (`titleLargeEmphasized` tabular numerals in
 * the tile), the label above it. A lone figure's tile takes the
 * full width; an absent figure renders no tile. Tiles stay
 * neutral-toned on the accent fill: no success/warning colour,
 * because MITAOE's attendance threshold is unverified and the
 * assignments count's meaning (pending vs total) is too — colour
 * would be a guessed verdict in paint.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun SummaryHero(
    attendanceLabel: String?,
    assignmentsCount: UInt?,
    isDemo: Boolean,
    modifier: Modifier = Modifier,
) {
    val tones = AppTheme.tones
    Surface(
        modifier = modifier.fillMaxWidth()
            .padding(horizontal = Space.lg, vertical = Space.sm)
            .testTag("dashboard.summary"),
        padding = PaddingValues(horizontal = Space.lg, vertical = 14.dp),
        color = tones.accentTone.subtle,
        role = SurfaceRole.Card,
    ) {
        Column {
            Row(
                Modifier.fillMaxWidth().heroCookie(),
                horizontalArrangement = Arrangement.spacedBy(Space.md),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                    Icon(Lucide.House, null, Modifier.size(20.dp), tint = tones.onAccent)
                }
                Column(Modifier.weight(1f)) {
                    Text(
                        "Summary",
                        style = MaterialTheme.typography.titleMediumEmphasized,
                        color = MaterialTheme.colorScheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Text(
                        dashboardSummarySupporting(isDemo),
                        style = MaterialTheme.typography.bodyMedium,
                        color = tones.accentTone.onSubtle,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                // Capped like the sibling heroes: an unbounded chip
                // measured first in the row could squeeze the title
                // column to nothing.
                StatusChip(
                    if (isDemo) "Demo data" else "As printed in ERP",
                    if (isDemo) tones.warning else tones.success,
                    Modifier.widthIn(max = 160.dp),
                )
            }
            Spacer(Modifier.height(Space.md))
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(Space.sm),
            ) {
                attendanceLabel?.let { label ->
                    StatTile(
                        value = label,
                        label = "Attendance",
                        modifier = Modifier.weight(1f).testTag("dashboard.summary.attendance"),
                        icon = Lucide.SquareCheckBig,
                    )
                }
                assignmentsCount?.let { count ->
                    StatTile(
                        value = count.toString(),
                        label = "Assignments",
                        modifier = Modifier.weight(1f).testTag("dashboard.summary.assignments"),
                        icon = Lucide.ClipboardList,
                    )
                }
            }
        }
    }
}

/** Hero subline: where the figures came from; demo is never ERP data. */
internal fun dashboardSummarySupporting(isDemo: Boolean): String = if (isDemo) {
    "Fictional demo figures — not printed in ERP"
} else {
    "Headline figures as printed on your ERP dashboard"
}

/** One notice-widget section, only when the widget carried rows. */
private fun LazyListScope.noticeSection(
    title: String,
    tagPrefix: String,
    notices: List<DashboardNoticeRecord>,
) {
    if (notices.isEmpty()) return
    item(tagPrefix) {
        ListGroup(title = title, modifier = Modifier.animateItem()) {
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
