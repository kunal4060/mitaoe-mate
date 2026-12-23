package mitaoemate.themes.cyberpunk

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

// Drawn in black and recoloured by `Icon(tint = ...)`, like the Lucide vectors they replace.
private val Ink = SolidColor(Color.Black)
private const val STROKE = 1.9f

/** 2×2 circuit-node square centred on ([x], [y]). */
private fun node(x: Float, y: Float): String = "M${x - 1f} ${y - 1f}h2v2h-2z"

/**
 * 24×24 wireframe HUD glyph: square-capped, mitred technical strokes over 45° chamfers, plus
 * filled circuit nodes so the tint covers them as solid pixels.
 */
private fun hudIcon(name: String, strokes: List<String>, nodes: List<String> = emptyList(), autoMirror: Boolean = false): ImageVector =
    ImageVector.Builder(
        name = "Cyber.$name",
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
        autoMirror = autoMirror,
    ).apply {
        strokes.forEach {
            addPath(
                pathData = addPathNodes(it),
                stroke = Ink,
                strokeLineWidth = STROKE,
                strokeLineCap = StrokeCap.Square,
                strokeLineJoin = StrokeJoin.Miter,
                strokeLineMiter = 4f,
            )
        }
        nodes.forEach { addPath(pathData = addPathNodes(it), fill = Ink) }
    }.build()

// Asymmetric HUD panel: small cuts top-left/bottom-right, deep cuts top-right/bottom-left.
private const val PANEL = "M4 4H18L21 7V20L20 21H6L3 18V5Z"
private val CalendarFrame = listOf(PANEL, "M8 2V5", "M16 2V5", "M3 9H21")

private val Timetable: ImageVector by lazy {
    hudIcon(
        "Timetable",
        CalendarFrame,
        listOf(node(7.5f, 13f), node(12f, 13f), node(16.5f, 13f), node(7.5f, 17f), node(12f, 17f), node(16.5f, 17f)),
    )
}

private val Calendar: ImageVector by lazy {
    hudIcon("Calendar", CalendarFrame + "M12 11.5L15.5 15L12 18.5L8.5 15Z")
}

private val Attendance: ImageVector by lazy {
    hudIcon("Attendance", listOf("M12 2.5L19.5 5V12.5L12 21L4.5 12.5V5Z", "M8.5 11.5L11 14L15.5 9.5"))
}

private val More: ImageVector by lazy {
    hudIcon(
        "More",
        listOf(
            "M3 5L5 3H10V10H3Z",
            "M14 3H19L21 5V10H14Z",
            "M3 14H10V21H5L3 19Z",
            "M17.5 13.5L21 17L17.5 20.5L14 17Z",
        ),
    )
}

private val Settings: ImageVector by lazy {
    hudIcon(
        "Settings",
        listOf(
            "M9 3.5H15L20.5 9V15L15 20.5H9L3.5 15V9Z",
            "M12 1V3.5",
            "M12 20.5V23",
            "M1 12H3.5",
            "M20.5 12H23",
            "M12 8.5L15.5 12L12 15.5L8.5 12Z",
        ),
    )
}

private val Exams: ImageVector by lazy {
    hudIcon("Exams", listOf("M5 3H14L19 8V21H5Z", "M14 3V8H19", "M8 12H15", "M8 16H12"), listOf(node(16f, 16f)))
}

private val Marks: ImageVector by lazy {
    hudIcon(
        "Marks",
        listOf("M3 3V21H21", "M7.5 17V13", "M11.5 17V9", "M15.5 17V11", "M19.5 17V8"),
        listOf(node(19.5f, 5f)),
    )
}

private val Grades: ImageVector by lazy {
    hudIcon("Grades", listOf("M5 10L12 5L19 10", "M5 15L12 10L19 15", "M5 20L12 15L19 20"))
}

private val Docs: ImageVector by lazy {
    hudIcon("Docs", listOf("M3 4H10L12 6H21V18L18 21H3Z", "M3 10H21", "M7 15H12"), listOf(node(16.5f, 15f)))
}

private val Profile: ImageVector by lazy {
    hudIcon("Profile", listOf("M10 3H14L16 5V9L14 11H10L8 9V5Z", "M4 21V17.5L7 14.5H17L20 17.5V21"))
}

private val Portal: ImageVector by lazy {
    hudIcon(
        "Portal",
        listOf("M12 2L20.5 7V17L12 22L3.5 17V7Z", "M12 7.5V12", "M12 12L8 14.5", "M12 12L16 14.5"),
        listOf(node(12f, 7.5f), node(8f, 14.5f), node(16f, 14.5f)),
    )
}

private val Inspector: ImageVector by lazy {
    hudIcon("Inspector", listOf(PANEL, "M6 15H9L11 10L13.5 17L15.5 13H18"), listOf(node(11f, 10f)))
}

private val CourseRegistered: ImageVector by lazy {
    hudIcon(
        "CourseRegistered",
        listOf("M3 5H9.5L12 7L14.5 5H21V19H14.5L12 21L9.5 19H3Z", "M12 7V21", "M6 10H9", "M15 10H18"),
    )
}

private val Dashboard: ImageVector by lazy {
    hudIcon(
        "Dashboard",
        listOf("M3 11L12 3.5L21 11", "M5.5 9V20.5H18.5V9", "M10 20.5V14.5H14V20.5"),
        listOf(node(12f, 11f)),
    )
}

private val Assignments: ImageVector by lazy {
    hudIcon(
        "Assignments",
        listOf(PANEL, "M8.5 8L10 9.5L13 6.5", "M15 8.5H18", "M8.5 13L10 14.5L13 11.5", "M15 13.5H18", "M8 18H16"),
    )
}

private val ExamRegistration: ImageVector by lazy {
    hudIcon(
        "ExamRegistration",
        listOf("M5 3H14L19 8V21H5Z", "M14 3V8H19", "M8.5 14.5L11 17L15.5 11.5"),
        listOf(node(16.5f, 18f)),
    )
}

private val AdmitCard: ImageVector by lazy {
    hudIcon(
        "AdmitCard",
        listOf("M3 6L5 4H19L21 6V18L19 20H5L3 18Z", "M9 9.5L10.5 11L9 12.5L7.5 11Z", "M13.5 9.5H18", "M13.5 13H16.5", "M6 17H18"),
        listOf(node(8f, 16.5f)),
    )
}

private val Placement: ImageVector by lazy {
    hudIcon(
        "Placement",
        listOf("M9 7V5L10.5 3.5H13.5L15 5V7", "M3 8.5L5 7H19L21 8.5V19L19.5 20.5H4.5L3 19Z", "M3 13H9.5", "M14.5 13H21"),
        listOf(node(12f, 13f)),
    )
}

private val Write: ImageVector by lazy {
    hudIcon(
        "Write",
        listOf("M4 20L5.5 14.5L16 4L20 8L9.5 18.5Z", "M13.5 6.5L17.5 10.5", "M4 22.5H14"),
        listOf(node(18.5f, 18.5f)),
    )
}

private val Mentor: ImageVector by lazy {
    hudIcon(
        "Mentor",
        listOf("M8 4H12L14 6V10L12 12H8L6 10V6Z", "M3 21V17.5L6 14.5H14L17 17.5V21", "M18.5 3.5L20 6L22.5 7.5L20 9L18.5 11.5L17 9L14.5 7.5L17 6Z"),
    )
}

private val Grievance: ImageVector by lazy {
    hudIcon(
        "Grievance",
        listOf("M6 21.5V3.5", "M6 5H19L15.5 9L19 13H6"),
        listOf(node(6f, 3.5f)),
    )
}

private val Feedback: ImageVector by lazy {
    hudIcon(
        "Feedback",
        listOf("M4 4H18L21 7V15L18 18H10L5 21.5V18H4Z", "M8 9H16", "M8 13H13"),
        listOf(node(16.5f, 13f)),
    )
}

private val StudentDetail: ImageVector by lazy {
    hudIcon(
        "StudentDetail",
        listOf(PANEL, "M9 8L10.5 9.5L9 11L7.5 9.5Z", "M13.5 8.5H18", "M13.5 12H18", "M7 16.5H17"),
        listOf(node(9f, 15f)),
    )
}

/** Bespoke angular HUD glyphs for feature and nav ids; each builds once on first use. */
internal object CyberpunkIcons {
    val Arrow: ImageVector by lazy { hudIcon("Arrow", listOf("M4 12H19", "M13 6L19 12L13 18"), autoMirror = true) }
    val Check: ImageVector by lazy { hudIcon("Check", listOf("M4.5 12.5L9.5 17.5L19.5 7")) }

    fun forId(featureId: String): ImageVector? = when (featureId) {
        "timetable", "p_tt" -> Timetable
        "attendance", "p_att" -> Attendance
        "more", "p_more" -> More
        "settings" -> Settings
        "exams" -> Exams
        "marks" -> Marks
        "grades" -> Grades
        "calendar" -> Calendar
        "docs" -> Docs
        "profile" -> Profile
        "erp", "erp" -> Portal
        "course-registered" -> CourseRegistered
        "dashboard" -> Dashboard
        "assignments" -> Assignments
        "exam-registration" -> ExamRegistration
        "admit-card" -> AdmitCard
        "placement" -> Placement
        "write" -> Write
        "mentor" -> Mentor
        "grievance" -> Grievance
        "feedback" -> Feedback
        "student-detail" -> StudentDetail
        "inspector" -> Inspector
        else -> null
    }
}
