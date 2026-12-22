package mitaoemate.features.timetable

import mitaoemate.core.ClassKind
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.PdfTable
import mitaoemate.data.SemesterChoice
import mitaoemate.platform.Platform
import mitaoemate.platform.is24HourClock
import mitaoemate.ui.clock

/** One slot as exported: every ERP string cleaned once, so column presence is judged on what prints. */
private class PdfSlot(
    val day: Int,
    val start: Int,
    val end: Int,
    val title: String,
    val code: String,
    val slot: String,
    val room: String,
    val faculty: String,
)

internal suspend fun timetablePdf(flow: String): String? {
    // Capture the account before the await: a sign-out/sign-in during
    // it must not export the previous account's timetable under the new
    // account (or drop/keep the demo label for the wrong one).
    val owner = AppStore.view.account.username?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    // Bridge switch (TimetablePage.kt): the legacy cache this reads
    // is the demo bundle's shape, so only the explicit demo account
    // exports it; a real account exports nothing until the bridge
    // record lands, never legacy data under a real name.
    if (timetableDataSource(AppStore.view.account.demo, owner) != TimetableDataSource.DemoBundle) return null
    val tt = AppCore.await().cachedTimetable(flow)?.takeIf { it.slots.isNotEmpty() } ?: return null
    if (!owner.equals(AppStore.view.account.username?.trim(), ignoreCase = true)) return null
    // Identity or standing: DEMO2026 named before its standing flips to
    // Demo must still be labelled fictional.
    val demo = owner.equals("DEMO2026", ignoreCase = true) || AppStore.view.account.demo
    val h24 = is24HourClock()
    val slots = tt.slots.map { s ->
        // An invisible-only name (BOM/bidi marks) is no name: fall back to
        // the code, then "Class", exactly as slotTitle does for blanks.
        val title = pdfText(s.name, 200).ifEmpty { pdfText(s.code, 64) }.ifEmpty { "Class" }
        PdfSlot(
            day = s.day,
            start = s.start,
            end = s.end,
            // A name already saying "(Lab)"/"(Practical)" must not gain a second suffix.
            title = if (s.kind == ClassKind.LAB &&
                !title.endsWith("(Lab)", ignoreCase = true) &&
                !title.endsWith("(Practical)", ignoreCase = true)
            ) "$title (Lab)" else title,
            code = pdfText(s.code, 64),
            slot = pdfText(s.slot, 32),
            room = listOf(pdfText(s.room, 64), pdfText(s.block, 64))
                .filter { it.isNotEmpty() }.distinctBy { it.lowercase() }.joinToString(" "),
            faculty = pdfText(s.faculty, 200),
        )
    }
    // ERP timetable is course-code only: drop ROOM/FACULTY columns when every slot is blank.
    val showRoom = slots.any { it.room.isNotEmpty() }
    val showFaculty = slots.any { it.faculty.isNotEmpty() }
    // Code-only rows already print the code under COURSE (the title falls back to it),
    // so a CODE column repeating it on every row — or a SLOT column blank on every
    // row — only steals width from the columns that carry something.
    fun codeAdds(s: PdfSlot) =
        s.code.isNotEmpty() && !s.title.equals(s.code, ignoreCase = true) &&
            !s.title.equals("${s.code} (Lab)", ignoreCase = true)
    val showCode = slots.any(::codeAdds)
    val showSlot = slots.any { it.slot.isNotEmpty() }
    return Platform.pdf.write(
        "timetable",
        "Timetable",
        listOfNotNull(
            "Demo data — not your ERP data; these classes are fictional.".takeIf { demo },
            SemesterChoice.semesters?.items?.firstOrNull { it.id == tt.semesterId }?.name
                ?.let { pdfText(it, 64) }?.takeIf { it.isNotEmpty() },
            "Times are India time (IST)",
        ),
        slots.groupBy { it.day }.entries.sortedBy { it.key }.map { (day, daySlots) ->
            PdfTable(
                weekdayName(day),
                listOf("TIME", "COURSE") +
                    (if (showCode) listOf("CODE") else emptyList()) +
                    (if (showSlot) listOf("SLOT") else emptyList()) +
                    (if (showRoom) listOf("ROOM") else emptyList()) +
                    (if (showFaculty) listOf("FACULTY") else emptyList()),
                listOf(2.7f, 3.8f) +
                    (if (showCode) listOf(1.2f) else emptyList()) +
                    (if (showSlot) listOf(1.1f) else emptyList()) +
                    (if (showRoom) listOf(1.5f) else emptyList()) +
                    (if (showFaculty) listOf(2.4f) else emptyList()),
                daySlots.sortedWith(compareBy({ it.start }, { it.end })).map { s ->
                    listOf(
                        "${clock(s.start, h24)} – ${clock(s.end, h24)}",
                        s.title,
                    ) +
                        (if (showCode) listOf(if (codeAdds(s)) s.code else "") else emptyList()) +
                        (if (showSlot) listOf(s.slot) else emptyList()) +
                        (if (showRoom) listOf(s.room) else emptyList()) +
                        (if (showFaculty) listOf(s.faculty) else emptyList())
                },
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
