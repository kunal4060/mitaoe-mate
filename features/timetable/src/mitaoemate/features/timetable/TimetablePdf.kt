package mitaoemate.features.timetable

import mitaoemate.core.ClassKind
import mitaoemate.data.AppCore
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.PdfTable
import mitaoemate.data.SemesterChoice
import mitaoemate.platform.Platform
import mitaoemate.platform.is24HourClock
import mitaoemate.ui.clock

internal suspend fun timetablePdf(flow: String): String? {
    val tt = AppCore.await().cachedTimetable(flow)?.takeIf { it.slots.isNotEmpty() } ?: return null
    val h24 = is24HourClock()
    // ERP timetable is course-code only: drop ROOM/FACULTY columns when every slot is blank.
    val showRoom = tt.slots.any { it.room.isNotBlank() || it.block.isNotBlank() }
    val showFaculty = tt.slots.any { it.faculty.isNotBlank() }
    return Platform.pdf.write(
        "timetable",
        "Timetable",
        listOfNotNull(
            "Demo data — not your ERP data; these classes are fictional.".takeIf { AppStore.view.account.demo },
            SemesterChoice.semesters?.items?.firstOrNull { it.id == tt.semesterId }?.name,
            "Times are India time (IST)",
        ),
        tt.slots.groupBy { it.day }.entries.sortedBy { it.key }.map { (day, slots) ->
            PdfTable(
                weekdayName(day),
                listOf("TIME", "COURSE", "CODE", "SLOT") +
                    (if (showRoom) listOf("ROOM") else emptyList()) +
                    (if (showFaculty) listOf("FACULTY") else emptyList()),
                listOf(2.7f, 3.8f, 1.2f, 1.1f) +
                    (if (showRoom) listOf(1.5f) else emptyList()) +
                    (if (showFaculty) listOf(2.4f) else emptyList()),
                slots.sortedBy { it.start }.map { s ->
                    listOf(
                        "${clock(s.start, h24)} – ${clock(s.end, h24)}",
                        if (s.kind == ClassKind.LAB) "${slotTitle(s)} (Lab)" else slotTitle(s),
                        s.code,
                        s.slot,
                    ) +
                        (if (showRoom) listOf(listOf(s.room, s.block).filter { it.isNotBlank() }.joinToString(" ")) else emptyList()) +
                        (if (showFaculty) listOf(s.faculty) else emptyList())
                },
            )
        },
    )
}
