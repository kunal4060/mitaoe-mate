package mitaoemate.data

import mitaoemate.platform.localOffsetMs
import mitaoemate.platform.localZoneShortName
import mitaoemate.platform.nowMs
import mitaoemate.platform.platformClockShiftMin

const val DAY_MS = 86_400_000L

// ERP's times are India time (fixed UTC+05:30, no DST). "Now" is read in IST too, so the live
// class, countdowns, the now line, widgets and "today" everywhere stay right on a phone set to
// another zone; the agenda then says so (zoneNote).
private const val IST_OFFSET_MS = 19_800_000L

// Saturating, as the Rust core's clock shift already is: a drifted
// stamp or a huge debug shift must not wrap to the opposite end of
// time and read as a day billions of years away in the other direction.
private fun saturatingAdd(a: Long, b: Long): Long = when {
    b > 0 && a > Long.MAX_VALUE - b -> Long.MAX_VALUE
    b < 0 && a < Long.MIN_VALUE - b -> Long.MIN_VALUE
    else -> a + b
}

fun epochDayOf(ms: Long): Int =
    saturatingAdd(ms, localOffsetMs(ms)).floorDiv(DAY_MS)
        .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()

fun minuteOf(ms: Long): Int = (saturatingAdd(ms, localOffsetMs(ms)).mod(DAY_MS) / 60_000L).toInt()

/**
 * Test hook for agents and humans: `adb shell setprop debug.mitaoemate.clock_shift_min -540`, then
 * restart the app, moves the timetable's clock 9 h back (live class, countdowns, now line). Read
 * once; 0 when unset. Logged with the agenda days (`clock_shift_min`).
 */
val clockShiftMin: Long = platformClockShiftMin()

private fun shifted(ms: Long): Long {
    val shiftMs = when {
        clockShiftMin > Long.MAX_VALUE / 60_000L -> Long.MAX_VALUE
        clockShiftMin < Long.MIN_VALUE / 60_000L -> Long.MIN_VALUE
        else -> clockShiftMin * 60_000L
    }
    return saturatingAdd(ms, shiftMs)
}

fun clockMs(): Long = shifted(nowMs())

fun istDay(ms: Long): Int =
    saturatingAdd(shifted(ms), IST_OFFSET_MS).floorDiv(DAY_MS)
        .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()

fun istMinute(ms: Long): Int = (saturatingAdd(shifted(ms), IST_OFFSET_MS).mod(DAY_MS) / 60_000L).toInt()

fun istSecond(ms: Long): Int = (saturatingAdd(shifted(ms), IST_OFFSET_MS).mod(DAY_MS) / 1_000L).toInt()

fun zoneNote(ms: Long): String? {
    if (localOffsetMs(ms) == IST_OFFSET_MS) return null
    return "Times are India time (IST), as ERP gives them. Your phone is on ${localZoneShortName(ms)}."
}
