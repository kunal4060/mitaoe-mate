package mitaoemate.features.grades

import mitaoemate.data.AppCore
import mitaoemate.data.PdfTable
import mitaoemate.data.Settings
import mitaoemate.platform.Platform

internal suspend fun gradesPdf(flow: String): String? {
    val h = AppCore.await().cachedGradeHistory(flow) ?: return null
    val insights = Settings.current.calculatedInsights
    return Platform.pdf.write(
        "grade-history",
        "Grade history",
        listOf(
            listOf(h.name, h.regNo).filter { it.isNotEmpty() }.joinToString("  ·  "),
            "CGPA ${h.cgpa}  ·  ${h.creditsEarned} of ${h.creditsRegistered} credits earned  ·  ${h.courseCount} courses",
        ),
        h.sessions.map { s ->
            PdfTable(
                listOfNotNull(s.label, if (insights) s.gpa?.let { "GPA ${it.fixed2()}" } else null).joinToString("  ·  "),
                listOf("CODE", "COURSE", "TYPE", "CREDITS", "GRADE"),
                listOf(1.3f, 5f, 0.8f, 1f, 0.8f),
                s.courses.map { c -> listOf(c.code, c.title, c.distribution, c.credits?.let { it.fixed(1) }.orEmpty(), c.grade) },
            )
        },
    )
}
