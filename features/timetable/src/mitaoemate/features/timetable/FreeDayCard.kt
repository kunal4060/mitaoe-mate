package mitaoemate.features.timetable

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarOff
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PartyPopper
import com.composables.icons.lucide.PenLine
import com.composables.icons.lucide.SunMedium
import mitaoemate.core.CalendarMark
import mitaoemate.ui.AppTheme
import mitaoemate.ui.StatusChip
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.flashOnChange
import mitaoemate.ui.clock
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FreeDayCard(
    d: AgendaDay,
    countdown: String?,
    h24: Boolean,
) {
    val tones = AppTheme.tones
    val scheme = MaterialTheme.colorScheme
    val papers = d.day.papers
    // The hero names the day's first paper: list order is the producer's, so an
    // unsorted list would headline the afternoon paper and hide the morning start.
    val exam = papers.sortedWith(compareBy({ it.start == null }, { it.start ?: Int.MAX_VALUE })).firstOrNull()
    val off = d.freeReason
    val mark = if (exam != null) CalendarMark.EXAM else off?.mark
    val (icon, tone) = when (mark) {
        CalendarMark.EXAM -> Lucide.PenLine to tones.warning
        CalendarMark.HOLIDAY -> Lucide.PartyPopper to tones.success
        null -> Lucide.SunMedium to tones.accentTone
        else -> Lucide.CalendarOff to tones.accentTone
    }
    val title = when {
        exam != null -> exam.course.ifBlank { exam.name }.ifBlank { "Exam" } + if (papers.size > 1) " +${papers.size - 1} more" else ""
        off != null -> off.title.ifBlank { "No classes" }
        d.schedule.isEmpty() -> "No classes"
        else -> "Free day"
    }
    val eyebrow = when (mark) {
        CalendarMark.HOLIDAY -> if (d.day.named) "Holiday" else null
        CalendarMark.EXAM -> if (exam != null) listOfNotNull(
            // The title already falls back to the paper name when the course is blank;
            // repeating it in the eyebrow said the same thing twice.
            exam.name.takeIf { it.isNotBlank() && exam.course.isNotBlank() && !it.trim().equals(exam.course.trim(), ignoreCase = true) },
            exam.start?.let { clock(it, h24) },
        ).joinToString(" · ").ifBlank { "Exam" } else "Exam · no classes"
        null -> null
        else -> "No classes"
    }
    // Hero radius 28dp (extraLargeIncreased), as FocusCard/DaySummary:
    // the generic Surface card shape is 16dp and broke the hero line.
    Card(
        modifier = Modifier
            .fillMaxWidth()
            .flashOnChange(listOf(mark, title, countdown), AppTheme.shapes.extraLargeIncreased, tone.base)
            .testTag("timetable.free"),
        shape = AppTheme.shapes.extraLargeIncreased,
        colors = CardDefaults.cardColors(containerColor = tone.subtle, contentColor = tone.onSubtle),
    ) {
        CompositionLocalProvider(LocalContentColor provides tone.onSubtle) {
            Column(Modifier.padding(20.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    ThemeBadge(BadgeRole.Hero, tone.base, Modifier.size(72.dp), variant = 0) {
                        Icon(icon, null, Modifier.size(28.dp), tint = scheme.surface)
                    }
                    Spacer(Modifier.width(16.dp))
                    Column(Modifier.weight(1f)) {
                        if (eyebrow != null) {
                            StatusChip(eyebrow, tone, solid = true)
                            Spacer(Modifier.height(6.dp))
                        }
                        Text(title, style = MaterialTheme.typography.headlineSmallEmphasized, maxLines = 2, overflow = TextOverflow.Ellipsis)
                        if (countdown != null) {
                            Text(countdown, style = MaterialTheme.typography.bodySmall.nums(), color = tone.onSubtle.copy(alpha = 0.85f), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                }
            }
        }
    }
}
