package mitaoemate.features.notices

/**
 * Obviously fictional demo notices, in the exact bridge-record shape
 * ([NoticesRecord]) so list and detail render demo and ERP data
 * through the same adapter: optional fields optional, body one
 * printed string, attachment as label/url. 9 notices, 2 attachments.
 * Unread is app-side state, so the fictional unread set rides beside
 * the record, never inside it. [NoticesRecord.fetchedAtUnix] is 0:
 * demo data was never fetched. Demo notices render only on the demo
 * account, labelled (see visibleNotices / DemoDataLabel).
 */
internal val demoNoticesRecord = NoticesRecord(
    notices = listOf(
        NoticeRecord(
            id = "n1",
            title = "End-semester examination timetable published",
            date = "2026-12-21",
            category = "Exams",
            body = "The end-semester examination timetable for Semester 3 is published. Papers run in the " +
                "morning slot; check your admit card for the seat number before the first paper.\n\n" +
                "Students with a backlog paper should confirm the Reg/Backlog flag on their admit card " +
                "and report any mismatch to the Examination Section.",
            source = "Examination Section",
            expiresOn = null,
            hasAttachment = true,
            attachmentLabel = "Exam timetable (PDF)",
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n2",
            title = "Third instalment due date reminder",
            date = "2026-12-21",
            category = "Fees",
            body = "The third fee instalment for the academic year 2026–27 is due on 15 Jan 2027. Your " +
                "balance and instalment dates are shown in the app under Fees.\n\n" +
                "This is a reminder only. Fee payment is not done through MITAOE Mate.",
            source = "Accounts Section",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n3",
            title = "Library extended hours during examinations",
            date = "2026-12-20",
            category = "General",
            body = "The Central Library reading hall stays open until 10 PM from the week before " +
                "examinations until the last paper.",
            source = "Central Library",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n4",
            title = "Admit cards available for Semester 3",
            date = "2026-12-18",
            category = "Exams",
            body = "Admit cards for Semester 3 are available. Verify your name, semester and seat " +
                "number; corrections go through the Examination Section before the first paper.",
            source = "Examination Section",
            expiresOn = null,
            hasAttachment = true,
            attachmentLabel = "Admit card instructions (PDF)",
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n5",
            title = "Winter vacation and reopening dates",
            date = "2026-12-15",
            category = "General",
            body = "The institute remains closed for winter vacation as per the academic calendar. " +
                "Classes resume on the date printed in the calendar; hostel students should plan " +
                "travel accordingly.",
            source = "Academic Section",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n6",
            title = "Scholarship document verification camp",
            date = "2026-12-10",
            category = "Fees",
            body = "Students who applied for a scholarship should bring their original documents for " +
                "verification.\n\nCarry one set of photocopies along with the originals.",
            source = "Student Section",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n7",
            title = "Internal assessment marks published",
            date = "2026-12-05",
            category = "Exams",
            body = "Internal assessment marks for Semester 3 are published. Component-wise marks are " +
                "visible in the app under Marks; discrepancies go to the subject teacher first.",
            source = "Academic Section",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n9",
            title = "Hostel notice for December",
            date = "2026-12-01",
            category = "General",
            body = "December hostel notices are displayed on the hostel notice board. Changes for " +
                "holidays will be announced separately.",
            source = "Hostel Office",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
        NoticeRecord(
            id = "n8",
            title = "Equilibrium tech fest: registrations open",
            date = "2026-11-28",
            category = "General",
            body = "Registrations for Equilibrium, the annual tech fest, are open. Event rules and " +
                "team sizes are on the fest notice board.",
            source = "Student Council",
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
    ),
    fetchedAtUnix = 0uL,
)

/** Fictional app-side unread set for the demo bundle: 3 unread. */
internal val demoNoticeUnreadIds: Set<String> = setOf("n1", "n2", "n3")

/** Demo data through the same adapter real ERP records will use. */
internal val demoNotices: List<Notice> =
    demoNoticesRecord.toNotices(isDemo = true, unreadIds = demoNoticeUnreadIds)
