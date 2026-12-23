package mitaoemate.themes.holiday

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// Icons are drawn in black and recoloured by `Icon(tint = ...)`, matching how Lucide vectors are tinted.
private val Ink = SolidColor(Color.Black)

private const val CALENDAR_BODY =
    "M5 4h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z"
private val CALENDAR_STROKES = listOf(CALENDAR_BODY, "M8 2v4", "M16 2v4", "M3 10h18")

/** Concave 4-point New Year sparkle centred on ([cx], [cy]); filled so it stays crisp at 21–24dp. */
private fun sparkle(cx: Float, cy: Float, arm: Float): String {
    val k = arm * 0.2f
    return "M$cx ${cy - arm}" +
        "Q${cx + k} ${cy - k} ${cx + arm} $cy" +
        "Q${cx + k} ${cy + k} $cx ${cy + arm}" +
        "Q${cx - k} ${cy + k} ${cx - arm} $cy" +
        "Q${cx - k} ${cy - k} $cx ${cy - arm}Z"
}

private fun festiveIcon(name: String, strokes: List<String>, fills: List<String> = emptyList()): ImageVector =
    ImageVector.Builder(
        name = "Holiday.$name",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).apply {
        strokes.forEach {
            addPath(
                pathData = addPathNodes(it),
                stroke = Ink,
                strokeLineWidth = 2f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            )
        }
        fills.forEach { addPath(pathData = addPathNodes(it), fill = Ink) }
    }.build()

/** Calendar crowned with a midnight sparkle where the day grid would sit. */
private val TimetableIcon: ImageVector by lazy {
    festiveIcon("Timetable", CALENDAR_STROKES, listOf(sparkle(12f, 16f, 3.4f)))
}

/** Winter calendar carrying a six-arm snowflake. */
private val CalendarIcon: ImageVector by lazy {
    festiveIcon(
        "Calendar",
        CALENDAR_STROKES + listOf("M12 13v6", "M9.4 14.5l5.2 3", "M14.6 14.5l-5.2 3"),
    )
}

/** Ribbon rosette with a check and a small star caught on its corner. */
private val AttendanceIcon: ImageVector by lazy {
    festiveIcon(
        "Attendance",
        listOf(
            "M18 8a6 6 0 1 1-12 0a6 6 0 1 1 12 0z",
            "M9.5 8l1.75 1.75L14.5 6.5",
            "M15.48 12.89l1.51 8.53a0.5 0.5 0 0 1-0.81 0.47l-3.58-2.69a1 1 0 0 0-1.2 0l-3.59 2.69a0.5 0.5 0 0 1-0.81-0.47l1.51-8.53",
        ),
        listOf(sparkle(20.5f, 3.5f, 2.2f)),
    )
}

/** Three frosted tiles and one outlined New Year sparkle in the corner. */
private val MoreIcon: ImageVector by lazy {
    festiveIcon(
        "More",
        listOf(
            "M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z",
            "M4 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            "M15 14h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-5a1 1 0 0 1-1-1v-5a1 1 0 0 1 1-1z",
            sparkle(17.5f, 6.5f, 4f),
        ),
    )
}

/** Gear whose hub is a gold star instead of a plain ring. */
private val SettingsIcon: ImageVector by lazy {
    festiveIcon(
        "Settings",
        listOf(
            "M12.22 2h-0.44a2 2 0 0 0-2 2v0.18a2 2 0 0 1-1 1.73l-0.43 0.25a2 2 0 0 1-2 0l-0.15-0.08" +
                "a2 2 0 0 0-2.73 0.73l-0.22 0.38a2 2 0 0 0 0.73 2.73l0.15 0.1a2 2 0 0 1 1 1.72v0.51" +
                "a2 2 0 0 1-1 1.74l-0.15 0.09a2 2 0 0 0-0.73 2.73l0.22 0.38a2 2 0 0 0 2.73 0.73l0.15-0.08" +
                "a2 2 0 0 1 2 0l0.43 0.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h0.44a2 2 0 0 0 2-2v-0.18" +
                "a2 2 0 0 1 1-1.73l0.43-0.25a2 2 0 0 1 2 0l0.15 0.08a2 2 0 0 0 2.73-0.73l0.22-0.39" +
                "a2 2 0 0 0-0.73-2.73l-0.15-0.08a2 2 0 0 1-1-1.74v-0.5a2 2 0 0 1 1-1.74l0.15-0.09" +
                "a2 2 0 0 0 0.73-2.73l-0.22-0.38a2 2 0 0 0-2.73-0.73l-0.15 0.08a2 2 0 0 1-2 0l-0.43-0.25" +
                "a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",
        ),
        listOf(sparkle(12f, 12f, 3.6f)),
    )
}

/** Rolled scroll sealed with a sparkle. */
private val ExamsIcon: ImageVector by lazy {
    festiveIcon(
        "Exams",
        listOf(
            "M19 17V5a2 2 0 0 0-2-2H4",
            "M8 21h12a2 2 0 0 0 2-2v-1a1 1 0 0 0-1-1H11a1 1 0 0 0-1 1v1a2 2 0 1 1-4 0V5a2 2 0 1 0-4 0v2" +
                "a1 1 0 0 0 1 1h3",
        ),
        listOf(sparkle(12.5f, 10f, 3.2f)),
    )
}

/** Champagne trophy with a star rising in the cup. */
private val GradesIcon: ImageVector by lazy {
    festiveIcon(
        "Grades",
        listOf(
            "M6 9H4.5a2.5 2.5 0 0 1 0-5H6",
            "M18 9h1.5a2.5 2.5 0 0 0 0-5H18",
            "M4 22h16",
            "M10 14.66V17c0 0.55-0.47 0.98-0.97 1.21C7.85 18.75 7 20.24 7 22",
            "M14 14.66V17c0 0.55 0.47 0.98 0.97 1.21C16.15 18.75 17 20.24 17 22",
            "M18 2H6v7a6 6 0 0 0 12 0V2z",
        ),
        listOf(sparkle(12f, 7.6f, 2.8f)),
    )
}

/** Open gift-list book with a sparkle bookmark. */
private val CourseRegisteredIcon: ImageVector by lazy {
    festiveIcon(
        "CourseRegistered",
        listOf(
            "M12 6.5C10 5 7 4.5 3 5v13c4-0.5 7 0 9 1.5",
            "M12 6.5c2-1.5 5-2 9-1.5v13c-4-0.5-7 0-9 1.5",
            "M12 6.5v13",
        ),
        listOf(sparkle(17.5f, 10f, 2.2f)),
    )
}

/** Snow-roofed house with a star in the window. */
private val DashboardIcon: ImageVector by lazy {
    festiveIcon(
        "Dashboard",
        listOf("M3.5 11L12 4l8.5 7", "M6 9.5V20a1 1 0 0 0 1 1h10a1 1 0 0 0 1-1V9.5", "M10 21v-6h4v6"),
        listOf(sparkle(12f, 11.5f, 2f)),
    )
}

/** Checklist clipboard with a sparkle clip. */
private val AssignmentsIcon: ImageVector by lazy {
    festiveIcon(
        "Assignments",
        listOf(
            "M9 4H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2h-2",
            "M8.5 11l1.5 1.5L13 9.5",
            "M15 11h2",
            "M8.5 16l1.5 1.5L13 14.5",
            "M15 16h2",
        ),
        listOf(sparkle(12f, 4f, 2.4f)),
    )
}

/** Sealed exam sheet: one big tick under a sparkle. */
private val ExamRegistrationIcon: ImageVector by lazy {
    festiveIcon(
        "ExamRegistration",
        listOf(
            "M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z",
            "M14 3v5h5",
            "M9 15l2 2 4-4.5",
        ),
        listOf(sparkle(12f, 9f, 2.2f)),
    )
}

/** Admit card on a lanyard, sparkle chip. */
private val AdmitCardIcon: ImageVector by lazy {
    festiveIcon(
        "AdmitCard",
        listOf(
            "M9 3l3 4 3-4",
            "M4 9h16a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-9a1 1 0 0 1 1-1z",
            "M6.5 14a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
            "M13.5 13h4.5",
            "M13.5 16.5h3",
        ),
        listOf(sparkle(18.5f, 18.5f, 1.8f)),
    )
}

/** Briefcase with a star clasp. */
private val PlacementIcon: ImageVector by lazy {
    festiveIcon(
        "Placement",
        listOf(
            "M9 7V5a2 2 0 0 1 2-2h2a2 2 0 0 1 2 2v2",
            "M4 7h16a1 1 0 0 1 1 1v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a1 1 0 0 1 1-1z",
            "M3 13h18",
        ),
        listOf(sparkle(12f, 13f, 2.4f)),
    )
}

/** Pencil writing a sparkle trail. */
private val WriteIcon: ImageVector by lazy {
    festiveIcon(
        "Write",
        listOf("M4 20l1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z", "M14.5 6.5l3 3", "M4 22.5h11"),
        listOf(sparkle(19.5f, 19.5f, 2f)),
    )
}

/** Mentor with a guiding star at the shoulder. */
private val MentorIcon: ImageVector by lazy {
    festiveIcon(
        "Mentor",
        listOf(
            "M7 10a3.5 3.5 0 1 0 7 0a3.5 3.5 0 1 0-7 0z",
            "M3.5 21c0-3.6 3.1-5.5 7-5.5c2 0 3.8 0.5 5 1.6",
        ),
        listOf(sparkle(18.5f, 6.5f, 3f)),
    )
}

/** Flag with a sparkle finial. */
private val GrievanceIcon: ImageVector by lazy {
    festiveIcon(
        "Grievance",
        listOf("M6 21.5V4", "M6 5h12l-2.5 3.5L18 12H6"),
        listOf(sparkle(6f, 3.5f, 1.9f)),
    )
}

/** Speech bubble carrying a star rating. */
private val FeedbackIcon: ImageVector by lazy {
    festiveIcon(
        "Feedback",
        listOf("M21 12a8 8 0 0 1-8 8H5l-2 2V12a8 8 0 0 1 8-8h2a8 8 0 0 1 8 8z"),
        listOf(sparkle(12f, 12f, 3.2f)),
    )
}

/** Student detail card with a sparkle seal. */
private val StudentDetailIcon: ImageVector by lazy {
    festiveIcon(
        "StudentDetail",
        listOf(
            "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z",
            "M6.5 9.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0z",
            "M13.5 8.5H18",
            "M13.5 12H18",
            "M6.5 17H14",
        ),
        listOf(sparkle(17.5f, 17f, 2f)),
    )
}

/** Festive replacement for a nav or hub feature id, or null to keep the default Lucide icon. */
internal fun holidayIcon(featureId: String): ImageVector? = when (featureId) {
    "timetable", "p_tt" -> TimetableIcon
    "attendance", "p_att" -> AttendanceIcon
    "more", "p_more" -> MoreIcon
    "settings" -> SettingsIcon
    "exams" -> ExamsIcon
    "grades" -> GradesIcon
    "calendar" -> CalendarIcon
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
