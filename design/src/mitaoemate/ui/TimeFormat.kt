package mitaoemate.ui

import androidx.compose.runtime.*
import kotlinx.coroutines.delay
import mitaoemate.data.DAY_MS
import mitaoemate.data.Foreground
import mitaoemate.platform.is24HourClock
import mitaoemate.platform.localOffsetMs
import mitaoemate.platform.nowMs

// Dates are local epoch days; times are minutes since midnight.

private val WEEKDAYS_SHORT = arrayOf("Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun")
private val WEEKDAYS_FULL = arrayOf("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
private val MONTHS_SHORT = arrayOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
private val MONTHS_FULL = arrayOf(
    "January", "February", "March", "April", "May", "June",
    "July", "August", "September", "October", "November", "December",
)

private data class CivilDate(val year: Int, val month: Int, val day: Int)

// Howard Hinnant's civil_from_days: exact proleptic Gregorian conversion from Unix epoch day.
private fun civilFromDays(epochDay: Int): CivilDate {
    val z = epochDay.toLong() + 719468L
    val era = (if (z >= 0) z else z - 146096L) / 146097L
    val doe = z - era * 146097L
    val yoe = (doe - doe / 1460L + doe / 36524L - doe / 146096L) / 365L
    val y = yoe + era * 400L
    val doy = doe - (365L * yoe + yoe / 4L - yoe / 100L)
    val mp = (5L * doy + 2L) / 153L
    val d = doy - (153L * mp + 2L) / 5L + 1L
    val m = mp + if (mp < 10L) 3L else -9L
    val year = y + if (m <= 2L) 1L else 0L
    return CivilDate(year.toInt(), m.toInt(), d.toInt())
}

private fun pad2(n: Int): String = if (n in 0..9) "0$n" else "$n"

// Long math: day + 3 wraps at Int.MAX_VALUE (weekday 1 instead of 5), and the
// Monday of Int.MIN_VALUE's week is unrepresentable, so it saturates instead
// of wrapping to a far-future day.
fun isoWeekday(day: Int): Int = ((day.toLong() + 3L).mod(7L) + 1L).toInt()

fun mondayOf(day: Int): Int =
    (day.toLong() - isoWeekday(day) + 1L).coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()

fun formatDay(day: Int, pattern: String): String {
    val date = civilFromDays(day)
    val wd = isoWeekday(day)
    val out = StringBuilder(pattern.length + 8)
    var i = 0
    while (i < pattern.length) {
        val c = pattern[i]
        if (c == '\'') {
            i++
            if (i < pattern.length && pattern[i] == '\'') {
                out.append('\'')
                i++
            } else {
                while (i < pattern.length) {
                    if (pattern[i] == '\'') {
                        if (i + 1 < pattern.length && pattern[i + 1] == '\'') {
                            out.append('\'')
                            i += 2
                        } else {
                            i++
                            break
                        }
                    } else {
                        out.append(pattern[i++])
                    }
                }
            }
            continue
        }
        if (c == 'y' || c == 'M' || c == 'd' || c == 'E') {
            var count = 1
            while (i + count < pattern.length && pattern[i + count] == c) count++
            when (c) {
                'y' -> {
                    // Sign outside the padding: "-123".padStart(6, '0') is "00-123".
                    val yStr = when {
                        count == 2 -> pad2(date.year.mod(100))
                        date.year < 0 -> "-" + (-date.year).toString().padStart(count, '0')
                        else -> date.year.toString().padStart(count, '0')
                    }
                    out.append(yStr)
                }
                'M' -> out.append(
                    when {
                        count == 1 -> date.month.toString()
                        count == 2 -> pad2(date.month)
                        count == 3 -> MONTHS_SHORT[date.month - 1]
                        else -> MONTHS_FULL[date.month - 1]
                    },
                )
                'd' -> out.append(if (count == 1) date.day.toString() else pad2(date.day))
                'E' -> out.append(if (count >= 4) WEEKDAYS_FULL[wd - 1] else WEEKDAYS_SHORT[wd - 1])
            }
            i += count
        } else {
            out.append(c)
            i++
        }
    }
    return out.toString()
}

@Composable
fun is24Hour(): Boolean = is24HourClock()

fun clock(minutes: Int, h24: Boolean): String {
    val mins = minutes.mod(24 * 60) // 24:00 / negative ends-of-day wrap instead of "25:00" / "0:-30"
    val h = mins / 60
    val m = mins % 60
    if (h24) return "${pad2(h)}:${pad2(m)}"
    return "${if (h % 12 == 0) 12 else h % 12}:${pad2(m)} ${if (h >= 12) "PM" else "AM"}"
}

fun formatMinutes(minutes: Int): String {
    if (minutes < 0) return "-" + formatMinutes(-minutes.toLong().coerceAtMost(Int.MAX_VALUE.toLong()).toInt())
    val h = minutes / 60
    val m = minutes % 60
    return listOfNotNull(if (h > 0) "$h hr" else null, if (m > 0 || h == 0) "$m min" else null).joinToString(" ")
}

fun compactMinutes(minutes: Int): String {
    if (minutes < 0) return "-" + compactMinutes(-minutes.toLong().coerceAtMost(Int.MAX_VALUE.toLong()).toInt())
    val h = minutes / 60
    val m = minutes % 60
    return if (h == 0) "${m}m" else if (m == 0) "${h}h" else "${h}h ${m}m"
}

fun monthName(month: Int): String = MONTHS_FULL[month.coerceIn(1, 12) - 1]

fun dayOfMonth(day: Int): Int = civilFromDays(day).day

fun ago(at: Long, nowMs: Long = nowMs(), seconds: Boolean = false): String =
    agoMs(at.coerceIn(-Long.MAX_VALUE / 1000, Long.MAX_VALUE / 1000) * 1000, nowMs, seconds)

/** Saturating `now - then`: opposite-sign extremes wrapped (MAX - (-MAX) < 0, so a
 *  stamp from the distant past read "just now"; -MAX - MAX wrapped positive). */
private fun diffMs(now: Long, then: Long): Long = when {
    now >= then -> if (then < 0 && now > Long.MAX_VALUE + then) Long.MAX_VALUE else now - then
    else -> if (then > 0 && now < Long.MIN_VALUE + then) Long.MIN_VALUE else now - then
}

fun agoMs(atMs: Long, nowMs: Long = nowMs(), seconds: Boolean = false): String {
    val s = (diffMs(nowMs, atMs) / 1000).coerceAtLeast(0)
    return when {
        s < 60 -> if (seconds) "$s s ago" else "just now"
        s < 3_600 -> "${s / 60} min ago"
        s < 86_400 -> "${s / 3_600} h ago"
        else -> "${s / 86_400} d ago"
    }
}

fun relativeTime(then: Long, now: Long): String {
    if (diffMs(now, then) in 0 until 12 * 3_600_000L) return agoMs(then, now) // future stamps are not "just now"
    // Clamp to the Int epoch-day range civilFromDays speaks: a corrupt far-future
    // stamp overflowed `then + offset` and wrapped the day Int to a random date.
    val limit = Int.MAX_VALUE.toLong() * DAY_MS
    val thenC = then.coerceIn(-limit, limit)
    val nowC = now.coerceIn(-limit, limit)
    val thenLocal = thenC + localOffsetMs(thenC)
    val nowLocal = nowC + localOffsetMs(nowC)
    val thenDay = thenLocal.floorDiv(DAY_MS).toInt()
    val nowDay = nowLocal.floorDiv(DAY_MS).toInt()
    val days = nowDay.toLong() - thenDay // Int subtraction wraps at opposite extremes
    val thenMinute = (thenLocal.mod(DAY_MS) / 60_000L).toInt()
    return when {
        days == 0L -> "today ${clock(thenMinute, h24 = false)}"
        days == 1L -> "yesterday ${clock(thenMinute, h24 = false)}"
        days == -1L -> "tomorrow ${clock(thenMinute, h24 = false)}"
        civilFromDays(thenDay).year == civilFromDays(nowDay).year -> formatDay(thenDay, "d MMM")
        else -> formatDay(thenDay, "d MMM y")
    }
}

/** "46 ms", "8.4 s", "27 s", "2m 5s". */
fun durationText(ms: Long): String = when {
    ms < 1_000 -> "${ms.coerceAtLeast(0)} ms"
    ms < 10_000 -> {
        val tenths = (ms + 50L) / 100L
        "${tenths / 10}.${tenths % 10} s"
    }
    ms < 60_000 -> "${ms / 1000} s"
    else -> "${ms / 60_000}m ${ms % 60_000 / 1000}s"
}

fun dayLabel(day: Int, today: Int): String = when (day.toLong() - today) {
    1L -> "Tomorrow"
    in 2L..6L -> formatDay(day, "EEEE")
    else -> formatDay(day, "EEE d MMM")
}

/** Wall clock in ms, ticking on each [periodMs] boundary (minute: status; second: countdowns). */
@Composable
fun rememberNow(periodMs: Long = 60_000, refreshKey: Any? = null): State<Long> =
    produceState(nowMs(), periodMs.coerceAtLeast(1L), Foreground.resumes, refreshKey) {
        value = nowMs()
        while (true) {
            val period = periodMs.coerceAtLeast(1L)
            val target = nextTickMs(nowMs(), period)
            while (true) {
                val remaining = target - nowMs()
                if (remaining <= 0L) break
                // remaining starts <= period (next boundary), so a larger
                // value means the wall clock jumped backwards during the
                // monotonic delay: waiting it out left the shown time stale
                // for the whole jump. Break to re-read and re-target.
                if (remaining > period) break
                delay(remaining)
            }
            value = nowMs()
        }
    }

internal fun nextTickMs(nowMs: Long, periodMs: Long): Long = when {
    // Saturate at the end of representable time instead of wrapping to a negative
    // target, which rememberNow would read as "already due" and busy-loop on.
    periodMs <= 0L -> if (nowMs == Long.MAX_VALUE) nowMs else nowMs + 1L
    nowMs > Long.MAX_VALUE - periodMs -> Long.MAX_VALUE
    else -> (nowMs.floorDiv(periodMs) + 1L) * periodMs
}
