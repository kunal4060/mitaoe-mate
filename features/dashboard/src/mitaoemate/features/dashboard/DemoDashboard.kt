package mitaoemate.features.dashboard

/**
 * Obviously fictional demo widgets, in the exact bridge-record shape
 * ([DashboardRecord]) so the screen renders demo and ERP data
 * through the same path: one or two rows per widget, the headline
 * figures as the ERP would print them, and one attendance row with
 * no printed percent so absent-stays-absent is visible in demo too.
 * Never presented as a real account's dashboard; the screen labels
 * itself demo data whenever it renders this bundle.
 * [DashboardRecord.fetchedAtUnix] is 0: demo data was never fetched.
 */
internal val demoDashboard = DashboardRecord(
    institute = listOf(
        DashboardLabelValue("Institute", "Demo Institute of Technology"),
        DashboardLabelValue("Academic Year", "2026-27"),
    ),
    attendanceOverallPercent = 86.5f,
    assignmentsCount = 3u,
    announcements = listOf(
        DashboardNoticeRecord(
            id = null,
            title = "Demo announcement: library hours extended",
            date = "2027-01-04",
            category = null,
            body = null,
            source = null,
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
    ),
    notifications = listOf(
        DashboardNoticeRecord(
            id = null,
            title = "Demo notification: fee receipt available",
            date = "2027-01-03",
            category = null,
            body = null,
            source = null,
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
    ),
    todayTimetable = listOf(
        DashboardTodayEntry(slotLabel = "09:00 AM - 10:00 AM", courseCode = "23CS301"),
        DashboardTodayEntry(slotLabel = "10:00 AM - 11:00 AM", courseCode = "23CS302"),
    ),
    classTimetable = listOf(
        DashboardClassSlot(
            weekday = "Mon",
            slotLabel = "09:00 AM - 10:00 AM",
            startMin = 540u,
            endMin = 600u,
            courseCode = "23CS301",
            courseName = "Data Structures",
        ),
        DashboardClassSlot(
            weekday = "Tue",
            slotLabel = "10:00 AM - 11:00 AM",
            startMin = 600u,
            endMin = 660u,
            courseCode = "23CS302",
            courseName = null,
        ),
    ),
    attendanceBySubject = listOf(
        DashboardAttendanceRow(
            subject = "Data Structures",
            lecturesPresent = 34u,
            lecturesTotal = 40u,
            percent = 85f,
        ),
        DashboardAttendanceRow(
            subject = "Database Management Systems",
            lecturesPresent = 31u,
            lecturesTotal = 36u,
            // No printed percent: absent stays absent, never computed.
            percent = null,
        ),
    ),
    examTimetable = listOf(
        DashboardExam(
            date = "2027-01-05",
            slotLabel = "10:00 AM - 01:00 PM",
            startMin = 600u,
            endMin = 780u,
            courseCode = "23CS301",
            courseName = "Data Structures",
            semester = null,
            registrationKind = "Regular",
            isBacklog = false,
        ),
    ),
    placement = listOf(
        DashboardPlacementDrive(
            company = "Demo Systems Pvt Ltd",
            date = "2027-01-12",
            salary = null,
            eligibility = null,
            degreeBranch = null,
        ),
    ),
    holidays = listOf(
        DashboardHoliday(title = "Demo Founders Day", date = "2027-01-15", day = "Friday"),
    ),
    notices = listOf(
        DashboardNoticeRecord(
            id = null,
            title = "Demo notice: semester registration open",
            date = "2027-01-02",
            category = null,
            body = null,
            source = null,
            expiresOn = null,
            hasAttachment = false,
            attachmentLabel = null,
            attachmentUrl = null,
        ),
    ),
    isEmpty = false,
    fetchedAtUnix = 0uL,
)
