package mitaoemate.features.notices

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/**
 * A published notice (docs/SCREENS.md #19): ERP Notice/News + attachment, Announcement and
 * Notifications. [category] is only ever a category ERP itself prints; the filter shows
 * All/Unread plus those, never invented keyword buckets. [group] is the day heading.
 */
data class Notice(
    val id: String,
    val title: String,
    val source: String,
    val date: String,
    val group: String,
    val category: String,
    val body: List<String>,
    val attachment: String? = null,
    val unread: Boolean = false,
)

/**
 * Local read state, shared by the list and the detail screen so opening a notice clears its
 * unread highlight. Mock-grade: in-memory only. The real store persists it across sync and
 * process death (docs/SCREENS.md #19).
 */
object NoticeReadState {
    var readIds: Set<String> by mutableStateOf(emptySet())
        private set

    fun markRead(id: String) {
        readIds = readIds + id
    }

    fun markAllRead(notices: List<Notice>) {
        readIds = readIds + notices.map { it.id }
    }

    fun isUnread(notice: Notice): Boolean = notice.unread && notice.id !in readIds
}

/** Obviously fictional demo notices until the ERP parser lands: 9 notices, 3 unread, 2 PDFs. */
val mockNotices: List<Notice> = listOf(
    Notice(
        id = "n1",
        title = "End-semester examination timetable published",
        source = "Examination Section",
        date = "21 Dec 2026",
        group = "Today",
        category = "Exams",
        body = listOf(
            "The end-semester examination timetable for Semester 3 is published. Papers run in the morning slot; check your admit card for the seat number before the first paper.",
            "Students with a backlog paper should confirm the Reg/Backlog flag on their admit card and report any mismatch to the Examination Section.",
        ),
        attachment = "Exam timetable (PDF)",
        unread = true,
    ),
    Notice(
        id = "n2",
        title = "Third instalment due date reminder",
        source = "Accounts Section",
        date = "21 Dec 2026",
        group = "Today",
        category = "Fees",
        body = listOf(
            "The third fee instalment for the academic year 2026–27 is due on 15 Jan 2027. Your balance and instalment dates are shown in the app under Fees.",
            "This is a reminder only. Fee payment is not done through MITAOE Mate.",
        ),
        unread = true,
    ),
    Notice(
        id = "n3",
        title = "Library extended hours during examinations",
        source = "Central Library",
        date = "20 Dec 2026",
        group = "Yesterday",
        category = "General",
        body = listOf(
            "The Central Library reading hall stays open until 10 PM from the week before examinations until the last paper.",
        ),
        unread = true,
    ),
    Notice(
        id = "n4",
        title = "Admit cards available for Semester 3",
        source = "Examination Section",
        date = "18 Dec 2026",
        group = "18 Dec 2026",
        category = "Exams",
        body = listOf(
            "Admit cards for Semester 3 are available. Verify your name, semester and seat number; corrections go through the Examination Section before the first paper.",
        ),
        attachment = "Admit card instructions (PDF)",
    ),
    Notice(
        id = "n5",
        title = "Winter vacation and reopening dates",
        source = "Academic Section",
        date = "15 Dec 2026",
        group = "15 Dec 2026",
        category = "General",
        body = listOf(
            "The institute remains closed for winter vacation as per the academic calendar. Classes resume on the date printed in the calendar; hostel students should plan travel accordingly.",
        ),
    ),
    Notice(
        id = "n6",
        title = "Scholarship document verification camp",
        source = "Student Section",
        date = "10 Dec 2026",
        group = "10 Dec 2026",
        category = "Fees",
        body = listOf(
            "Students who applied for a scholarship should bring the original documents listed in the attached circular for verification.",
            "Carry one set of photocopies along with the originals.",
        ),
    ),
    Notice(
        id = "n7",
        title = "Internal assessment marks published",
        source = "Academic Section",
        date = "5 Dec 2026",
        group = "5 Dec 2026",
        category = "Exams",
        body = listOf(
            "Internal assessment marks for Semester 3 are published. Component-wise marks are visible in the app under Marks; discrepancies go to the subject teacher first.",
        ),
    ),
    Notice(
        id = "n9",
        title = "Hostel mess menu for December",
        source = "Hostel Office",
        date = "1 Dec 2026",
        group = "1 Dec 2026",
        category = "General",
        body = listOf(
            "The December mess menu is displayed on the hostel notice board. Menu changes for holidays will be announced separately.",
        ),
    ),
    Notice(
        id = "n8",
        title = "Equilibrium tech fest: registrations open",
        source = "Student Council",
        date = "28 Nov 2026",
        group = "28 Nov 2026",
        category = "General",
        body = listOf(
            "Registrations for Equilibrium, the annual tech fest, are open. Event rules and team sizes are on the fest notice board.",
        ),
    ),
)
