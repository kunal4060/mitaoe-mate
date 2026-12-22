package mitaoemate.features.exams

import androidx.compose.animation.*
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.core.rememberTransition
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.ui.draw.clip
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.graphics.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Calendar
import com.composables.icons.lucide.ChevronDown
import com.composables.icons.lucide.CircleCheck
import com.composables.icons.lucide.Lucide
import mitaoemate.core.ScheduledPaper
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.clock
import mitaoemate.ui.formatDay
import mitaoemate.ui.formatMinutes
import mitaoemate.ui.is24Hour
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.tappable

/**
 * A printed time only if it is a minute of the day (end may be 24:00):
 * clock() wraps, so a corrupt start of 1500 read as a plausible "01:00"
 * and the countdown claimed a day-long wait, instead of the time being
 * absent as examPaperDone already treats it.
 */
private fun Int?.timeOfDay(allowMidnight: Boolean = false): Int? =
    this?.takeIf { it in 0..(if (allowMidnight) 24 * 60 else 24 * 60 - 1) }

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ExamCard(
    paper: ScheduledPaper,
    today: Int,
    minute: Int,
    done: Boolean,
    next: Boolean,
    open: Boolean,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier,
    shape: Shape = AppTheme.shapes.large,
) {
    val motion = MaterialTheme.motionScheme
    val h24 = is24Hour()
    val name = paper.name.ifBlank { paper.code.ifBlank { "Exam" } }
    Card(
        modifier.fillMaxWidth()
            .tappable(if (done) onToggle else null, name, Role.Button, pressedScale = 0.99f)
            // Merged: without it an upcoming (non-tappable) card announced
            // this summary and then every child text again.
            .semantics(mergeDescendants = true) {
                if (done) stateDescription = if (open) "expanded, finished" else "collapsed, finished"
                // Merged descendants means this summary is all a screen
                // reader gets: seat/reporting/end must be in it, not only
                // in the tiles it replaces. Code/slot/session too: with no
                // start time the session (FN/AN) is the only time there is.
                contentDescription = listOfNotNull(
                    name,
                    paper.code.takeIf { it.isNotBlank() && it.trim() != name.trim() },
                    paper.slot.takeIf { it.isNotBlank() }?.let { "slot $it" },
                    paper.day?.let { formatDay(it, "EEEE d MMMM") },
                    paper.start.timeOfDay()?.let { clock(it, h24) },
                    paper.end.timeOfDay(allowMidnight = true)?.let { "to ${clock(it, h24)}" },
                    paper.session?.takeIf { it.isNotBlank() && paper.start.timeOfDay() == null },
                    paper.reporting.timeOfDay()?.let { "report ${clock(it, h24)}" },
                    paper.venue?.takeIf { it.isNotBlank() }?.let { "venue $it" },
                    paper.seatNo?.takeIf { it.isNotBlank() }?.let { "seat no. $it" },
                    paper.seat?.takeIf { it.isNotBlank() }?.let { "seat $it" },
                    if (next) "next" else null,
                ).joinToString(", ")
            },
        shape = shape,
        colors = CardDefaults.cardColors(containerColor = if (next) AppTheme.tones.accentTone.subtle else AppTheme.colors.card),
    ) {
        if (!done) {
            Full(paper, today, minute, next, h24)
        } else {
            // Transition state starts at the first open value, so the
            // first composition does not animate and later toggles do —
            // no snapshot state written during composition to gate it.
            val initialOpen = remember { open }
            val state = remember { MutableTransitionState(initialOpen) }
            state.targetState = open
            val transition = rememberTransition(state, label = "exam-card")
            transition.AnimatedContent(
                transitionSpec = {
                    fadeIn(motion.defaultEffectsSpec()) togetherWith fadeOut(motion.fastEffectsSpec()) using
                        SizeTransform(clip = true) { _, _ -> motion.defaultSpatialSpec() }
                },
            ) { full ->
                if (full) Full(paper, today, minute, next, h24) else Folded(paper, today, h24)
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Full(paper: ScheduledPaper, today: Int, minute: Int, next: Boolean, h24: Boolean) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val day = paper.day
    Column(Modifier.padding(Space.lg)) {
        if (day != null && day < today) {
            StatusChip(formatDay(day, "EEE d MMM"), tones.accentTone, icon = Lucide.Calendar)
            Spacer(Modifier.height(Space.sm))
        }
        if (next) {
            val start = paper.start.timeOfDay()
            Row(Modifier.padding(bottom = Space.md), horizontalArrangement = Arrangement.spacedBy(Space.sm), verticalAlignment = Alignment.CenterVertically) {
                StatusChip("Next", tones.accentTone, solid = true)
                if (day == today && start != null && minute in 0 until 24 * 60 && start > minute) {
                    Text("in ${formatMinutes(start - minute)}", style = MaterialTheme.typography.labelLarge.nums(), color = tones.accentTone.onSubtle)
                }
            }
        }
        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Text(paper.name.ifBlank { paper.code.ifBlank { "Exam" } }, style = MaterialTheme.typography.titleMedium, maxLines = 2, overflow = TextOverflow.Ellipsis)
                // No empty code/slot line: a blank Text still took a line's
                // height under the title when both fields were absent.
                val subtitle = listOf(
                    // Not when the code is already the title (ERP printed
                    // it as the name too): "CS101 / CS101 · B1".
                    paper.code.takeIf { paper.name.isNotBlank() && it.trim() != paper.name.trim() }.orEmpty(),
                    paper.slot,
                ).filter { it.isNotBlank() }.joinToString(" · ")
                if (subtitle.isNotEmpty()) {
                    Spacer(Modifier.height(2.dp))
                    Text(
                        subtitle,
                        style = MaterialTheme.typography.labelMedium,
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Spacer(Modifier.width(Space.md))
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    paper.start.timeOfDay()?.let { clock(it, h24) } ?: paper.session?.takeIf { it.isNotBlank() } ?: "–",
                    style = MaterialTheme.typography.titleMediumEmphasized.nums(),
                )
                paper.end.timeOfDay(allowMidnight = true)?.let {
                    Text("to ${clock(it, h24)}", style = MaterialTheme.typography.labelMedium.nums(), color = scheme.onSurfaceVariant)
                }
            }
        }
        // Blank printed fields are absent fields: no empty Venue/Seat tiles.
        val facts = listOfNotNull(
            paper.venue?.takeIf { it.isNotBlank() }?.let { "Venue" to it },
            paper.seatNo?.takeIf { it.isNotBlank() }?.let { "Seat no." to it },
            paper.seat?.takeIf { it.isNotBlank() }?.let { "Seat" to it },
            paper.reporting.timeOfDay()?.let { "Report" to clock(it, h24) },
        )
        val tile = if (next) AppTheme.colors.card else scheme.surfaceContainerHigh
        if (facts.isNotEmpty()) Column(Modifier.padding(top = Space.md).clip(AppTheme.shapes.large), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            facts.chunked(2).forEach { row ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    row.forEach { (label, value) -> Fact(label, value, tile, next && (label == "Venue" || label == "Seat no."), Modifier.weight(1f)) }
                    if (row.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Fact(label: String, value: String, fill: Color, large: Boolean, modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    Column(modifier.background(fill, AppTheme.shapes.tight).padding(horizontal = Space.md, vertical = Space.sm)) {
        Text(label.uppercase(), style = MaterialTheme.typography.labelSmall, color = scheme.onSurfaceVariant)
        Spacer(Modifier.height(2.dp))
        Text(value, style = (if (large) MaterialTheme.typography.titleLargeEmphasized else MaterialTheme.typography.titleSmall).nums(), maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun Folded(paper: ScheduledPaper, today: Int, h24: Boolean) {
    val muted = MaterialTheme.colorScheme.onSurfaceVariant
    val day = paper.day
    Row(Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.md), verticalAlignment = Alignment.CenterVertically) {
        if (day != null && day < today) {
            DateBlock(day, neutralTone)
        } else {
            Icon(Lucide.CircleCheck, null, Modifier.size(16.dp), tint = muted)
        }
        Spacer(Modifier.width(Space.md))
        Column(Modifier.weight(1f)) {
            Text(paper.name.ifBlank { paper.code.ifBlank { "Exam" } }, style = MaterialTheme.typography.bodyMedium, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
            paper.venue?.takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.labelMedium, color = muted, maxLines = 1, overflow = TextOverflow.Ellipsis) }
        }
        paper.start.timeOfDay()?.let {
            Spacer(Modifier.width(Space.md))
            Text(clock(it, h24), style = MaterialTheme.typography.labelMedium.nums(), color = muted)
        }
        Icon(Lucide.ChevronDown, null, Modifier.padding(start = Space.sm).size(16.dp), tint = muted)
    }
}
