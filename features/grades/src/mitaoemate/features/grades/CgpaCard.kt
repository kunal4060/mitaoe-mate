package mitaoemate.features.grades

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import mitaoemate.core.GradeHistory
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.nums
import mitaoemate.ui.labelMediumSemiBold

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CgpaCard(history: GradeHistory, insights: Boolean = true, modifier: Modifier = Modifier) {
    val muted = AppTheme.tones.accentTone.onSubtle
    val label = MaterialTheme.typography.labelMediumSemiBold
    // Undated sessions (blank short label) have no place on a time axis, and a
    // non-finite or out-of-scale GPA would poison the trend's scale (or be
    // relabelled 10.00/0.00 by clamping); both stay out. Filtering here,
    // not only in GpaTrend, keeps `blocks` from reserving an empty chart.
    val trend = if (insights) history.sessions.mapNotNull { s ->
        s.gpa?.takeIf { it.isFinite() && it in 0.0..10.0 && s.short.isNotBlank() }?.let { s.short.trim() to it }
    } else emptyList()
    val blocks = if (trend.size >= 2) 2 else 1
    Column(modifier.fillMaxWidth().testTag("grades.cgpa"), verticalArrangement = Arrangement.spacedBy(3.dp)) {
        AccentBlock(Modifier.fillMaxWidth(), attached(0, blocks)) {
            val who = listOf(history.name, history.regNo).map { it.trim() }.filter { it.isNotEmpty() }.joinToString(" · ")
            if (who.isNotEmpty()) {
                Text(who, style = label, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Spacer(Modifier.height(Space.md))
            }
            Text("CGPA", style = label, color = muted)
            val big = MaterialTheme.typography.displayLargeEmphasized.nums(fontSize = 68.sp, lineHeight = 72.sp)
            // "NaN"/"Infinity" parse as doubles but are not a CGPA to
            // count up to, and neither is an out-of-scale drift value
            // (100, -5): those show as given, ellipsised, not animated.
            // The count-up's final frame is fixed2, so it may only run
            // when that is exactly what ERP printed: "9.5" must not
            // become "9.50", and "8.755"/"9.999" must never round to a
            // different CGPA ("8.76"/"10.00") than the printed one.
            val printed = history.cgpa.trim()
            val cgpa = printed.toDoubleOrNull()?.takeIf { it.isFinite() && it in 0.0..10.0 && it.fixed2() == printed }
            if (cgpa == null) Text(printed.ifEmpty { "—" }, Modifier.testTag("grades.cgpa.value"), style = big, maxLines = 1, overflow = TextOverflow.Ellipsis)
            else CountUp(cgpa, big, Modifier.testTag("grades.cgpa.value"))
            Spacer(Modifier.height(Space.md))
            Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                Stat("Credits earned", history.creditsEarned, Modifier.weight(1f))
                Stat("Registered", history.creditsRegistered, Modifier.weight(1f))
            }
            if (history.mix.any { it.count > 0 }) {
                Spacer(Modifier.height(Space.lg))
                GradeMix(history.mix)
            }
        }
        if (blocks == 2) {
            AccentBlock(Modifier.fillMaxWidth(), attached(1, blocks)) {
                Text("GPA by semester", style = label, color = muted)
                Spacer(Modifier.height(Space.sm))
                GpaTrend(trend)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Stat(label: String, value: String, modifier: Modifier) {
    Column(modifier.background(MaterialTheme.colorScheme.surface.copy(alpha = 0.35f), AppTheme.shapes.tile).padding(horizontal = Space.md, vertical = 10.dp)) {
        Text(value.trim().ifEmpty { "–" }, style = MaterialTheme.typography.titleLargeEmphasized.nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
        Text(label, style = MaterialTheme.typography.labelMediumSemiBold, color = AppTheme.tones.accentTone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
