package mitaoemate.features.grades

import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.PdfTable
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.platform.Platform

/**
 * Results PDF from the bridge record (`ErpResults` via
 * [GradesRecord]): per-semester summary rows exactly as printed,
 * plus course rows when the record carries them. No GPA is
 * recomputed for the export and no planner figure appears —
 * MITAOE's grade-point/CGPA rules are unverified.
 */
internal suspend fun gradesPdf(flow: String): String? {
    // Capture the account before the await: a sign-out/sign-in during
    // it must not export the previous account's results under the new
    // account (or drop/keep the demo label for the wrong one).
    val account = AppStore.view.account
    // Nobody signed in: a cached record can only be a previous
    // account's, so there is nothing of the current user's to export.
    val owner = account.username?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val demo = gradesDataSource(account.demo, owner) == GradesDataSource.DemoBundle
    val data = if (demo) {
        demoGrades
    } else {
        AppCore.await().cachedResults(flow)?.toGradesRecord() ?: return null
    }
    if (!owner.equals(AppStore.view.account.username?.trim(), ignoreCase = true)) return null
    if (!data.isPublished) return null
    return Platform.pdf.write(
        "results",
        "Results",
        listOfNotNull(
            "Demo data — not your ERP data; these results are fictional.".takeIf { demo },
            listOfNotNull(data.semester, data.session)
                .map { pdfText(it, 64) }.filter { it.isNotEmpty() }
                .joinToString("  ·  ").ifEmpty { null },
            listOfNotNull(
                data.cgpa?.takeIf { it.isFinite() }?.let { "CGPA ${it.toDouble().fixed2()}" },
                data.sgpa?.takeIf { it.isFinite() }?.let { "SGPA ${it.toDouble().fixed2()}" },
                data.totalCredits?.takeIf { it.isFinite() }
                    ?.let { "${it.toDouble().creditsLabel()} credits earned" },
            ).joinToString("  ·  ").ifEmpty { null },
            "As printed by ERP.".takeIf { !demo },
        ),
        listOfNotNull(
            data.summaries.takeIf { it.isNotEmpty() }?.let { summaries ->
                PdfTable(
                    "Semester results",
                    listOf("SESSION", "COURSES", "FAILED", "CREDITS", "SGPA", "CGPA"),
                    listOf(1.4f, 1f, 1f, 1.6f, 1f, 1f),
                    summaries.map { s ->
                        listOf(
                            listOfNotNull(s.session, s.section)
                                .map { pdfText(it, 64) }.filter { it.isNotEmpty() }
                                .joinToString(" · "),
                            s.registeredCourses?.toString().orEmpty(),
                            s.failedCourses?.toString().orEmpty(),
                            creditsCell(s),
                            s.sgpa?.takeIf { it.isFinite() }?.toDouble()?.fixed2().orEmpty(),
                            s.cgpa?.takeIf { it.isFinite() }?.toDouble()?.fixed2().orEmpty(),
                        )
                    },
                )
            },
            data.courses.takeIf { it.isNotEmpty() }?.let { courses ->
                PdfTable(
                    "Courses",
                    listOf("CODE", "COURSE", "CREDITS", "GRADE"),
                    listOf(1.3f, 5f, 1f, 0.8f),
                    courses.map { c ->
                        listOf(
                            pdfText(c.courseCode, 64),
                            pdfText(c.courseName.orEmpty(), 200),
                            c.credits?.takeIf { it.isFinite() }?.toDouble()?.creditsLabel().orEmpty(),
                            pdfText(c.grade.orEmpty(), 16),
                        )
                    },
                )
            },
        ),
    )
}

private fun creditsCell(summary: GradesSummaryRecord): String {
    val earned = summary.earnedCredits?.takeIf { it.isFinite() }
    val registered = summary.registeredCredits?.takeIf { it.isFinite() }
    return when {
        earned != null && registered != null ->
            "${earned.toDouble().creditsLabel()} of ${registered.toDouble().creditsLabel()}"
        earned != null -> earned.toDouble().creditsLabel()
        registered != null -> registered.toDouble().creditsLabel()
        else -> ""
    }
}

/**
 * ERP text as exported: controls and line separators become spaces and
 * the bidi marks (ALM/LRM/RLM, embeddings, overrides, isolates) and BOM
 * are dropped, so an exported string cannot display as a different one
 * than it holds. The PDF canvas strips the overrides/isolates and C0/C1
 * controls, but not the direction marks; doing it here also keeps an
 * invisible-only value from counting as present, and the cap keeps a
 * drift-length field out of the file (the canvas only ellipsises the
 * drawing). ZWJ/ZWNJ stay: Indic names need them.
 */
private fun pdfText(raw: String, max: Int): String {
    val out = StringBuilder(minOf(raw.length, max))
    for (ch in raw) {
        when {
            ch == '\u061C' || ch in '\u200E'..'\u200F' || ch in '\u202A'..'\u202E' ||
                ch in '\u2066'..'\u2069' || ch == '\uFEFF' -> Unit
            ch.isISOControl() || ch == '\u2028' || ch == '\u2029' -> out.append(' ')
            else -> out.append(ch)
        }
        if (out.length >= max) break
    }
    // A cap landing inside a surrogate pair must not export half of it.
    return out.toString().trim().take(max).dropLastWhile { it.isHighSurrogate() }
}
