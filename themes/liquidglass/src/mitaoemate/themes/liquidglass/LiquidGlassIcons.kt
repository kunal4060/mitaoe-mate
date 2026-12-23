package mitaoemate.themes.liquidglass

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// Drawn in black and recoloured by `Icon(tint = ...)`, like the Lucide vectors they replace.
private val Ink = SolidColor(Color.Black)

/** Filled droplet highlight centred on ([cx], [cy]); the specular dot every glass glyph carries. */
private fun droplet(cx: Float, cy: Float, r: Float = 1.1f): String =
    "M${cx - r} ${cy}a$r $r 0 1 0 ${2 * r} 0a$r $r 0 1 0 ${-2 * r} 0z"

/**
 * 24×24 liquid-glass glyph: soft rounded strokes (the pack's lens language) with one filled
 * droplet highlight, so the tint covers it as a solid specular point.
 */
private fun glassIcon(name: String, strokes: List<String>, fills: List<String> = emptyList()): ImageVector =
    ImageVector.Builder(
        name = "LiquidGlass.$name",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).apply {
        strokes.forEach {
            addPath(
                pathData = addPathNodes(it),
                stroke = Ink,
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        fills.forEach { addPath(pathData = addPathNodes(it), fill = Ink) }
    }.build()

private const val CALENDAR_BODY =
    "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"
private val CALENDAR_STROKES = listOf(CALENDAR_BODY, "M8 2v4", "M16 2v4", "M3 10h18")

private val TimetableIcon: ImageVector by lazy {
    glassIcon(
        "Timetable",
        CALENDAR_STROKES + listOf("M7 14.5h4", "M7 18h7"),
        listOf(droplet(17f, 14.5f)),
    )
}

private val CalendarIcon: ImageVector by lazy {
    glassIcon("Calendar", CALENDAR_STROKES, listOf(droplet(12f, 16f, 1.6f)))
}

private val AttendanceIcon: ImageVector by lazy {
    glassIcon(
        "Attendance",
        listOf("M20 12a8 8 0 1 1-16 0a8 8 0 1 1 16 0z", "M8.5 12.5l2.5 2.5 4.5-5"),
        listOf(droplet(18.5f, 5.5f)),
    )
}

private val MoreIcon: ImageVector by lazy {
    glassIcon(
        "More",
        listOf(
            "M4 4h6a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z",
            "M4 14h6a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            "M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
        ),
        listOf(droplet(17.5f, 7.5f, 2.2f)),
    )
}

private val SettingsIcon: ImageVector by lazy {
    glassIcon(
        "Settings",
        listOf("M4 7h9", "M17 7h3", "M4 12h3", "M11 12h9", "M4 17h11", "M19 17h1"),
        listOf(droplet(15f, 7f, 1.7f), droplet(9f, 12f, 1.7f), droplet(17f, 17f, 1.7f)),
    )
}

private val ExamsIcon: ImageVector by lazy {
    glassIcon(
        "Exams",
        listOf(
            "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z",
            "M14 3v5h5",
            "M8.5 13h7",
            "M8.5 17h4.5",
        ),
        listOf(droplet(16.5f, 17f)),
    )
}

private val MarksIcon: ImageVector by lazy {
    glassIcon(
        "Marks",
        listOf("M4 4v16h16", "M8.5 16v-4", "M12.5 16V8.5", "M16.5 16v-6"),
        listOf(droplet(18.5f, 5.5f)),
    )
}

private val GradesIcon: ImageVector by lazy {
    glassIcon(
        "Grades",
        listOf(
            "M6 9H4.5a2.5 2.5 0 0 1 0-5H6",
            "M18 9h1.5a2.5 2.5 0 0 0 0-5H18",
            "M4 22h16",
            "M10 14.66V17c0 0.55-0.47 0.98-0.97 1.21C7.85 18.75 7 20.24 7 22",
            "M14 14.66V17c0 0.55 0.47 0.98 0.97 1.21C16.15 18.75 17 20.24 17 22",
            "M18 2H6v7a6 6 0 0 0 12 0V2z",
        ),
        listOf(droplet(12f, 7.5f, 1.5f)),
    )
}

private val DocsIcon: ImageVector by lazy {
    glassIcon(
        "Docs",
        listOf(
            "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
            "M3 11h18",
            "M7 15.5h6",
        ),
        listOf(droplet(16.5f, 15.5f)),
    )
}

private val ProfileIcon: ImageVector by lazy {
    glassIcon(
        "Profile",
        listOf(
            "M16.5 10a4.5 4.5 0 1 1-9 0a4.5 4.5 0 1 1 9 0z",
            "M4.5 20.5c0.8-3.6 3.8-5.5 7.5-5.5s6.7 1.9 7.5 5.5",
        ),
        listOf(droplet(18.5f, 5f)),
    )
}

private val PortalIcon: ImageVector by lazy {
    glassIcon(
        "Portal",
        listOf(
            "M4 5h16a1 1 0 0 1 1 1v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a1 1 0 0 1 1-1z",
            "M3 9.5h18",
            "M7 14.5h7",
            "M7 17.5h4.5",
        ),
        listOf(droplet(6f, 7.2f, 0.9f), droplet(16.5f, 16f)),
    )
}

private val CourseRegisteredIcon: ImageVector by lazy {
    glassIcon(
        "CourseRegistered",
        listOf(
            "M12 6.5C10 5 7 4.5 3 5v13c4-0.5 7 0 9 1.5",
            "M12 6.5c2-1.5 5-2 9-1.5v13c-4-0.5-7 0-9 1.5",
            "M12 6.5v13",
        ),
        listOf(droplet(17.5f, 10f)),
    )
}

private val DashboardIcon: ImageVector by lazy {
    glassIcon(
        "Dashboard",
        listOf("M3.5 11L12 4l8.5 7", "M6 9.5V20a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V9.5", "M10 21v-5.5h4V21"),
        listOf(droplet(12f, 11.5f)),
    )
}

private val AssignmentsIcon: ImageVector by lazy {
    glassIcon(
        "Assignments",
        listOf(
            "M9 4H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2",
            "M8.5 11l1.5 1.5L13 9.5",
            "M15 11h2",
            "M8.5 16l1.5 1.5L13 14.5",
            "M15 16h2",
        ),
        listOf(droplet(12f, 4f, 1.5f)),
    )
}

private val ExamRegistrationIcon: ImageVector by lazy {
    glassIcon(
        "ExamRegistration",
        listOf(
            "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z",
            "M14 3v5h5",
            "M9 15l2 2 4-4.5",
        ),
        listOf(droplet(12f, 9f)),
    )
}

private val AdmitCardIcon: ImageVector by lazy {
    glassIcon(
        "AdmitCard",
        listOf(
            "M9 3l3 4 3-4",
            "M4 9h16a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a1 1 0 0 1 1-1z",
            "M6.5 14a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
            "M13.5 13h4.5",
            "M13.5 16.5h3",
        ),
        listOf(droplet(18.5f, 18.5f, 0.95f)),
    )
}

private val PlacementIcon: ImageVector by lazy {
    glassIcon(
        "Placement",
        listOf(
            "M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2",
            "M4 7h16a1 1 0 0 1 1 1v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a1 1 0 0 1 1-1z",
            "M3 13h7",
            "M14 13h7",
        ),
        listOf(droplet(12f, 13f, 1.5f)),
    )
}

private val WriteIcon: ImageVector by lazy {
    glassIcon(
        "Write",
        listOf("M4 20l1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z", "M14.5 6.5l3 3", "M4 22.5h11"),
        listOf(droplet(19.5f, 19.5f)),
    )
}

private val MentorIcon: ImageVector by lazy {
    glassIcon(
        "Mentor",
        listOf(
            "M7 10a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0z",
            "M3.5 21c0-3.6 3.1-5.5 7-5.5c2 0 3.8 0.5 5 1.6",
        ),
        listOf(droplet(18.5f, 6.5f, 1.7f)),
    )
}

private val GrievanceIcon: ImageVector by lazy {
    glassIcon(
        "Grievance",
        listOf("M6 21.5V4", "M6 5h12l-2.5 3.5L18 12H6"),
        listOf(droplet(6f, 3.5f, 1.2f)),
    )
}

private val FeedbackIcon: ImageVector by lazy {
    glassIcon(
        "Feedback",
        listOf("M21 12a8 8 0 0 1-8 8H5l-2 2V12a8 8 0 0 1 8-8h2a8 8 0 0 1 8 8z"),
        listOf(droplet(8.5f, 12f, 1.2f), droplet(12f, 12f, 1.2f), droplet(15.5f, 12f, 1.2f)),
    )
}

private val StudentDetailIcon: ImageVector by lazy {
    glassIcon(
        "StudentDetail",
        listOf(
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M6.5 9.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
            "M13.5 8.5H18",
            "M13.5 12H18",
            "M6.5 17H14",
        ),
        listOf(droplet(17.5f, 17f)),
    )
}

/** Liquid-glass replacement for a nav or hub feature id, or null to keep the default Lucide icon. */
internal fun liquidGlassIcon(featureId: String): ImageVector? = when (featureId) {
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
    "erp", "erp" -> PortalIcon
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
    else -> null
}
