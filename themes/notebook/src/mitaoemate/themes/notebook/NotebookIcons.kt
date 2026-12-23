package mitaoemate.themes.notebook

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// Drawn in black and recoloured by `Icon(tint = ...)`, the same way Lucide vectors are tinted.
private val Ink = SolidColor(Color.Black)

/** Fountain-pen stroke: slightly lighter than Lucide's 2 so the hand-drawn details stay open. */
private const val PEN = 1.9f

/** Closed circle as two arcs, for stroked rings and filled ink dots. */
private fun circle(cx: Float, cy: Float, r: Float): String =
    "M${cx - r} ${cy}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0z"

/** Concave four-point nib star centred on ([cx], [cy]). */
private fun nibStar(cx: Float, cy: Float, arm: Float): String {
    val k = arm * 0.22f
    return "M$cx ${cy - arm}" +
        "Q${cx + k} ${cy - k} ${cx + arm} $cy" +
        "Q${cx + k} ${cy + k} $cx ${cy + arm}" +
        "Q${cx - k} ${cy + k} ${cx - arm} $cy" +
        "Q${cx - k} ${cy - k} $cx ${cy - arm}Z"
}

private fun penIcon(name: String, strokes: List<String>, fills: List<String> = emptyList()): ImageVector =
    ImageVector.Builder(
        name = "Notebook.$name",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).apply {
        strokes.forEach {
            addPath(
                pathData = addPathNodes(it),
                stroke = Ink,
                strokeLineWidth = PEN,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        fills.forEach { addPath(pathData = addPathNodes(it), fill = Ink) }
    }.build()

/** Spiral-bound planner page: three rings on top, a slot column and two booked rows. */
private val TimetableIcon: ImageVector by lazy {
    penIcon(
        "Timetable",
        listOf(
            "M6 4.5h12a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6.5a2 2 0 0 1 2-2z",
            "M8 2.5v4",
            "M12 2.5v4",
            "M16 2.5v4",
            "M9 10v11",
            "M12 13h5",
            "M12 17h3",
        ),
    )
}

/** Calendar leaf with a dog-eared corner and one day ringed in ink. */
private val CalendarIcon: ImageVector by lazy {
    penIcon(
        "Calendar",
        listOf(
            "M5 4h14a2 2 0 0 1 2 2v10l-5 5H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z",
            "M21 16h-3a2 2 0 0 0-2 2v3",
            "M8 2v4",
            "M16 2v4",
            "M3 10h18",
            circle(9.5f, 15f, 2.2f),
        ),
    )
}

/** Inked approval stamp: a ring with a bold check and a couple of ink spatters. */
private val AttendanceIcon: ImageVector by lazy {
    penIcon(
        "Attendance",
        listOf(circle(12f, 12f, 8.6f), "M7.9 12.3l2.8 2.8 5.5-5.8"),
        listOf(circle(20.7f, 4.1f, 0.95f), circle(3.4f, 20.2f, 0.75f)),
    )
}

/** Three index cards and a fountain-pen nib in the fourth corner. */
private val MoreIcon: ImageVector by lazy {
    penIcon(
        "More",
        listOf(
            "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
            "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            "M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            "M17.5 2.8l3.5 3.9-3.5 3.9-3.5-3.9z",
        ),
        listOf(circle(17.5f, 6.7f, 0.9f)),
    )
}

/** Tuning knobs riding on three ruled lines. */
private val SettingsIcon: ImageVector by lazy {
    penIcon(
        "Settings",
        listOf(
            "M4 6h3", "M11 6h9", circle(9f, 6f, 2f),
            "M4 12h9", "M17 12h3", circle(15f, 12f, 2f),
            "M4 18h1", "M9 18h11", circle(7f, 18f, 2f),
        ),
    )
}

/** Exam clipboard: clip, two answer lines and a ticked final answer. */
private val ExamsIcon: ImageVector by lazy {
    penIcon(
        "Exams",
        listOf(
            "M9 2.5h6a1 1 0 0 1 1 1v1.5a1 1 0 0 1-1 1H9a1 1 0 0 1-1-1V3.5a1 1 0 0 1 1-1z",
            "M8 4.2H6.5a2 2 0 0 0-2 2V20a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2V6.2a2 2 0 0 0-2-2H16",
            "M8 10.5h8",
            "M8 14h5",
            "M8.5 18l1.4 1.4 2.6-2.6",
        ),
    )
}

/** Bar chart on graph paper with a starred best score. */
private val MarksIcon: ImageVector by lazy {
    penIcon(
        "Marks",
        listOf("M4 3.5V20h16.5", "M8.5 16.5v-4", "M12.5 16.5v-8", "M16.5 16.5v-5.5"),
        listOf(nibStar(18.8f, 5f, 2.6f)),
    )
}

/** Mortarboard with its tassel and a small nib star for the grade. */
private val GradesIcon: ImageVector by lazy {
    penIcon(
        "Grades",
        listOf(
            "M2.5 9.5L12 5l9.5 4.5L12 14z",
            "M6.5 11.5v4.3c0 1.4 2.5 3 5.5 3s5.5-1.6 5.5-3v-4.3",
            "M21.5 9.5v4.5",
        ),
        listOf(nibStar(21.5f, 17.2f, 2f)),
    )
}

/** Folded page with written lines and an index tab sticking out of the spine. */
private val DocsIcon: ImageVector by lazy {
    penIcon(
        "Docs",
        listOf(
            "M7 3h8.5L20 7.5V19a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M15 3v4a1 1 0 0 0 1 1h4",
            "M9 12.5h7",
            "M9 16.5h4.5",
            "M5 8H3.5a1 1 0 0 0-1 1v2a1 1 0 0 0 1 1H5",
        ),
    )
}

/** Student ID card: photo, shoulders and two ruled detail lines. */
private val ProfileIcon: ImageVector by lazy {
    penIcon(
        "Profile",
        listOf(
            "M4 5h16a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2z",
            circle(8.5f, 10.3f, 2f),
            "M5.5 15.8a3 3 0 0 1 6 0",
            "M14.5 10h4",
            "M14.5 14h2.5",
        ),
    )
}

/** Open textbook with a ribbon bookmark on the right page. */
private val CourseRegisteredIcon: ImageVector by lazy {
    penIcon(
        "CourseRegistered",
        listOf(
            "M12 6.5C10 5 7 4.5 3 5v13c4-0.5 7 0 9 1.5",
            "M12 6.5c2-1.5 5-2 9-1.5v13c-4-0.5-7 0-9 1.5",
            "M12 6.5v13",
            "M15.5 5.1V10l1.5-1.2 1.5 1.2V4.7",
        ),
    )
}

/** University hall: pediment, four columns and the steps. */
private val PortalIcon: ImageVector by lazy {
    penIcon(
        "Portal",
        listOf(
            "M3 9l9-5 9 5z",
            "M6 11.5V17.5",
            "M10 11.5V17.5",
            "M14 11.5V17.5",
            "M18 11.5V17.5",
            "M4.5 17.5h15",
            "M3 20.5h18",
        ),
    )
}

/** House sketched in ink, nib star in the window. */
private val DashboardIcon: ImageVector by lazy {
    penIcon(
        "Dashboard",
        listOf("M3.5 11L12 4l8.5 7", "M6 9.5V20a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V9.5", "M10 21v-5.5h4V21"),
        listOf(nibStar(12f, 11.5f, 2f)),
    )
}

/** Assignment list: ticked boxes on a ruled page. */
private val AssignmentsIcon: ImageVector by lazy {
    penIcon(
        "Assignments",
        listOf(
            "M6 3.5h12a2 2 0 0 1 2 2V19a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5.5a2 2 0 0 1 2-2z",
            "M7.5 9.5l1.4 1.4L11.5 8",
            "M13.5 9.5H17",
            "M7.5 14.5l1.4 1.4l2.6-2.9",
            "M13.5 14.5H17",
            "M7.5 18.5H14",
        ),
    )
}

/** Exam registration form with one bold ticked answer. */
private val ExamRegistrationIcon: ImageVector by lazy {
    penIcon(
        "ExamRegistration",
        listOf(
            "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z",
            "M14 3v5h5",
            "M8.5 9.5h4",
            "M8.5 15l2.2 2.2L15 12.5",
        ),
        listOf(circle(17.8f, 18.2f, 0.85f)),
    )
}

/** Admit card on a string, barcode ticks along the foot. */
private val AdmitCardIcon: ImageVector by lazy {
    penIcon(
        "AdmitCard",
        listOf(
            "M9 3l3 4 3-4",
            "M4 9h16a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a1 1 0 0 1 1-1z",
            circle(8.5f, 14f, 2f),
            "M13.5 13H18",
            "M13.5 16.5h3",
            "M5.5 19.5v-1.5",
            "M8 19.5v-1.5",
        ),
    )
}

/** Briefcase with a nib-star clasp. */
private val PlacementIcon: ImageVector by lazy {
    penIcon(
        "Placement",
        listOf(
            "M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2",
            "M4 7h16a1 1 0 0 1 1 1v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a1 1 0 0 1 1-1z",
            "M3 13h7",
            "M14 13h7",
        ),
        listOf(nibStar(12f, 13f, 2.2f)),
    )
}

/** Fountain pen nib over a written line. */
private val WriteIcon: ImageVector by lazy {
    penIcon(
        "Write",
        listOf(
            "M5 19l1.2-4.8L17 3.5a2.1 2.1 0 0 1 3 3L9.2 17.2z",
            "M15 5.5l3 3",
            "M4 21.5h12",
        ),
        listOf(circle(19.5f, 19.5f, 0.9f)),
    )
}

/** Mentor portrait with a guiding nib star. */
private val MentorIcon: ImageVector by lazy {
    penIcon(
        "Mentor",
        listOf(
            circle(10.5f, 9f, 3.6f),
            "M4 21c0.6-3.8 3.2-5.8 6.5-5.8c2 0 3.8 0.7 5 2",
        ),
        listOf(nibStar(18.5f, 6.5f, 2.8f)),
    )
}

/** Margin flag on a ruled pole. */
private val GrievanceIcon: ImageVector by lazy {
    penIcon(
        "Grievance",
        listOf("M6 21.5V4", "M6 5h12l-2.5 3.5L18 12H6"),
        listOf(circle(6f, 3.5f, 1f)),
    )
}

/** Speech bubble with a starred remark. */
private val FeedbackIcon: ImageVector by lazy {
    penIcon(
        "Feedback",
        listOf("M21 12a8 8 0 0 1-8 8H5l-2 2V12a8 8 0 0 1 8-8h2a8 8 0 0 1 8 8z"),
        listOf(nibStar(12f, 12f, 3f)),
    )
}

/** Student record page: photo, ruled details, ink seal. */
private val StudentDetailIcon: ImageVector by lazy {
    penIcon(
        "StudentDetail",
        listOf(
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            circle(8.5f, 9.5f, 2f),
            "M13.5 8.5H18",
            "M13.5 12H18",
            "M6.5 16.5h7",
        ),
        listOf(nibStar(17.5f, 17f, 1.9f)),
    )
}

/** Notebook replacement for a nav or hub feature id, or null to keep the default Lucide icon. */
internal fun notebookIcon(featureId: String): ImageVector? = when (featureId) {
    "timetable", "p_tt" -> TimetableIcon
    "attendance", "p_att" -> AttendanceIcon
    "more", "p_more" -> MoreIcon
    "settings" -> SettingsIcon
    "exams" -> ExamsIcon
    "marks" -> MarksIcon
    "grades" -> GradesIcon
    "calendar" -> CalendarIcon
    "docs" -> DocsIcon
    "profile" -> ProfileIcon
    "course-registered" -> CourseRegisteredIcon
    "dashboard" -> DashboardIcon
    "assignments" -> AssignmentsIcon
    "exam-registration" -> ExamRegistrationIcon
    "admit-card" -> AdmitCardIcon
    "placement" -> PlacementIcon
    "write" -> WriteIcon
    "mentor" -> MentorIcon
    "grievance" -> GrievanceIcon
    "feedback" -> FeedbackIcon
    "student-detail" -> StudentDetailIcon
    "erp", "erp" -> PortalIcon
    else -> null
}
