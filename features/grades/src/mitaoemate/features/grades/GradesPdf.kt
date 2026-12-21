package mitaoemate.features.grades

import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.username
import mitaoemate.data.demo
import mitaoemate.data.PdfTable
import mitaoemate.data.Settings
import mitaoemate.platform.Platform

internal suspend fun gradesPdf(flow: String): String? {
    // Capture the account before the await: a sign-out/sign-in during
    // it must not export the previous account's history under the new
    // account (or drop/keep the demo label for the wrong one).
    val account = AppStore.view.account
    val h = AppCore.await().cachedGradeHistory(flow) ?: return null
    if (AppStore.view.account.username != account.username) return null
    val insights = Settings.current.calculatedInsights
    return Platform.pdf.write(
        "grade-history",
        "Grade history",
        listOfNotNull(
            "Demo data — not your ERP data; these grades are fictional.".takeIf { account.demo },
            listOf(h.name, h.regNo).map { it.trim() }.filter { it.isNotEmpty() }.joinToString("  ·  ").ifEmpty { null },
            // Blank figures are left out, not printed as empty gaps.
            listOfNotNull(
                h.cgpa.trim().takeIf { it.isNotEmpty() }?.let { "CGPA $it" },
                if (h.creditsEarned.isNotBlank() && h.creditsRegistered.isNotBlank()) {
                    "${h.creditsEarned.trim()} of ${h.creditsRegistered.trim()} credits earned"
                } else null,
                // Count what the tables below actually list, so a
                // drifted courseCount cannot print "-5 courses" or
                // disagree with the rows in the same PDF.
                h.sessions.sumOf { it.courses.size }.let { n -> "$n ${if (n == 1) "course" else "courses"}" },
            ).joinToString("  ·  "),
        ),
        h.sessions.map { s ->
            PdfTable(
                // A blank label must not leave a leading separator, and
                // a non-finite or out-of-scale GPA must not print as
                // "GPA NaN" / "GPA 100.00".
                listOfNotNull(
                    s.label.trim().takeIf { it.isNotEmpty() },
                    if (insights) s.gpa?.takeIf { it.isFinite() && it in 0.0..10.0 }?.let { "GPA ${it.fixed2()}" } else null,
                ).joinToString("  ·  "),
                listOf("CODE", "COURSE", "TYPE", "CREDITS", "GRADE"),
                listOf(1.3f, 5f, 0.8f, 1f, 0.8f),
                s.courses.map { c -> listOf(c.code, c.title, c.distribution, c.credits?.takeIf { it.isFinite() && it >= 0.0 }?.creditsLabel().orEmpty(), c.grade) },
            )
        },
    )
}
