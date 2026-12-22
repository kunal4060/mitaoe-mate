package mitaoemate.features.grades

import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.PdfTable
import mitaoemate.data.Settings
import mitaoemate.platform.Platform

internal suspend fun gradesPdf(flow: String): String? {
    // Capture the account before the await: a sign-out/sign-in during
    // it must not export the previous account's history under the new
    // account (or drop/keep the demo label for the wrong one).
    val account = AppStore.view.account
    // Nobody signed in: a cached history can only be a previous
    // account's, so there is nothing of the current user's to export.
    // Trimmed, as everywhere else demo identity is judged: a padded
    // " DEMO2026 " is still the demo account and must keep its label.
    val owner = account.username?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    // Bridge switch (GradesPage.kt): the legacy cache this reads
    // is the demo bundle's shape, so only the explicit demo account
    // exports it; a real account exports nothing until the bridge
    // record lands, never legacy data under a real name.
    if (gradesDataSource(account.demo, owner) != GradesDataSource.DemoBundle) return null
    val h = AppCore.await().cachedGradeHistory(flow) ?: return null
    if (!owner.equals(AppStore.view.account.username?.trim(), ignoreCase = true)) return null
    // Identity, not standing (as in WrappedCard/DemoDataLabel):
    // DEMO2026 named before its standing
    // flips to Demo must still be labelled fictional, and a real
    // username must never be labelled demo on a stale standing.
    val demo = owner.equals("DEMO2026", ignoreCase = true)
    val insights = Settings.current.calculatedInsights
    return Platform.pdf.write(
        "grade-history",
        "Grade history",
        listOfNotNull(
            "Demo data — not your ERP data; these grades are fictional.".takeIf { demo },
            listOf(pdfText(h.name, 200), pdfText(h.regNo, 64)).filter { it.isNotEmpty() }.joinToString("  ·  ").ifEmpty { null },
            // Blank figures are left out, not printed as empty gaps.
            listOfNotNull(
                pdfText(h.cgpa, 32).takeIf { it.isNotEmpty() }?.let { "CGPA $it" },
                pdfText(h.creditsEarned, 32).takeIf { it.isNotEmpty() }?.let { earned ->
                    pdfText(h.creditsRegistered, 32).takeIf { it.isNotEmpty() }?.let { registered ->
                        "$earned of $registered credits earned"
                    }
                },
                // Count what the tables below actually list, so a
                // drifted courseCount cannot print "-5 courses" or
                // disagree with the rows in the same PDF.
                h.sessions.sumOf { it.courses.size }.let { n -> "$n ${if (n == 1) "course" else "courses"}" },
            ).joinToString("  ·  "),
        ),
        // A session with no courses is an empty titled table, not data.
        h.sessions.filter { it.courses.isNotEmpty() }.map { s ->
            PdfTable(
                // A blank label must not leave a leading separator, and
                // a non-finite or out-of-scale GPA must not print as
                // "GPA NaN" / "GPA 100.00".
                listOfNotNull(
                    // Blank label is "Other", as on screen: an untitled
                    // table left its courses ungrouped in the export.
                    pdfText(s.label, 64).ifEmpty { "Other" },
                    if (insights) s.gpa?.takeIf { it.isFinite() && it in 0.0..10.0 }?.let { "GPA ${it.fixed2()}" } else null,
                ).joinToString("  ·  "),
                listOf("CODE", "COURSE", "TYPE", "CREDITS", "GRADE"),
                listOf(1.3f, 5f, 0.8f, 1f, 0.8f),
                s.courses.map { c -> listOf(pdfText(c.code, 64), pdfText(c.title, 200), pdfText(c.distribution, 64), c.credits?.takeIf { it.isFinite() && it >= 0.0 }?.creditsLabel().orEmpty(), pdfText(c.grade, 16)) },
            )
        },
    )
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
