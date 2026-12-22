package mitaoemate.features.calendar

import androidx.compose.runtime.Composable
import mitaoemate.core.CalendarMark
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Tone
import mitaoemate.ui.dayOfMonth
import mitaoemate.ui.formatDay
import mitaoemate.ui.neutralTone

@Composable
fun markTone(mark: CalendarMark): Tone? {
    val tones = AppTheme.tones
    return when (mark) {
        CalendarMark.EXAM -> tones.danger
        CalendarMark.LAB_FAT -> tones.warning
        CalendarMark.HOLIDAY -> tones.success
        CalendarMark.SPECIAL -> tones.accentTone
        CalendarMark.NO_CLASSES -> neutralTone
        CalendarMark.CLASSES -> null
    }
}

fun markLabel(mark: CalendarMark): String = when (mark) {
    CalendarMark.EXAM -> "Exam"
    // MITAOE exam-kind naming is unsourced (docs/SCREENS.md: drop FAT/CAT naming until
    // ERP prints it); the legacy enum name must not leak VIT-AP terminology into the UI.
    CalendarMark.LAB_FAT -> "Lab exam"
    CalendarMark.HOLIDAY -> "Holiday"
    CalendarMark.SPECIAL -> "Event"
    CalendarMark.NO_CLASSES -> "No classes"
    CalendarMark.CLASSES -> "Classes"
}

fun hollow(mark: CalendarMark) = mark == CalendarMark.NO_CLASSES

// Mod before adding the Thursday offset: day + 4 wraps at Int.MAX_VALUE
// and would put a corrupt extreme day in the wrong weekday column.
fun sundayIndex(day: Int): Int = (day.mod(7) + 4) % 7

// Compiled once: displayTitle runs per grid cell, event row and day line,
// and rebuilding three regexes on every call was pure waste.
private val LAB_FAT_TITLE = Regex("""\bLab[\s\-\u2013\u2014]+FAT(?:\s*[-\u2013\u2014]\s*\d+|\d+)?\b(?![A-Za-z0-9]|\s*[-\u2013\u2014]\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE)
private val CAT_TITLE = Regex("""\bCAT\s*[-\u2013\u2014]?\s*(?:[IVX]+|\d+)\b(?![A-Za-z0-9]|\s*[-\u2013\u2014]\s*[A-Za-z0-9])|\bCAT\b(?![A-Za-z0-9]|\s*[-\u2013\u2014]\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE)
private val FAT_TITLE = Regex("""\bFAT(?:\s*[-\u2013\u2014]\s*\d+|\d+)?\b(?![A-Za-z0-9]|\s*[-\u2013\u2014]\s*[A-Za-z0-9])""", RegexOption.IGNORE_CASE)

/**
 * A calendar title as shown: the core still titles exam days with legacy
 * VIT-AP names ("CAT-II", "Lab FAT"); MITAOE exam naming is unsourced
 * (docs/SCREENS.md), so those read as exams until ERP prints a name. Only
 * whole-word legacy names are mapped ("Catalogue" is untouched), and a real
 * ERP title passes through. Attendance carries its own copy (features
 * cannot depend on each other).
 */
fun displayTitle(title: String): String = title
    // The lookahead keeps whole-word only honest: "CAT-2A" is a longer
    // name, not CAT-2 with a stray letter, so it passes through whole
    // instead of reading "Exam-2A" (the \b after CAT alone matched).
    // En/em dashes are separators too ("CAT – II" read "Exam – II"),
    // roman numerals past V count ("CAT-VI" leaked whole), and a pure
    // numeric suffix is a version like CAT-II's numeral ("FAT-1",
    // "Lab FAT-2"), while a lettered suffix stays a longer name
    // ("CAT-II-A" must not read "Exam-A", as "CAT-2A" must not).
    .replace(LAB_FAT_TITLE, "Lab exam")
    .replace(CAT_TITLE, "Exam")
    .replace(FAT_TITLE, "Exam")

/**
 * Which month to open on: the month containing [today], else the next month
 * still to come (today in a gap a partial parse left, or before the first
 * month), else the last month. [ranges] are each month's first..last day,
 * in display order.
 */
fun initialMonthIndex(ranges: List<IntRange>, today: Int): Int {
    if (ranges.isEmpty()) return 0
    val containing = ranges.indexOfFirst { today in it }
    if (containing >= 0) return containing
    val upcoming = ranges.indexOfFirst { it.last >= today }
    return if (upcoming >= 0) upcoming else ranges.lastIndex
}

/**
 * The whole calendar month containing epoch [day], first..last. A partial
 * parse can hand over a month whose listed days start or end mid-month;
 * judging "is this the current month" (opening page, Next chip, grid
 * padding) by the listed span alone treated today in the missing head or
 * tail as a gap and opened the next month / dropped the chip.
 */
fun fullMonthRange(day: Int): IntRange {
    val first = day.toLong() - (dayOfMonth(day) - 1)
    // "yyyy-MM" from the epoch day itself; the last '-' separates the month
    // even for a negative year ("-123-04").
    val yearMonth = formatDay(day, "yyyy-MM")
    val year = yearMonth.substringBeforeLast('-').toIntOrNull()
    val month = yearMonth.substringAfterLast('-').toIntOrNull()
    val length = when (month) {
        1, 3, 5, 7, 8, 10, 12 -> 31
        4, 6, 9, 11 -> 30
        2 -> if (year != null && year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) 29 else 28
        else -> 1
    }
    val lo = first.coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
    val hi = (first + length - 1).coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
    return lo..hi
}
