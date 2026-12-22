package mitaoemate.features.wrapped

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.core.WrappedReport
import mitaoemate.ui.AppTheme
import mitaoemate.ui.isoWeekday

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
internal fun marksSlide(r: WrappedReport): Slide? {
    val m = r.marks
    // Drift guards: a percent outside 0..100, a non-positive "rise" or a
    // non-positive assessment total is not a fact to print with a + sign.
    val best = m?.bestCat?.takeIf { it.percent in 0..100 && it.exam.isNotBlank() && it.course.isNotBlank() }
    // Course and its percent as one pair: course alone does not smart-cast
    // the nullable marks, so reading m.bestCoursePercent under a course
    // check did not compile.
    val course = m?.let { marks ->
        marks.bestCourse?.takeIf { it.isNotBlank() && marks.bestCoursePercent in 0..100 }
            ?.let { it to marks.bestCoursePercent }
    }
    val change = m?.catChange?.takeIf { it in 1..100 }
    val rise = m?.mostImproved?.takeIf { it.points in 1..100 && it.course.isNotBlank() }
    val a = r.assessments?.takeIf { it.total > 0 }
    val f = r.fullMarks
    if (best == null && course == null && change == null && rise == null && a == null) return null
    val tile = when {
        best != null -> Tile(Ink.Lab, "${best.percent}%", "best assessment", key = true, grades = true)
        course != null -> Tile(Ink.Lab, "${course.second}%", "best course by marks", key = true, grades = true)
        change != null -> Tile(Ink.Lab, "+$change", "points between assessments", key = true, grades = true)
        rise != null -> Tile(Ink.Lab, "+${rise.points}", "points in ${titled(rise.course)}", key = true, grades = true)
        else -> null
    }
    val tiles = listOfNotNull(tile, a?.let { Tile(Ink.Lab, "${it.total}", if (it.total == 1) "assessment" else "assessments") })
    return Slide("marks", Ink.Lab, grades = true, tiles = tiles, shareable = { !it.grades }, fixed = false) {
        val ink = LocalInks.current
        Flow {
            if (best != null) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                val s = fits(190f, 150f)
                Box(Modifier.offset(x = (-44).dp).size(s.dp).background(ink.shape, MaterialShapes.SoftBurst.toShape()), Alignment.Center) {
                    Text("${best.percent}%", Modifier.offset(x = 10.dp), color = ink.onShape, style = type(s * 0.3f, 800, -0.05f, 1f), maxLines = 1)
                }
                Column(Modifier.weight(1f).offset(x = (-40).dp)) {
                    H("Your best assessment", fits(26f, 23f))
                    P("${genericExamLabel(best.exam)} in ${titled(best.course)}", 13f, top = 6)
                }
            } else H("Your marks", fits(34f, 28f))
            Spacer(Modifier.weight(1f).heightIn(min = 10.dp))
            val rows = listOfNotNull(
                course?.let { (name, percent) -> Triple("$percent%", "Best course by marks", titled(name)) },
                change?.let { Triple("+$it", "points between assessments, on average", rise?.let { s -> "Most in ${titled(s.course)}, up ${s.points}" }) },
                // The biggest jump shows even when the average fell.
                rise?.takeIf { change == null }?.let { Triple("+${it.points}", "points between assessments, your biggest jump", titled(it.course)) },
                a?.let { all ->
                    // Full marks are a subset of the assessments; a count past
                    // the total (or a top count past the full count) is drift,
                    // not "5 full marks of 3 assessments". Missing full-marks
                    // data is not a sourced zero either: no row, rather than
                    // inventing "0 full marks".
                    f?.takeIf { it.count in 0..all.total }?.let { valid ->
                        val full = valid.count
                        Triple("$full", (if (full == 1) "full mark" else "full marks") + " of ${count(all.total, "assessment")}", valid.topCourse?.takeIf { it.isNotBlank() && full > 1 && valid.topCount in 2..full }?.let { "${valid.topCount} in ${titled(it)}" })
                    }
                },
            )
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { rows.forEach { (value, line, name) -> Wide(value, line, name) } }
            if (a != null && a.byKind.isNotEmpty()) FlowRow(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                a.byKind.filter { it.count > 0 && it.kind.isNotBlank() }.take(if (LocalFrame.current.compact) 2 else 3).forEach { Chip("${it.count} ${genericExamLabel(it.kind)}") }
            }
        }
    }
}

@Composable
private fun Wide(value: String, line: String, name: String?) {
    val ink = LocalInks.current
    Row(
        Modifier.fillMaxWidth().background(ink.panel, AppTheme.shapes.panel).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Text(value, color = ink.shape, style = type(34f, 800, -0.04f, 1.1f))
        Column {
            Text(line, color = ink.text, style = type(12f, 600, -0.01f, 1.3f))
            if (name != null) Text(name, color = ink.text, style = type(15f, 700, -0.01f, 1.3f), maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
internal fun examsSlide(r: WrappedReport): Slide? {
    // Long total: two drift-scale i32 counts wrapped the Int sum negative
    // (or to a small positive that contradicted the shapes below it), and a
    // negative half made the headline disagree with the parts printed.
    val e = r.exams?.takeIf { it.cats >= 0 && it.fats >= 0 && it.cats.toLong() + it.fats.toLong() > 0L } ?: return null
    // Bounded: a drift-scale day list composed that many weighted columns
    // (and 6dp gaps past the frame width) instead of a crunch chart.
    // An all-zero window is not a crunch week, and a last day that is not
    // the chart's last day would label the dots with the wrong range.
    val c = r.crunch?.takeIf {
        it.byDay.isNotEmpty() && it.byDay.size <= 31 && it.byDay.any { day -> day > 0 } &&
            it.lastDay.toLong() == it.firstDay.toLong() + it.byDay.size - 1L
    }
    val total = e.cats.toLong() + e.fats.toLong()
    val hours = hoursRounded(e.minutes)
    val venue = e.topVenue?.trim()?.takeIf { it.isNotEmpty() && it != "-" }
    val weekday = { d: Int -> isoWeekday(d) - 1 }
    return Slide("exams", Ink.Danger, tiles = listOf(Tile(Ink.Danger, "$total", (if (total == 1L) "exam" else "exams") + if (hours > 0) ", $hours h in halls" else "")), fixed = false) {
        val ink = LocalInks.current
        Flow {
            BigBeside("$total", fits(124f, 100f), if (total == 1L) "exam\nsat" else "exams\nsat")
            P(
                listOfNotNull(
                    e.cats.takeIf { it > 0 }?.let { count(it, "internal assessment") },
                    e.fats.takeIf { it > 0 }?.let { count(it, "final exam") },
                ).joinToString(" and ") + if (hours > 0) ", ${count(hours, "hour")} under the clock" else "",
                14f, top = 4,
            )
            BoxWithConstraints(Modifier.fillMaxWidth().padding(top = 10.dp).height(fits(104f, 88f).dp)) {
                val w = maxWidth
                val size = minOf(maxHeight, w * 0.32f)
                if (e.cats > 0) Box(Modifier.size(size).background(ink.shape, MaterialShapes.Clover8Leaf.toShape()), Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text("${e.cats}", color = ink.onShape, style = type(22f, 800, -0.03f, 1f), maxLines = 1)
                        Text("internal", color = ink.onShape, style = type(11f, 700, 0f, 1.1f), maxLines = 1)
                    }
                }
                if (e.fats > 0) Box(Modifier.offset(x = size * 0.96f, y = size * 0.08f).size(size * 0.88f).background(ink.mid, MaterialShapes.Cookie6Sided.toShape()), Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        Text("${e.fats}", color = ink.text, style = type(20f, 800, -0.03f, 1f), maxLines = 1)
                        Text("finals", color = ink.text, style = type(11f, 700, 0f, 1.1f), maxLines = 1)
                    }
                }
                if (hours > 0) Column(Modifier.align(Alignment.TopEnd).width(w * 0.34f), horizontalAlignment = Alignment.End) {
                    Box(Modifier.fillMaxWidth().height(size * 0.56f).rotate(-8f).background(ink.shape, CircleShape), Alignment.Center) {
                        Text("$hours h", color = ink.onShape, style = type(26f, 800, -0.04f, 1f), maxLines = 1)
                    }
                    Text("in exam halls", Modifier.padding(top = 8.dp), color = ink.text.copy(alpha = 0.85f), style = type(12f, 600, 0f, 1.2f))
                }
            }
            if (c != null) {
                Label("Crunch week, ${day(c.firstDay)} to ${day(c.lastDay)}", 14f)
                // repeat(negative) throws, and a drift-scale day count composed
                // that many dots: clamp each day to a drawable, honest range
                // (no real day holds more papers than this) before drawing.
                val byDay = c.byDay.map { it.coerceIn(0, 20) }
                val most = byDay.maxOrNull()?.coerceAtLeast(1) ?: 1
                val busiest = if (most > 1) byDay.indexOf(most) else -1
                BoxWithConstraints(Modifier.fillMaxWidth().weight(1f).padding(top = 8.dp).heightIn(min = 72.dp, max = 150.dp)) {
                    // The 4dp floor overflowed the box once most passed ~8:
                    // dots plus 6dp gaps ran over the label and the row
                    // below. Tighten the gap and let dots shrink instead.
                    val gap = if (most > 6) 2.dp else 6.dp
                    val dot = ((maxHeight - 34.dp - gap * most) / most).coerceIn(1.dp, 30.dp)
                    Row(Modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.Bottom) {
                        byDay.forEachIndexed { i, n ->
                            val on = i == busiest
                            Column(
                                Modifier.weight(1f).then(if (on) Modifier.background(ink.shape.copy(alpha = 0.22f), MaterialTheme.shapes.extraLarge).padding(vertical = 8.dp) else Modifier.padding(vertical = 8.dp)),
                                verticalArrangement = Arrangement.spacedBy(gap),
                                horizontalAlignment = Alignment.CenterHorizontally,
                            ) {
                                repeat(n) { Box(Modifier.size(dot).background(ink.shape, MaterialShapes.Cookie9Sided.toShape())) }
                                Text(
                                    WEEKDAYS[weekday(c.firstDay + i)].take(1),
                                    color = if (on) ink.shape else ink.text.copy(alpha = if (n > 0) 1f else 0.5f),
                                    style = type(13f, 700, 0f, 1.2f),
                                )
                            }
                        }
                    }
                }
            } else Spacer(Modifier.weight(1f))
            MiniRow(
                listOfNotNull(
                    // Only if it agrees with the chart above it: a drifted
                    // mostInADay printed "5 in a day" over single-dot days.
                    c?.mostInADay?.takeIf { it in 2..20 && it == c.byDay.maxOrNull() && c.byDay.getOrNull(c.mostDay - c.firstDay) == it }?.let { "$it in a day" to "${WEEKDAYS[weekday(c.mostDay)].take(3)} ${day(c.mostDay)}" },
                    venue?.let { it to "most of your papers" },
                    // Exam days cannot outnumber the chart's dotted days.
                    c?.takeIf { (venue == null || it.mostInADay <= 1) && it.examDays in 1..it.byDay.count { day -> day > 0 } }?.let { count(it.examDays, "day") to "with an exam" },
                ).take(2),
                Modifier.padding(top = 10.dp),
                columns = 2,
            )
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
internal fun gradesSlide(r: WrappedReport): Slide? {
    val g = r.grades ?: return null
    val mix = g.mix.filter { it.count > 0 && it.grade.isNotBlank() }
    // A grade mix has a handful of kinds; a drift-scale list composed that
    // many weighted bar segments instead of a mix.
    if (mix.size > 12) return null
    // Long sum: each count is an i32 parse, so an Int sum of
    // drift-scale grade counts wraps negative ("-3 grades"), as
    // GradeMix's bar total already guards.
    val mixTotal = mix.sumOf { it.count.toLong() }
    // Top grades are part of the mix: a count past its total contradicts
    // the bar under it, so it is dropped rather than printed.
    val s = g.sCount.takeIf { it > 0 && (mix.isEmpty() || it.toLong() <= mixTotal) }
    // Unsourced GPA semantics stay gated (see GPA_SEMANTICS_SOURCED): without a grade
    // mix there is nothing honest left to show, and credits earned are not asserted.
    if (!GPA_SEMANTICS_SOURCED && mix.isEmpty()) return null
    val earned = if (GPA_SEMANTICS_SOURCED) r.cgpa?.creditsSemester?.takeIf { it.isFinite() && it > 0 && degreeSlide(r) == null } else null
    val tile = when {
        GPA_SEMANTICS_SOURCED -> Tile(Ink.Success, gpa(g.gpa), "GPA" + (s?.let { ", ${count(it, "top grade")}" } ?: ""), key = true, grades = true)
        s != null -> Tile(Ink.Success, "$s", if (s == 1) "top grade" else "top grades", key = true, grades = true)
        else -> Tile(Ink.Success, "$mixTotal", "grades this semester", key = true, grades = true)
    }
    return Slide("grades", Ink.Success, grades = true, shareable = { !it.grades }, tiles = listOf(tile)) {
        val ink = LocalInks.current
        Shaped(MaterialShapes.Clover4Leaf.toShape(), 35, 52, 290, text = if (GPA_SEMANTICS_SOURCED) gpa(g.gpa) else "${s ?: mixTotal}", size = 88f, shapeRotate = 45f)
        Txt(352) { H(when { GPA_SEMANTICS_SOURCED -> "Semester GPA"; s != null -> "Top grades"; else -> "Your grades" }) }
        if (mix.isNotEmpty()) {
            val shades = listOf(0f, 0.28f, 0.54f, 0.7f, 0.8f, 0.86f, 0.9f)
            SplitBar(
                404, 48,
                mix.mapIndexed { i, m ->
                    val shade = shades[i.coerceAtMost(shades.lastIndex)]
                    Triple("${gradeLabel(m.grade)} ×${m.count}", m.count.toFloat(), lerp(ink.shape, ink.bg, shade) to if (shade < 0.5f) ink.onShape else ink.text)
                },
            )
        }
        if (s != null || earned != null) Txt(470) {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                if (s != null) Chip(if (g.sRecord) "${count(s, "top grade")}, your most in a semester" else count(s, "top grade"))
                if (earned != null) Chip("${credits(earned)} credits earned")
            }
        }
    }
}

internal fun previousSlide(r: WrappedReport): Slide? {
    val p = r.previous ?: return null
    // Only improvements, as the slide's wording asserts: a zero/negative or
    // non-finite change, or a before-percent below zero, is drift.
    val attendance = p.attendanceChange?.takeIf { it > 0 }?.let { change ->
        r.attendance?.takeIf { it.percent in 0..100 && it.percent - change >= 0 }?.let { it.percent to change }
    }
    val gpaPair = p.gpaChange?.takeIf { GPA_SEMANTICS_SOURCED && it.isFinite() && it > 0 && degreeSlide(r) == null }
        // A change past the current GPA printed a negative before-GPA,
        // as the attendance pair above already guards.
        ?.let { change -> r.grades?.takeIf { it.gpa.isFinite() && it.gpa - change >= 0 }?.let { it.gpa to change } }
    if (attendance == null && gpaPair == null) return null
    val tile = when {
        // Percentage points, not a relative percent.
        attendance != null -> Tile(Ink.Success, "+${attendance.second} pts", "attendance on last semester")
        gpaPair != null -> Tile(Ink.Success, "+${gpa(gpaPair.second)}", "GPA on last semester", grades = true)
        else -> return null
    }
    val then = shortName(p.semesterName).ifBlank { "Last semester" }
    val now = shortName(r.semesterName).ifBlank { "This semester" }
    return Slide("last_semester", Ink.Success, grades = gpaPair != null, tiles = listOf(tile), shareable = { hide -> !hide.grades || attendance != null }, fixed = false) { c ->
        val gpaShown = gpaPair?.takeIf { !c.hide }
        val ink = LocalInks.current
        Flow {
            Label(if (p.semesterName.isBlank()) "Better than last semester" else "Better than ${p.semesterName.trim()}")
            if (attendance != null) {
                BigBeside("+${attendance.second}", fits(120f, 96f), "points of\nattendance", headingSize = fits(28f, 24f))
            } else if (gpaShown != null) {
                BigBeside("+${gpa(gpaShown.second)}", fits(96f, 80f), "on your\nGPA", headingSize = fits(28f, 24f))
            }
            Spacer(Modifier.weight(1f).heightIn(min = 12.dp))
            if (attendance != null) {
                val (percent, change) = attendance
                Compare("Attendance", "$then, ${percent - change}%", "$now, $percent%", "up $change", (percent - change).toFloat() / percent)
            }
            if (gpaShown != null) {
                val (value, change) = gpaShown
                Box(Modifier.padding(top = if (attendance != null) 18.dp else 0.dp)) {
                    Compare("GPA", "$then, ${gpa(value - change)}", "$now, ${gpa(value)}", "up ${gpa(change)}", ((value - change) / value).toFloat())
                }
            }
            // One fact left: what moved it, so the slide isn't half empty.
            if ((attendance == null) != (gpaShown == null)) {
                val a = r.attendance
                MiniRow(
                    listOfNotNull(
                        a?.takeIf { it.attended > 0 }?.let { "${it.attended}" to "classes attended this semester" },
                        r.streak?.takeIf { it.length > 0 }?.let { "${it.length}" to "in a row, your longest run" }
                            ?: r.time?.takeIf { hoursRounded(it.minutes) > 0 }?.let { "${hoursRounded(it.minutes)} h" to "in class" },
                    ),
                    Modifier.padding(top = 14.dp),
                    columns = 2,
                )
            }
            Shapes(ink)
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Shapes(ink: Inks) {
    Row(Modifier.fillMaxWidth().padding(top = 14.dp), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.Bottom) {
        Box(Modifier.size(28.dp).background(ink.mid, MaterialShapes.Cookie6Sided.toShape()))
        Box(Modifier.padding(start = 8.dp).size(44.dp).rotate(12f).background(ink.shape, MaterialShapes.SoftBurst.toShape()))
    }
}

@Composable
private fun Compare(label: String, before: String, after: String, change: String, ratio: Float) {
    val ink = LocalInks.current
    Column(Modifier.fillMaxWidth()) {
        Label(label)
        Box(
            // coerceIn passes NaN through (a 0/0 before/after ratio
            // from a drifted report), and fillMaxWidth(NaN) throws.
            Modifier.padding(top = 10.dp).fillMaxWidth(if (ratio.isFinite()) ratio.coerceIn(0.45f, 0.9f) else 0.45f).height(34.dp).background(lerp(ink.bg, ink.shape, 0.4f), RoundedCornerShape(AppTheme.shapes.cornerRadius(17.dp))).padding(start = 14.dp),
            Alignment.CenterStart,
        ) { Text(before, color = ink.text, style = type(13f, 700, -0.01f, 1.2f), maxLines = 1) }
        Row(
            Modifier.padding(top = 6.dp).fillMaxWidth().height(52.dp).background(ink.shape, AppTheme.shapes.card).padding(horizontal = 18.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(after, color = ink.onShape, style = type(18f, 800, -0.02f, 1.2f), maxLines = 1)
            Text(change, color = ink.onShape, style = type(18f, 800, -0.02f, 1.2f), maxLines = 1)
        }
    }
}
