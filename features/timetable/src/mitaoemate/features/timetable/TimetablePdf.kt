package mitaoemate.features.timetable

import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.data.PdfTable
import mitaoemate.platform.Platform
import mitaoemate.platform.is24HourClock
import mitaoemate.ui.clock

/** One slot as exported: every ERP string cleaned once, so column presence is judged on what prints. */
private class PdfSlot(
    val day: Int,
    val start: Int?,
    val end: Int?,
    val timeLabel: String,
    val title: String,
    val code: String,
    val slot: String,
)

internal suspend fun timetablePdf(flow: String): String? {
    // Capture the account before the await: a sign-out/sign-in during
    // it must not export the previous account's timetable under the new
    // account (or drop/keep the demo label for the wrong one).
    val account = AppStore.view.account
    val owner = account.username?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val demoStanding = account.demo
    // The clean bridge record, identity-gated in Rust: the demo
    // account exports its seeded fictional slots (labelled below), a
    // real account only its own cached envelope — never demo data
    // under a real name, never the legacy cache.
    val tt = AppCore.await().cachedTimetable(flow)?.takeIf { it.slots.isNotEmpty() } ?: return null
    if (!owner.equals(AppStore.view.account.username?.trim(), ignoreCase = true)) return null
    // Same identity-first judgement as the screen (timetableDataSource),
    // on the account captured before the await: DEMO2026 named before its
    // standing flips to Demo is still labelled fictional, and a named
    // real owner is never labelled on a stale Demo standing.
    val demo = timetableDataSource(demoStanding, owner) == TimetableDataSource.DemoBundle
    val h24 = is24HourClock()
    val dayIndex = mapOf("Mon" to 0, "Tue" to 1, "Wed" to 2, "Thu" to 3, "Fri" to 4, "Sat" to 5, "Sun" to 6)
    val slots = tt.slots.mapNotNull { s ->
        // An invisible-only name (BOM/bidi marks) is no name: fall back to
        // the code, then "Class".
        val title = pdfText(s.courseName.orEmpty(), 200)
            .ifEmpty { pdfText(s.courseCode, 64) }.ifEmpty { "Class" }
        PdfSlot(
            day = dayIndex[s.weekday] ?: return@mapNotNull null,
            start = s.startMin?.toInt(),
            end = s.endMin?.toInt(),
            timeLabel = pdfText(s.slotLabel, 32),
            title = title,
            code = pdfText(s.courseCode, 64),
            slot = pdfText(s.slotLabel, 32),
        )
    }
    if (slots.isEmpty()) return null
    // Code-only rows already print the code under COURSE (the title falls back to it),
    // so a CODE column repeating it on every row — or a SLOT column blank on every
    // row — only steals width from the columns that carry something. The ERP
    // timetable prints no room/faculty, so those columns do not exist here.
    fun codeAdds(s: PdfSlot) =
        s.code.isNotEmpty() && !s.title.equals(s.code, ignoreCase = true)
    val showCode = slots.any(::codeAdds)
    val showSlot = slots.any { it.slot.isNotEmpty() }
    val termLabel = listOfNotNull(tt.semester, tt.session)
        .map { pdfText(it, 64) }.filter { it.isNotEmpty() }.joinToString(" · ")
    return Platform.pdf.write(
        "timetable",
        "Timetable",
        listOfNotNull(
            "Demo data — not your ERP data; these classes are fictional.".takeIf { demo },
            termLabel.takeIf { it.isNotEmpty() },
            "Times are India time (IST)",
        ),
        slots.groupBy { it.day }.entries.sortedBy { it.key }.map { (day, daySlots) ->
            PdfTable(
                weekdayName(day),
                listOf("TIME", "COURSE") +
                    (if (showCode) listOf("CODE") else emptyList()) +
                    (if (showSlot) listOf("SLOT") else emptyList()),
                listOf(2.7f, 3.8f) +
                    (if (showCode) listOf(1.2f) else emptyList()) +
                    (if (showSlot) listOf(1.1f) else emptyList()),
                daySlots.sortedWith(compareBy({ it.start ?: Int.MAX_VALUE }, { it.end ?: Int.MAX_VALUE })).map { s ->
                    listOf(
                        if (s.start != null && s.end != null) {
                            "${clock(s.start, h24)} – ${clock(s.end, h24)}"
                        } else {
                            s.timeLabel
                        },
                        s.title,
                    ) +
                        (if (showCode) listOf(if (codeAdds(s)) s.code else "") else emptyList()) +
                        (if (showSlot) listOf(s.slot) else emptyList())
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
