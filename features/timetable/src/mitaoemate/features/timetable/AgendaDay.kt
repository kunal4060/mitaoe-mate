package mitaoemate.features.timetable

import mitaoemate.core.AttendanceCourse
import mitaoemate.core.CalendarMark
import mitaoemate.core.ClassDay
import mitaoemate.core.ClassSlot
import mitaoemate.core.DayClass
import mitaoemate.core.TimetableDay

/** VIT leaves 10 minutes between classes; only longer gaps are free time. */
const val MIN_BREAK = 20

enum class ClassState { Done, Now, Next, Later }

fun meeting(day: TimetableDay): List<DayClass> = day.classes.filter { it.state != ClassDay.OFF }

/**
 * The attendance course for a class (same code, lab matched to lab); null when attendance has
 * no such course or ERP has not counted a class yet, so no "0%" shows for a new course.
 * The producer keeps duplicate code+kind rows apart by course id, which a slot does not
 * carry, so among duplicates the one whose faculty matches the slot wins over list order;
 * with no faculty to go on (ERP timetable rows can be code-only) the first match stands.
 * Codes compare trimmed and case-insensitively: the slot's code is ERP's raw text, the
 * attendance code is trimmed by the producer.
 */
fun List<AttendanceCourse>.forSlot(slot: ClassSlot): AttendanceCourse? {
    val matches = filter { it.code.trim().equals(slot.code.trim(), ignoreCase = true) && it.kind == slot.kind && it.total > 0 }
    if (matches.size <= 1) return matches.firstOrNull()
    val faculty = slot.faculty.trim()
    return matches.firstOrNull { faculty.isNotEmpty() && it.faculty.trim().equals(faculty, ignoreCase = true) }
        ?: matches.first()
}

fun classTag(slot: ClassSlot) = "timetable.class.${slot.day}.${slot.start}"

/** ERP timetable rows can be code-only: a blank name falls back to the code, never a nameless card. */
fun slotTitle(slot: ClassSlot): String = slot.name.trim().ifBlank { slot.code.trim() }.ifBlank { "Class" }

class DayOff(val mark: CalendarMark, val title: String)

class AgendaDay(val day: TimetableDay, today: Int, val minuteNow: Int) {
    val schedule = day.classes
    val slots = meeting(day)
    val labFats = slots.filter { it.state == ClassDay.LAB_FAT }.toSet()
    val isToday = day.day == today
    val past = day.day < today
    // Earliest by start, not first in list order: the producer sorts, but
    // "now"/"next" must not silently become a later class if it ever stops.
    val current = if (isToday) slots.filter { it.slot.start <= minuteNow && it.slot.end > minuteNow }.minByOrNull { it.slot.start } else null
    val next = if (past) null else slots.filter { !isToday || it.slot.start > minuteNow }.minByOrNull { it.slot.start }
    val remaining = if (isToday) slots.count { it.slot.end > minuteNow } else if (past) 0 else slots.size

    val beforeFirst = isToday && slots.isNotEmpty() && minuteNow < slots.minOf { it.slot.start }

    val done = slots.isNotEmpty() && current == null && next == null

    /** Classes whose times overlap another class that day (ERP allows a clash in rare cases). */
    val clashes: Set<DayClass> = slots.filterIndexed { i, a ->
        slots.withIndex().any { (j, b) -> i != j && a.slot.start < b.slot.end && b.slot.start < a.slot.end }
    }.toSet()

    // A class day where only labs are off (after the Lab FAT) is no day off.
    val dayOff = day.mark?.takeIf { slots.isEmpty() && schedule.isNotEmpty() && !day.holdsTheory }?.let { DayOff(it, day.title.orEmpty()) }

    val freeReason: DayOff? = dayOff ?: day.mark?.takeIf {
        slots.isEmpty() && it != CalendarMark.CLASSES && it != CalendarMark.SPECIAL && it != CalendarMark.LAB_FAT
    }?.let { DayOff(it, day.title.orEmpty()) }

    // Plain "Holiday" Sundays and "No instructional day" Mondays say nothing new, so only named
    // days get a note. Lab FAT only when you write one.
    // Blank titles (a mark with no name) are no note, not an empty-string
    // note the heading renders as a blank line.
    val note: String? = when {
        slots.isNotEmpty() && day.lastClassDay -> "Last class day"
        dayOff != null -> dayOff.title
        day.mark == null || day.mark == CalendarMark.CLASSES ||
            (day.mark == CalendarMark.LAB_FAT && labFats.isEmpty()) ||
            !day.named -> null
        else -> day.title
    }?.takeIf { it.isNotBlank() }

    val noteIsLabFat: Boolean = day.isLabFat && note != null && note == day.title

    // Free time before a class starts only once every earlier class has ended: with a clash
    // (A 9-12, B 10-11, C 12:30) the gap before C is 30 minutes from A's end, not 90 from B's.
    private val gapStarts = schedule.indices.map { i ->
        // Only classes that meet hold the student; an OFF class in between is free time too.
        schedule.subList(0, i).filter { it.state != ClassDay.OFF }.maxOfOrNull { it.slot.end }
            ?: schedule[i].slot.start
    }

    fun gapStartBefore(i: Int): Int = gapStarts[i]

    fun gapBefore(i: Int): Int = if (i == 0) 0 else schedule[i].slot.start - gapStarts[i]

    fun isLastClass(c: DayClass) = c.state == ClassDay.HELD && c.lastClass

    fun stateOf(c: DayClass): ClassState {
        val live = isToday && c.state != ClassDay.OFF
        return when {
            // Every clashing class under way is Now, not just the first: the others have
            // already started, so "in -30m" / a hollow Later node would be wrong.
            live && c.slot.start <= minuteNow && c.slot.end > minuteNow -> ClassState.Now
            // Identity, not equality: duplicate identical rows are all == next,
            // but only the one next actually points at is Next.
            c === next && live -> ClassState.Next
            // An OFF class whose time has passed is Done, as on a past day; leaving it Later
            // today made the same class change meaning at midnight.
            past || (isToday && c.slot.end <= minuteNow) -> ClassState.Done
            else -> ClassState.Later
        }
    }
}
