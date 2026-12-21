package mitaoemate.features.wrapped

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.*
import androidx.compose.ui.geometry.*
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.unit.dp
import mitaoemate.core.WrappedFfcs
import mitaoemate.core.WrappedFfcsPart
import mitaoemate.core.WrappedGrade
import mitaoemate.core.WrappedReport
import mitaoemate.ui.AppTheme

private fun hours(minutes: Int) = ((minutes.toLong() * 10L + 30L) / 60L).let { "${it / 10}.${it % 10}" }

private fun WrappedFfcs.good(part: WrappedFfcsPart) = when (part) {
    WrappedFfcsPart.EARLY -> if (early == 0) "no before-9 starts" else "few before-9 starts"
    WrappedFfcsPart.GAPS -> "short waits between classes"
    WrappedFfcsPart.LUNCH -> "lunch kept free"
    WrappedFfcsPart.FREE_DAYS -> freeDays.filter { it in WEEKDAYS.indices }.let { valid -> valid.singleOrNull()?.let { "${WEEKDAYS[it]}s free" } ?: "${valid.size} free days" }
}

private fun WrappedFfcs.bad(part: WrappedFfcsPart) = when (part) {
    WrappedFfcsPart.EARLY -> "${count(early, "class before 9 AM", "classes before 9 AM")} a week"
    WrappedFfcsPart.GAPS -> "${hours(gapMinutes)} h of waiting a week"
    WrappedFfcsPart.LUNCH -> "lunch squeezed on ${count(classDays - lunchFreeDays, "day")}"
    WrappedFfcsPart.FREE_DAYS -> "no day off"
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
internal fun timetableSlide(r: WrappedReport): Slide? {
    val f = r.ffcs?.takeIf { it.week.isNotEmpty() } ?: return null
    return Slide("timetable", Ink.Warning, tiles = listOf(Tile(Ink.Warning, "${f.score}", "timetable score, of 100")), fixed = false) {
        val ink = LocalInks.current
        Flow {
            Label("Timetable verdict")
            Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                val s = fits(140f, 112f)
                Box(Modifier.size(s.dp).rotate(-4f).background(ink.shape, MaterialShapes.Cookie12Sided.toShape()), Alignment.Center) {
                    Text("${f.score}", color = ink.onShape, style = type(s * 0.42f, 800, -0.05f, 1f), maxLines = 1)
                }
                Column(Modifier.weight(1f)) {
                    H(
                        when (f.grade) {
                            WrappedGrade.S -> "A kind\ntimetable"
                            WrappedGrade.A -> "A good\ntimetable"
                            WrappedGrade.B -> "Pretty good\nweeks"
                            WrappedGrade.C -> "Your timetable\nhad its moments"
                            WrappedGrade.D -> "Your timetable\nwas not kind"
                            WrappedGrade.E -> "Your timetable\nfought back"
                        },
                        fits(26f, 23f),
                    )
                    val why = if (f.best == f.worst) f.good(f.best) else "${f.good(f.best)}, but ${f.bad(f.worst)}"
                    P("Score ${f.score} of 100. ${why.replaceFirstChar { it.uppercase() }}.", 13f, top = 8)
                }
            }
            Week(f, Modifier.fillMaxWidth().weight(1f).padding(top = 22.dp).heightIn(min = 96.dp, max = 190.dp))
            if (f.week.any { it.lab }) Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                listOf(ink.shape to "Theory", Ink.Lab.tone().base to "Lab").forEach { (color, label) ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        Box(Modifier.size(10.dp).background(color, AppTheme.shapes.bar))
                        Text(label, color = ink.text.copy(alpha = 0.85f), style = type(11f, 700, 0f, 1.2f))
                    }
                }
            }
            FlowRow(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                val freeDays = f.freeDays.filter { it in WEEKDAYS.indices }
                Chip(
                    when (freeDays.size) {
                        0 -> "No day off"
                        1 -> "Free ${WEEKDAYS[freeDays[0]]}s"
                        else -> "${freeDays.size} free days a week"
                    },
                )
                Chip(if (f.lunchFreeDays >= f.classDays) "Lunch untouched" else "Lunch free ${f.lunchFreeDays} of ${f.classDays} days")
                Chip(if (f.early == 0) "No before-9 starts" else "${count(f.early, "class before 9 AM", "classes before 9 AM")} a week")
            }
            MiniRow(
                listOfNotNull(
                    "${hours(f.gapMinutes)} h" to "waiting between classes a week",
                    if (f.sprints > 0) "${f.sprints}" to listOfNotNull(f.sprintFrom, f.sprintTo).joinToString(" → ").ifEmpty { "block" } + " dashes a week"
                    else "${f.lunchFreeDays} of ${f.classDays}" to "lunches kept free",
                ),
                Modifier.padding(top = 10.dp),
                columns = 2,
            )
        }
    }
}

@Composable
private fun Week(f: WrappedFfcs, modifier: Modifier) {
    val ink = LocalInks.current
    val lab = Ink.Lab.tone().base
    val measurer = rememberTextMeasurer()
    val axis = type(11f, 600, 0f, 1.1f).copy(color = ink.text.copy(alpha = 0.85f))
    val bold = type(11f, 800, 0f, 1.1f).copy(color = ink.text)
    val days = if (f.week.any { it.day == 6 }) 7 else 6
    val h0 = minOf(8, f.week.minOf { it.start } / 60)
    val h1 = maxOf(19, (f.week.maxOf { it.end } + 59) / 60)
    Canvas(modifier.padding(top = 4.dp)) {
        val labelW = 32.dp.toPx()
        val w = size.width - labelW
        val rowH = (size.height - 18.dp.toPx()) / days
        val bar = (rowH * 0.78f).coerceAtMost(22.dp.toPx())
        val xOf = { minute: Int -> labelW + w * ((minute / 60f - h0) / (h1 - h0)) }
        val lunch0 = xOf(12 * 60 + 30)
        val lunch1 = xOf(14 * 60)
        drawRoundRect(
            ink.text.copy(alpha = 0.55f), Offset(lunch0, -4.dp.toPx()), Size(lunch1 - lunch0, rowH * days + 2.dp.toPx()), CornerRadius(7.dp.toPx()),
            style = Stroke(1.4.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 4.dp.toPx()))),
        )
        label(measurer, "lunch", axis, Offset((lunch0 + lunch1) / 2, rowH * days + 3.dp.toPx()), center = true, clampTo = size.width)
        for (d in 0 until days) {
            val y = d * rowH
            label(measurer, WEEKDAYS[d].take(3), bold, Offset(0f, y + (bar - 13.dp.toPx()) / 2))
            drawRoundRect(ink.text.copy(alpha = 0.07f), Offset(labelW, y), Size(w, bar), CornerRadius(7.dp.toPx()))
            val today = f.week.filter { it.day == d }
            today.forEach { slot ->
                val x0 = xOf(slot.start) + 1.dp.toPx()
                val x1 = xOf(slot.end) - 1.dp.toPx()
                drawRoundRect(if (slot.lab) lab else ink.shape, Offset(x0, y), Size((x1 - x0).coerceAtLeast(3.dp.toPx()), bar), CornerRadius(6.dp.toPx()))
            }
            if (today.isEmpty() && d < 6) label(measurer, "free, every week", bold.copy(color = ink.shape), Offset(labelW + 8.dp.toPx(), y + (bar - 13.dp.toPx()) / 2))
        }
    }
}
