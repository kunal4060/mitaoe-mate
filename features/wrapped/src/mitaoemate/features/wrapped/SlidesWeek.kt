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

// Sign-aware tenths: the old form printed a negative gap as "0.-4"
// (truncating division left a negative remainder under a zero whole part).
private fun hours(minutes: Int): String {
    val tenths = (kotlin.math.abs(minutes.toLong()) * 10L + 30L) / 60L
    val sign = if (minutes < 0 && tenths > 0L) "-" else ""
    return "$sign${tenths / 10}.${tenths % 10}"
}

// Free days are Monday-to-Saturday in the core (Sunday is not a college
// day it counts), deduplicated: "no day off" overclaimed a free Sunday,
// and a duplicated day counted twice.
// A weekday the grid draws classes on is not free, whatever the field says:
// the chip and verdict must agree with the week under them.
private fun WrappedFfcs.freeWeekdays() =
    freeDays.filter { it in 0..5 }.distinct().filter { day -> validSlots().none { it.day == day } }

private fun WrappedFfcs.validSlots() =
    week.filter { it.day in 0..6 && it.start in 0..1439 && it.end in 1..1440 && it.end > it.start }

// Verdicts state the actual figure, not an absolute the chips below can
// contradict ("lunch kept free" over "Lunch free 2 of 5 days", "0 free
// weekdays" as the best part, "no weekday off" when a weekday is free):
// best/worst are core rankings, so the wording must hold even when the
// ranked part is only relatively good or bad.
private fun WrappedFfcs.good(part: WrappedFfcsPart) = when (part) {
    WrappedFfcsPart.EARLY -> if (early == 0) "no before-9 starts" else "${count(early, "class before 9 AM", "classes before 9 AM")} a week"
    WrappedFfcsPart.GAPS -> "${hours(gapMinutes)} h of waiting between classes a week"
    WrappedFfcsPart.LUNCH -> if (lunchFreeDays >= classDays) "lunch kept free" else "lunch free $lunchFreeDays of $classDays days"
    WrappedFfcsPart.FREE_DAYS -> freeWeekdays().let { valid -> when (valid.size) { 0 -> "no weekday off"; 1 -> "${WEEKDAYS[valid[0]]}s free"; else -> "${valid.size} free weekdays" } }
}

private fun WrappedFfcs.bad(part: WrappedFfcsPart) = when (part) {
    WrappedFfcsPart.EARLY -> "${count(early, "class before 9 AM", "classes before 9 AM")} a week"
    WrappedFfcsPart.GAPS -> "${hours(gapMinutes)} h of waiting a week"
    WrappedFfcsPart.LUNCH -> "lunch squeezed on ${count(classDays - lunchFreeDays, "day")}"
    WrappedFfcsPart.FREE_DAYS -> freeWeekdays().let { valid -> when (valid.size) { 0 -> "no weekday off"; 1 -> "only ${WEEKDAYS[valid[0]]}s free"; else -> "${valid.size} free weekdays" } }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
internal fun timetableSlide(r: WrappedReport): Slide? {
    // A score outside 0..100, negative counts, or lunch-free days past the
    // class days are drift the chips below would print as facts
    // ("lunch squeezed on -1 days", "Lunch free 9 of 5 days").
    val f = r.ffcs?.takeIf {
        // Bounded slots: a drift-scale week drew that many canvas bars.
        // Class days are days of one week, so past 7 the lunch chips
        // printed a denominator no week can hold.
        it.validSlots().size in 1..200 &&
            it.score in 0..100 && it.early >= 0 && it.gapMinutes >= 0 && it.sprints >= 0 &&
            it.classDays in 1..7 && it.lunchFreeDays in 0..it.classDays
    } ?: return null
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
            if (f.validSlots().any { it.lab }) Row(Modifier.padding(top = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                listOf(ink.shape to "Theory", Ink.Lab.tone().base to "Lab").forEach { (color, label) ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        Box(Modifier.size(10.dp).background(color, AppTheme.shapes.bar))
                        Text(label, color = ink.text.copy(alpha = 0.85f), style = type(11f, 700, 0f, 1.2f))
                    }
                }
            }
            FlowRow(Modifier.fillMaxWidth().padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                val freeDays = f.freeWeekdays()
                Chip(
                    when (freeDays.size) {
                        0 -> "No weekday off"
                        1 -> "Free ${WEEKDAYS[freeDays[0]]}s"
                        else -> "${freeDays.size} free weekdays a week"
                    },
                )
                Chip(if (f.lunchFreeDays >= f.classDays) "Lunch untouched" else "Lunch free ${f.lunchFreeDays} of ${f.classDays} days")
                Chip(if (f.early == 0) "No before-9 starts" else "${count(f.early, "class before 9 AM", "classes before 9 AM")} a week")
            }
            MiniRow(
                listOfNotNull(
                    "${hours(f.gapMinutes)} h" to "waiting between classes a week",
                    // A dash needs two different blocks: one end alone (or
                    // the same block twice) is not the pair the core counted.
                    if (f.sprints > 0) "${f.sprints}" to (f.sprintFrom?.takeIf { it.isNotBlank() }?.let { from ->
                        f.sprintTo?.takeIf { it.isNotBlank() && it != from }?.let { to -> "$from → $to" }
                    } ?: "block") + " dashes a week"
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
    // Only drawable slots set the axis or draw: a slot on day 7+ or ending
    // before it starts otherwise stretched the scale or drew a phantom
    // minimum-width class.
    val slots = f.validSlots()
    val days = if (slots.any { it.day == 6 }) 7 else 6
    val h0 = minOf(8, slots.minOfOrNull { it.start }?.div(60) ?: 8)
    val h1 = maxOf(19, ((slots.maxOfOrNull { it.end } ?: 19 * 60) + 59) / 60)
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
            val today = slots.filter { it.day == d }
            today.forEach { slot ->
                val x0 = xOf(slot.start) + 1.dp.toPx()
                val x1 = xOf(slot.end) - 1.dp.toPx()
                drawRoundRect(if (slot.lab) lab else ink.shape, Offset(x0, y), Size((x1 - x0).coerceAtLeast(3.dp.toPx()), bar), CornerRadius(6.dp.toPx()))
            }
            if (today.isEmpty() && d < 6) label(measurer, "free, every week", bold.copy(color = ink.shape), Offset(labelW + 8.dp.toPx(), y + (bar - 13.dp.toPx()) / 2))
        }
    }
}
