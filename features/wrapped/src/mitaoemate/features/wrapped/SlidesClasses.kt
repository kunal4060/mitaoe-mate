package mitaoemate.features.wrapped

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import kotlin.math.roundToInt
import mitaoemate.core.WrappedReport
import mitaoemate.ui.AppTheme

internal fun streakSlide(r: WrappedReport): Slide? {
    val s = r.streak?.takeIf { it.length > 0 && it.firstDay <= it.lastDay } ?: return null
    val weeks = s.perfectWeeks.takeIf { it > 0 }
    // The bar's offset must land the run inside the total, or its clamped
    // position would claim a place in the semester the run never had.
    val total = s.total.takeIf { it > 0 && it >= s.length && s.offset >= 0 && s.offset <= it - s.length }
    val share = total?.let { (s.length * 100f / it).roundToInt() }
    return Slide("streak", Ink.Warning, tiles = listOf(Tile(Ink.Warning, "${s.length}", "in a row" + (share?.let { ", $it% of classes" } ?: "")))) {
        val ink = LocalInks.current
        Txt(56) { Big("${s.length}", 160f) }
        Txt(214) {
            H("classes in a row")
            P("Your longest run without a miss, ${day(s.firstDay)} to ${day(s.lastDay)}")
        }
        Txt(340) {
            if (total != null && share != null) {
                BoxWithConstraints(Modifier.fillMaxWidth().height(44.dp).background(ink.text.copy(alpha = 0.14f), AppTheme.shapes.panel)) {
                    val run = (maxWidth * s.length / total).coerceIn(16.dp, maxWidth)
                    val x = (maxWidth * s.offset.coerceAtLeast(0) / total).coerceIn(0.dp, maxWidth - run)
                    Box(Modifier.offset(x = x).width(run).fillMaxHeight().background(ink.shape, AppTheme.shapes.panel))
                }
                Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(day(r.firstDay), color = ink.text.copy(alpha = 0.8f), style = type(12f, 600, 0f, 1.2f))
                    Text(day(r.lastDay), color = ink.text.copy(alpha = 0.8f), style = type(12f, 600, 0f, 1.2f))
                }
                Text("${s.length} of $total classes, $share%", Modifier.padding(top = 10.dp), color = ink.text, style = type(15f, 700, -0.01f, 1.3f))
            }
            if (weeks != null) {
                Text(count(weeks, "perfect week"), Modifier.padding(top = 16.dp), color = ink.text, style = type(15f, 700, -0.01f, 1.3f))
                Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    repeat(weeks.coerceAtMost(17)) { Box(Modifier.size(13.dp, 26.dp).background(ink.shape, RoundedCornerShape(AppTheme.shapes.cornerRadius(7.dp)))) }
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal fun rhythmSlide(r: WrappedReport): Slide? {
    val d = r.dayHalf?.takeIf { it.percent in 0..100 && it.total > 0 && it.classes in 0..it.total }
    val h = r.habits
    val worst = h?.worstWeekday?.takeIf { it in WEEKDAYS.indices && h.worstWeekdayMisses in 1..h.misses }
    // A negative classes-a-day figure is drift, not a quiet day: the label
    // printed it raw ("-1.2 classes a day") while the bars clamped it.
    val quiet = h?.quietestWeekday?.takeIf { it in WEEKDAYS.indices && h.classesPerDayTenths.getOrElse(it) { 0 } >= 0 }
    val early = h?.earlyPercent?.takeIf { it in 0..100 && h.earlyClasses > 0 }
    if (d == null && worst == null && quiet == null && early == null) return null
    val tile = when {
        d != null -> Tile(Ink.Lab, "${d.percent}%", (if (d.morning) "before noon" else "after 2 PM") + (early?.let { ", before 9: $it%" } ?: ""), span = 3)
        worst != null -> Tile(Ink.Lab, WEEKDAYS[worst].take(3), "worst day" + (early?.let { ", before 9: $it%" } ?: ""))
        early != null -> Tile(Ink.Lab, "$early%", "of before-9 classes attended")
        else -> Tile(Ink.Lab, WEEKDAYS[quiet ?: 0].take(3), "quietest day")
    }
    return Slide("rhythm", Ink.Lab, tiles = listOf(tile), fixed = false) {
        val ink = LocalInks.current
        Flow {
            if (d != null) {
                Row(verticalAlignment = Alignment.Top) {
                    Big("${d.percent}%", fits(96f, 80f), Modifier.weight(1f))
                    Box(Modifier.size(fits(88f, 68f).dp).background(Ink.Warning.tone().base, MaterialShapes.Cookie12Sided.toShape()))
                }
                H(if (d.morning) "A morning person" else "An afternoon person", fits(30f, 26f), Modifier.padding(top = 6.dp))
                P("${d.classes} of ${count(d.total, "class", "classes")} started " + if (d.morning) "before noon" else "at 2 PM or later", 14f, top = 6)
                Column(Modifier.weight(1f).padding(top = 14.dp).heightIn(min = 64.dp)) {
                    Row(Modifier.fillMaxWidth().weight(1f), horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.Bottom) {
                        val most = d.byHour.maxOrNull()?.coerceAtLeast(1) ?: 1
                        d.byHour.forEachIndexed { i, n ->
                            val on = if (d.morning) i < 4 else i >= 6
                            Box(
                                Modifier.weight(1f).fillMaxHeight((n.toFloat() / most).coerceIn(0.05f, 1f))
                                    .background(if (on) ink.shape else ink.text.copy(alpha = 0.16f), AppTheme.shapes.chip),
                            )
                        }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                        listOf("8 AM", "noon", "2 PM", "6 PM").forEach { Text(it, color = ink.text.copy(alpha = 0.8f), style = type(12f, 600, 0f, 1.2f)) }
                    }
                }
            } else {
                H("Your class rhythm", fits(34f, 28f))
                Spacer(Modifier.weight(1f))
            }
            val minis = listOfNotNull(
                worst?.let { w -> Triple(w, "worst day, ${h.worstWeekdayMisses} of ${count(h.misses, "miss", "misses")}", true) },
                quiet?.let { q -> Triple(q, "quietest, ${tenths(h.classesPerDayTenths.getOrElse(q) { 0 })} classes a day", false) },
            )
            if (h != null && minis.isNotEmpty()) Row(Modifier.fillMaxWidth().padding(top = 14.dp).height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                minis.forEach { (day, line, isWorst) ->
                    val pick = if (isWorst) Ink.Danger.tone().base else ink.shape
                    Column(Modifier.weight(1f).fillMaxHeight().background(ink.panel, AppTheme.shapes.panel).padding(horizontal = 14.dp, vertical = 11.dp)) {
                        Text(WEEKDAYS[day], color = pick, style = type(21f, 800, -0.04f, 1.15f), maxLines = 1, autoSize = TextAutoSize.StepBased(minFontSize = 14.sp, maxFontSize = 21.sp))
                        Text(line, color = ink.text, style = type(12f, 600, -0.01f, 1.3f), maxLines = 2)
                        val values = weekdayBars((if (isWorst) h.missesByWeekday else h.classesPerDayTenths).toList(), day)
                        val top = values.maxOrNull()?.coerceAtLeast(1) ?: 1
                        Row(Modifier.padding(top = 8.dp).height(22.dp), horizontalArrangement = Arrangement.spacedBy(3.dp), verticalAlignment = Alignment.Bottom) {
                            values.forEachIndexed { i, v ->
                                Box(Modifier.width(6.dp).height((4f + 18f * v / top).dp).background(if (i == day) pick else ink.text.copy(alpha = 0.26f), AppTheme.shapes.bar))
                            }
                        }
                    }
                }
                if (minis.size == 1) Box(Modifier.weight(1f))
            }
            if (early != null) Row(
                Modifier.fillMaxWidth().padding(top = 8.dp).background(ink.panel, AppTheme.shapes.card).padding(horizontal = 20.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Big("$early%", fits(40f, 34f))
                Text("of your classes starting before 9 AM, attended", color = ink.text, style = type(14f, 600, -0.01f, 1.3f))
            }
        }
    }
}

private fun tenths(n: Int): String {
    val a = kotlin.math.abs(n.toLong())
    return (if (n < 0) "-" else "") + "${a / 10}.${a % 10}"
}

/**
 * The weekday bars to draw from a Monday-first seven-value list. Sunday
 * joins only when it is the picked day or carries data: take(6) dropped a
 * Sunday worst/quietest day entirely, leaving its bar unhighlighted and
 * its value out of the chart, while always drawing seven would add an
 * empty Sunday bar to the usual Mon–Sat chart.
 */
internal fun weekdayBars(all: List<Int>, day: Int): List<Int> =
    // Negative counts would size a bar below zero and crash the layout.
    all.take(if (day == 6 || all.getOrElse(6) { 0 } > 0) 7 else 6).map { it.coerceAtLeast(0) }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal fun coursesSlide(r: WrappedReport): Slide? {
    val a = r.attendance?.takeIf {
        it.best.isNotBlank() && it.least.isNotBlank() && it.bestPercent in 0..100 && it.leastPercent in 0..100
    } ?: return null
    // Distinct: a duplicated name counted twice in the tile and chip.
    val never = r.neverMissed.filter { it.isNotBlank() }.distinct()
    // The core already excludes the least course from the podium by code,
    // not name: a distinct course that merely shares the least course's
    // name is still a top course, so no name filter here. An empty podium
    // means only the least course was held (best falls back to it), and
    // there is no most/least contrast to show.
    // Capped at 3: rows are placed at fixed offsets with shrinking widths, so
    // a longer list overlapped the least-attended block and ran to a
    // negative width.
    val top = a.top.filter { it.name.isNotBlank() && it.percent in 0..100 }.map { it.name to it.percent }.take(3)
    if (top.isEmpty()) return null
    return Slide(
        "courses",
        Ink.Success,
        foot = Ink.Lab,
        tiles = listOfNotNull(
            Tile(Ink.Success, titled(a.best), "most attended, ${a.bestPercent}%", span = 3, small = true),
            Tile(Ink.Lab, titled(a.least), "least attended, ${a.leastPercent}%", span = 3, small = true),
            never.takeIf { it.isNotEmpty() }?.let { Tile(Ink.Lab, "${it.size}", if (it.size == 1) "course never missed" else "courses never missed") },
        ),
    ) {
        val ink = LocalInks.current
        val lab = inks(Ink.Lab)
        // The lower part in the lab tone, cut on a slant, carried on past the sides and the
        // bottom so a wide or tall screen's margins show it too (a share image clips it).
        Canvas(Modifier.size(360.dp, 640.dp)) {
            val (w, h) = size.width to size.height
            val path = Path().apply {
                moveTo(-w, h * 0.68f); lineTo(w * 2, h * 0.32f)
                lineTo(w * 2, h * 3); lineTo(-w, h * 3); close()
            }
            drawPath(path, lab.bg)
        }
        Txt(56) { Label(if (top.size > 1) "Most attended, top ${top.size}" else "Most attended") }
        val (first, firstPercent) = top.first()
        Shaped(MaterialShapes.Cookie7Sided.toShape(), 24, 82, 88, text = "$firstPercent%", size = 25f)
        Column(Modifier.offset(126.dp, 82.dp).width(210.dp).height(88.dp), verticalArrangement = Arrangement.Center) {
            Text(titled(first), color = ink.text, style = type(24f), maxLines = 3, overflow = TextOverflow.Ellipsis)
        }
        top.drop(1).forEachIndexed { i, (name, percent) ->
            Row(
                Modifier.offset(24.dp, (182 + 54 * i).dp).width((300 - 32 * i).dp).height(48.dp)
                    .background(ink.mid, MaterialTheme.shapes.extraLarge).padding(horizontal = 16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("$percent%", Modifier.width(62.dp), color = ink.text, style = type(20f, 800, -0.04f, 1f), maxLines = 1)
                Text(titled(name), color = ink.text, style = type(if (name.length > 22) 13f else 15f, 700, -0.01f, 1.1f), maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (never.isNotEmpty()) Box(Modifier.offset(24.dp, (182 + 54 * (top.size - 1)).dp)) {
            Chip(if (never.size == 1) "Never missed: ${titled(never[0])}" else "Never missed in ${never.size} courses")
        }
        Shaped(MaterialTheme.shapes.extraExtraLarge, 22, 356, 132, 72, color = lab.shape, text = "${a.leastPercent}%", size = 38f, textColor = lab.onShape, rotate = -6f)
        Txt(446) {
            Text("Least attended", color = lab.text.copy(alpha = 0.8f), style = type(14f, 600, -0.01f, 1.3f))
            Text(titled(a.least), Modifier.padding(top = 8.dp), color = lab.text, style = type(32f))
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal fun timeSlide(r: WrappedReport): Slide? {
    // Under half an hour rounds to "0 hours in class": no slide, not a zero.
    val t = r.time?.takeIf { it.minutes >= 30 } ?: return null
    val hours = hoursRounded(t.minutes)
    // Lab minutes are part of the total; past it (or below zero) the split
    // would claim more lab time than class time.
    val labMinutes = t.labMinutes.coerceIn(0, t.minutes)
    val labHours = hoursRounded(labMinutes)
    // From theory minutes themselves, not total minus lab after each was
    // rounded: 61 minutes with 31 in labs is an hour of each, not 1 and 0.
    val theoryMinutes = t.minutes - labMinutes
    val theoryHours = hoursRounded(theoryMinutes)
    val busiest = WEEKDAYS.getOrNull(t.busiestWeekday)
    val p = r.places
    // Same rounding floor as the slide: a 10-minute room is not "0 hours here".
    val room = p?.room?.takeIf { it.isNotBlank() && p.roomMinutes >= 30 }
    val faculty = p?.faculty?.takeIf { it.isNotBlank() && p.facultyMinutes >= 30 }?.let(::titled)
    val roomHours = hoursRounded(p?.roomMinutes ?: 0)
    val facultyHours = hoursRounded(p?.facultyMinutes ?: 0)
    val tiles = listOfNotNull(
        Tile(Ink.Accent, "$hours h", "in class" + (busiest?.let { ", busiest ${it.take(3)}" } ?: "")),
        room?.let { Tile(Ink.Warning, it, "your room, ${count(roomHours, "hour")}", small = true) }
            ?: faculty?.let { Tile(Ink.Warning, it, "${count(facultyHours, "hour")} together", small = true) },
    )
    return Slide("time", Ink.Accent, tiles = tiles, fixed = false) {
        val ink = LocalInks.current
        Flow {
            Box(Modifier.fillMaxWidth().height(fits(150f, 118f).dp), Alignment.Center) {
                Box(
                    Modifier.requiredWidth(380.dp).height(fits(150f, 116f).dp).rotate(-9f).background(ink.shape, RoundedCornerShape(AppTheme.shapes.cornerRadius(80.dp))),
                    Alignment.Center,
                ) { Text("$hours", color = ink.onShape, style = type(fits(if (hours >= 1000) 96f else 116f, 92f), 800, -0.05f, 1f), maxLines = 1) }
            }
            H(if (hours == 1) "hour in class" else "hours in class", fits(34f, 30f), Modifier.padding(top = fits(26f, 18f).dp))
            P("${count(t.classes.coerceAtLeast(0), "class", "classes")} sat through" + (busiest?.let { ", busiest on ${it}s" } ?: ""), 15f, top = 6)
            if (labHours > 0 && theoryHours > 0) {
                val lab = inks(Ink.Lab)
                Box(Modifier.padding(top = 14.dp)) {
                    Split(
                        44,
                        listOf(
                            Triple("Theory $theoryHours h", theoryMinutes.toFloat(), ink.shape to ink.onShape),
                            Triple("Labs $labHours h", labMinutes.toFloat(), lab.shape to lab.onShape),
                        ),
                    )
                }
            }
            Spacer(Modifier.weight(1f).heightIn(min = 12.dp))
            if (room != null || faculty != null) Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (room != null) Column(Modifier.weight(1f).fillMaxHeight().background(ink.panel, AppTheme.shapes.panel).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    Text("Your room", color = ink.text.copy(alpha = 0.8f), style = type(12f, 600, -0.01f, 1.2f))
                    Text(room, Modifier.padding(top = 4.dp), color = ink.shape, style = type(26f, 800, -0.04f, 1.1f), maxLines = 2)
                    Text("${count(roomHours, "hour")} here, more than anywhere", Modifier.padding(top = 4.dp), color = ink.text, style = type(12f, 600, -0.01f, 1.3f), maxLines = 3)
                }
                if (faculty != null) Column(Modifier.weight(1f).fillMaxHeight().background(ink.panel, AppTheme.shapes.panel).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    Text("Your faculty", color = ink.text.copy(alpha = 0.8f), style = type(12f, 600, -0.01f, 1.2f))
                    Row(Modifier.padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        // "Dr. A." filtered to nothing and left the badge blank.
                        val initials = faculty.split(' ').filter { it.isNotBlank() && !it.endsWith('.') }.take(2)
                            .joinToString("") { it.take(1) }.ifEmpty { faculty.take(1) }
                        Box(Modifier.size(40.dp).background(ink.mid, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                            Text(initials, color = ink.text, style = type(15f, 800, -0.03f, 1f), maxLines = 1)
                        }
                        Text(faculty, Modifier.weight(1f), color = ink.text, style = type(15f, 800, -0.02f, 1.15f), maxLines = 2, overflow = TextOverflow.Ellipsis)
                    }
                    Text("${count(facultyHours, "hour")} of class together", Modifier.padding(top = 6.dp), color = ink.text, style = type(12f, 600, -0.01f, 1.3f), maxLines = 2)
                }
            }
        }
    }
}
