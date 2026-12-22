package mitaoemate.features.attendance

import androidx.compose.animation.*
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.*
import com.composables.icons.lucide.ChevronLeft
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Lucide
import mitaoemate.core.AttendedClass
import mitaoemate.core.ClassStatus
import mitaoemate.data.istDay
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.Tone
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.connected
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ClassCalendar(classes: List<AttendedClass>, showTally: Boolean = true) {
    val byDay = remember(classes) {
        classes.groupBy { it.day }.mapValues { (_, day) -> day.map { it.status }.sortedByDescending(::rank) }
    }
    val months = remember(byDay) { byDay.keys.map { firstOfMonth(it) }.distinct().sorted() }
    if (months.isEmpty()) return
    // Remember the month itself, not its index: a refresh that adds a month
    // must not yank a student browsing an older month to the newest one
    // (keying the index by months.size reset it on every growth).
    var shownMonth by rememberSaveable { mutableStateOf<Int?>(null) }
    val i = shownMonth?.let { months.indexOf(it) }?.takeIf { it >= 0 } ?: months.lastIndex
    val scheme = MaterialTheme.colorScheme
    SectionCard(Modifier.fillMaxWidth().testTag("attendance.detail.calendar"), shape = AppTheme.shapes.extraLargeIncreased) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(
                    formatDay(months[i], "MMMM yyyy"),
                    Modifier.testTag("attendance.detail.calendar.month"),
                    style = MaterialTheme.typography.titleMediumEmphasized,
                )
                if (showTally) Tally(months[i], byDay)
            }
            val outer = AppTheme.shapes.cornerRadius(20.dp)
            val inner = AppTheme.shapes.cornerRadius(8.dp)
            Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                FilledTonalIconButton({ shownMonth = months[i - 1] }, modifier = Modifier.size(48.dp).testTag("attendance.detail.calendar.prev"), enabled = i > 0, shapes = IconButtonDefaults.shapes(shape = connected(0, 2, outer, inner), pressedShape = connected(0, 2, outer, inner))) {
                    Icon(Lucide.ChevronLeft.autoMirrored(), "Previous month", Modifier.size(20.dp))
                }
                FilledTonalIconButton({ shownMonth = months[i + 1] }, modifier = Modifier.size(48.dp).testTag("attendance.detail.calendar.next"), enabled = i < months.lastIndex, shapes = IconButtonDefaults.shapes(shape = connected(1, 2, outer, inner), pressedShape = connected(1, 2, outer, inner))) {
                    Icon(Lucide.ChevronRight.autoMirrored(), "Next month", Modifier.size(20.dp))
                }
            }
        }
        // Single-letter weekday heads are visual only; TalkBack gets the full
        // date from each day cell instead of a stray "M T W T F S S".
        Row(Modifier.fillMaxWidth().padding(top = Space.md, bottom = Space.xs).clearAndSetSemantics { }) {
            listOf("M", "T", "W", "T", "F", "S", "S").forEachIndexed { col, d ->
                Text(
                    d,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.labelMedium,
                    color = scheme.onSurfaceVariant.copy(alpha = if (col >= 5) WEEKEND else 1f),
                    textAlign = TextAlign.Center,
                )
            }
        }
        val spatial = MaterialTheme.motionScheme.defaultSpatialSpec<IntOffset>()
        val effects = MaterialTheme.motionScheme.defaultEffectsSpec<Float>()
        AnimatedContent(
            months[i],
            transitionSpec = {
                val dir = if (targetState > initialState) 1 else -1
                (slideInHorizontally(spatial) { it / 4 * dir } + fadeIn(effects)) togetherWith (slideOutHorizontally(spatial) { -it / 4 * dir } + fadeOut(effects))
            },
            label = "calendar-month",
        ) { first ->
            Month(first, byDay)
        }
        FlowRow(Modifier.padding(top = Space.md), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
            // OTHER ("Marked") shares the neutral tone with not-posted; when it
            // actually occurs it needs its own legend entry, or its days read
            // as not posted.
            val legend: List<ClassStatus?> = listOf<ClassStatus?>(ClassStatus.PRESENT, ClassStatus.ON_DUTY, ClassStatus.ABSENT) +
                listOfNotNull(ClassStatus.OTHER.takeIf { s -> byDay.values.any { s in it } }) + listOf(null)
            for (status in legend) {
                val (label, tone) = status.look()
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(10.dp).background(tone.base, AppTheme.shapes.pill))
                    Text(label, Modifier.padding(start = 5.dp), style = MaterialTheme.typography.labelSmall, color = scheme.onSurfaceVariant)
                }
            }
        }
    }
}

@Composable
private fun Tally(first: Int, byDay: Map<Int, List<ClassStatus?>>) {
    val inMonth = byDay.filterKeys { firstOfMonth(it) == first }.values.flatten()
    val absent = inMonth.count { it == ClassStatus.ABSENT }
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val danger = AppTheme.tones.danger.base
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(fontWeight = FontWeight.SemiBold)) { append("${inMonth.size}") }
            append(if (inMonth.size == 1) " class" else " classes")
            if (absent > 0) {
                append(" · ")
                withStyle(SpanStyle(color = danger, fontWeight = FontWeight.SemiBold)) { append("$absent absent") }
            }
        },
        Modifier.testTag("attendance.detail.calendar.tally"),
        style = MaterialTheme.typography.bodySmall.nums(),
        color = muted,
    )
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Month(first: Int, byDay: Map<Int, List<ClassStatus?>>) {
    val scheme = MaterialTheme.colorScheme
    // firstOfMonth clamps at Int.MIN_VALUE, so `first` can sit mid-month
    // (dom > 1) for that extreme month: the grid's day 1 is then dom - 1
    // days before it, unrepresentable as an Int. Offset by dom - 1 in
    // Long throughout, or every cell lands dom - 1 days late and reads
    // another day's statuses. Normal months have dom == 1 (no offset).
    val dom = civilFromEpochDay(first).third
    val leading = ((first.toLong() - (dom - 1) + 3L).mod(7L)).toInt()
    val length = daysInMonth(first)
    // Class days are ERP (IST) civil dates, so "today" is the IST epoch
    // day, not the phone-local day (off by one near midnight on a phone
    // set to another zone); rememberNow ticks so a sheet left open
    // across IST midnight moves the ring without a recomposition.
    val now by rememberNow()
    val today = istDay(now)
    val tile = AppTheme.shapes.pill
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for (week in 0 until (leading + length + 6) / 7) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                for (col in 0 until 7) {
                    val n = week * 7 + col - leading
                    // Long: first + n wraps past Int.MAX_VALUE for a
                    // corrupt extreme month, landing on a real day at
                    // the other end of the range.
                    val day = (first.toLong() + n - (dom - 1))
                        .takeIf { it in Int.MIN_VALUE.toLong()..Int.MAX_VALUE.toLong() }?.toInt()
                    val inMonth = n in 0 until length
                    val statuses = if (inMonth && day != null) byDay[day] else null
                    val tone: Tone? = statuses?.first()?.look()?.second
                    val pips = statuses?.takeIf { it.size > 1 }
                    // Status is colour-only visually; name it for TalkBack
                    // ("Monday 12 January, today, 2 classes: Absent, Present")
                    // instead of leaving a bare day number.
                    val statusLabels = statuses?.let { list ->
                        buildList { for (s in list) add(s.look().first) }
                    }
                    val said = if (!inMonth || day == null) null else buildString {
                        append(formatDay(day, "EEEE d MMMM"))
                        if (day == today) append(", today")
                        statusLabels?.let { list ->
                            append(", ${list.size} ${if (list.size == 1) "class" else "classes"}: ")
                            append(list.joinToString(", "))
                        }
                    }
                    Box(
                        Modifier.weight(1f).height(42.dp)
                            .then(if (inMonth && day != null) Modifier.testTag("attendance.detail.calendar.$day") else Modifier)
                            .then(if (said != null) Modifier.clearAndSetSemantics { contentDescription = said } else Modifier.clearAndSetSemantics { })
                            .then(if (tone != null) Modifier.background(tone.subtle, tile) else Modifier)
                            .then(if (inMonth && day == today) Modifier.border(2.dp, scheme.primary, tile) else Modifier),
                        Alignment.Center,
                    ) {
                        if (!inMonth) return@Box
                        Text(
                            "${n + 1}",
                            Modifier.padding(bottom = if (pips != null) 6.dp else 0.dp),
                            style = MaterialTheme.typography.labelLarge.nums(),
                            fontWeight = when {
                                tone != null -> FontWeight.ExtraBold
                                day == today -> FontWeight.Bold
                                else -> FontWeight.Normal
                            },
                            color = when {
                                tone != null -> tone.onSubtle
                                day == today -> scheme.primary
                                else -> scheme.onSurfaceVariant.copy(alpha = if (col >= 5) WEEKEND else IDLE)
                            },
                        )
                        if (pips != null) {
                            Row(
                                Modifier.align(Alignment.BottomCenter).padding(bottom = 7.dp),
                                horizontalArrangement = Arrangement.spacedBy(3.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                // More than four classes: three pips plus a
                                // count, never a silent truncation to four.
                                for (s in pips.take(if (pips.size > 4) 3 else 4)) {
                                    Box(Modifier.size(width = 6.dp, height = 3.dp).background(s.look().second.base, tile))
                                }
                                if (pips.size > 4) {
                                    Text(
                                        "+${pips.size - 3}",
                                        style = MaterialTheme.typography.labelSmall.nums(fontSize = 9.sp, fontWeight = FontWeight.Bold),
                                        color = scheme.onSurfaceVariant,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private const val IDLE = 0.75f
private const val WEEKEND = 0.45f

private fun rank(s: ClassStatus?) = when (s) {
    ClassStatus.ABSENT -> 4
    ClassStatus.ON_DUTY -> 3
    ClassStatus.PRESENT -> 2
    ClassStatus.OTHER -> 1
    null -> 0
}

private fun civilFromEpochDay(day: Int): Triple<Int, Int, Int> {
    val z = day.toLong() + 719_468L
    val era = (if (z >= 0L) z else z - 146_096L) / 146_097L
    val doe = (z - era * 146_097L).toInt()
    val yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365
    val y = yoe + (era * 400L).toInt()
    val doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
    val mp = (5 * doy + 2) / 153
    val d = doy - (153 * mp + 2) / 5 + 1
    val m = mp + if (mp < 10) 3 else -9
    return Triple(y + if (m <= 2) 1 else 0, m, d)
}

internal fun firstOfMonth(day: Int): Int {
    val (_, _, dom) = civilFromEpochDay(day)
    // Long, clamped: the first of Int.MIN_VALUE's month is below the
    // representable range, and Int subtraction wrapped it to a month
    // near Int.MAX_VALUE instead.
    return (day.toLong() - dom + 1)
        .coerceIn(Int.MIN_VALUE.toLong(), Int.MAX_VALUE.toLong()).toInt()
}

internal fun daysInMonth(first: Int): Int {
    val (year, month, _) = civilFromEpochDay(first)
    return when (month) {
        1, 3, 5, 7, 8, 10, 12 -> 31
        4, 6, 9, 11 -> 30
        2 -> if (year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)) 29 else 28
        else -> 30
    }
}
