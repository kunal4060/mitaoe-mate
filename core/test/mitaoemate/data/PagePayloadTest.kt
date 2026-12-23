package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertSame
import mitaoemate.core.ErpAdmitCard
import mitaoemate.core.ErpAssignments
import mitaoemate.core.ErpCourseRegistered
import mitaoemate.core.ErpDashboard
import mitaoemate.core.ErpExamRegistration
import mitaoemate.core.ErpFeedback
import mitaoemate.core.ErpGrievanceHistory
import mitaoemate.core.ErpMentor
import mitaoemate.core.ErpOdRecords
import mitaoemate.core.ErpPlacements
import mitaoemate.core.ErpStudentDetail
import mitaoemate.core.PageContent

class PagePayloadTest {
    // Every MITAOE ERP variant added after Fees/Notices must hand its
    // decoded record back through payload(): a missing arm fell into
    // else -> null, and PageHandle turned a Ready page into its
    // "unexpected page content" failure instead of showing the data.
    // The records are the emptiest legitimate page of each kind (no
    // rows yet); payload() must return the very instance it was given.
    @Test
    fun `payload returns the data of every newer ERP page variant`() {
        val dashboard = ErpDashboard(
            institute = emptyList(),
            attendanceOverallPercent = null,
            assignmentsCount = null,
            announcements = emptyList(),
            notifications = emptyList(),
            todayTimetable = emptyList(),
            classTimetable = emptyList(),
            attendanceBySubject = emptyList(),
            examTimetable = emptyList(),
            placement = emptyList(),
            holidays = emptyList(),
            notices = emptyList(),
            isEmpty = true,
            fetchedAtUnix = 1uL,
        )
        assertSame(dashboard, PageContent.Dashboard(dashboard).payload())

        val examRegistration = ErpExamRegistration(
            semester = null,
            session = null,
            rows = emptyList(),
            registeredCount = 0u,
            fetchedAtUnix = 1uL,
        )
        assertSame(examRegistration, PageContent.ExamRegistration(examRegistration).payload())

        val admitCard = ErpAdmitCard(
            rows = emptyList(),
            downloadAvailable = false,
            fetchedAtUnix = 1uL,
        )
        assertSame(admitCard, PageContent.AdmitCard(admitCard).payload())

        val studentDetail = ErpStudentDetail(
            sections = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(studentDetail, PageContent.StudentDetail(studentDetail).payload())

        val courseRegistered = ErpCourseRegistered(
            session = null,
            semester = null,
            courses = emptyList(),
            registrationSlipAvailable = false,
            totalCredits = null,
            auditCount = 0u,
            honorCount = 0u,
            backlogCount = 0u,
            fetchedAtUnix = 1uL,
        )
        assertSame(courseRegistered, PageContent.CourseRegistered(courseRegistered).payload())

        val odRecords = ErpOdRecords(
            records = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(odRecords, PageContent.OdRecords(odRecords).payload())

        val placements = ErpPlacements(
            drives = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(placements, PageContent.Placement(placements).payload())

        val assignments = ErpAssignments(
            count = null,
            fetchedAtUnix = 1uL,
        )
        assertSame(assignments, PageContent.Assignments(assignments).payload())

        val mentor = ErpMentor(
            mentorName = null,
            sections = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(mentor, PageContent.Mentor(mentor).payload())

        val feedback = ErpFeedback(
            rows = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(feedback, PageContent.Feedback(feedback).payload())

        val grievanceHistory = ErpGrievanceHistory(
            history = emptyList(),
            fetchedAtUnix = 1uL,
        )
        assertSame(grievanceHistory, PageContent.GrievanceHistory(grievanceHistory).payload())
    }
}
