package mitaoemate.features.coursepage

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Paperclip
import mitaoemate.core.Lecture
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.formatDay
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)
@Composable
internal fun LectureCard(
    lecture: Lecture,
    today: Int,
    planned: Boolean,
    next: Boolean,
    busy: Set<String>,
    onMaterial: (String) -> Unit,
    shape: Shape,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val accent = AppTheme.tones.accentTone
    val faded = planned && !next
    val strong = if (faded) scheme.onSurfaceVariant else scheme.onSurface
    val day = lecture.day
    val materials = lecture.materials.filter { it.path.isNotBlank() }
    Card(
        modifier.fillMaxWidth(),
        shape = shape,
        colors = CardDefaults.cardColors(containerColor = if (next) accent.subtle else AppTheme.colors.card),
    ) {
        Row(Modifier.padding(start = Space.md, top = Space.md, end = Space.lg, bottom = if (materials.isEmpty()) Space.md else Space.sm), verticalAlignment = Alignment.Top) {
            Column(
                Modifier.size(44.dp, 48.dp).background(if (next) AppTheme.colors.card else scheme.surfaceContainerHigh, AppTheme.shapes.large),
                Arrangement.Center,
                Alignment.CenterHorizontally,
            ) {
                Text(
                    (day?.let { formatDay(it, "MMM") } ?: lecture.weekday.trim().ifBlank { "—" }).uppercase(),
                    style = MaterialTheme.typography.labelSmall,
                    color = scheme.onSurfaceVariant,
                    // Fixed 44x48dp box: a full weekday ("WEDNESDAY") must ellipsize
                    // on one line, not wrap and push the day number out of the box.
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(day?.let { formatDay(it, "d") } ?: "—", style = MaterialTheme.typography.titleMediumEmphasized.nums(), color = strong)
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        listOf(lecture.serial.trim().takeIf { it.isNotEmpty() }?.let { "#$it" }.orEmpty(), lecture.weekday.trim()).filter { it.isNotEmpty() }.joinToString(" · ").ifBlank { "Lecture" },
                        // Weight + ellipsis: a long serial/weekday must not push the
                        // TODAY/NEXT/PLANNED badge off the card.
                        Modifier.weight(1f, fill = false),
                        style = MaterialTheme.typography.labelMedium.nums(),
                        color = scheme.onSurfaceVariant,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    when {
                        next -> {
                            Spacer(Modifier.width(Space.sm))
                            ToneBadge(if (day == today) "TODAY" else "NEXT", tone = accent, solid = true)
                        }
                        planned -> {
                            Spacer(Modifier.width(Space.sm))
                            ToneBadge("PLANNED")
                        }
                    }
                }
                Spacer(Modifier.height(2.dp))
                Text(lecture.topic.trim().ifBlank { "No topic given" }, style = MaterialTheme.typography.bodyLarge, color = strong)
                if (materials.isNotEmpty()) {
                    // Chips keep 48dp touch targets: 8dp above and below each is already gap.
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(Space.xs + 2.dp), verticalArrangement = Arrangement.spacedBy(Space.xs)) {
                        materials.forEachIndexed { index, material ->
                            FileChip(
                                Lucide.Paperclip,
                                // Blank labels are numbered when there are several: identical
                                // "Material" chips give no way to tell the files apart.
                                material.label.trim().ifBlank { if (materials.size > 1) "Material ${index + 1}" else "Material" },
                                material.path in busy,
                                { onMaterial(material.path) },
                                Modifier.testTag("coursepage.material.${lecture.serial}.$index"),
                                tonal = true,
                                solid = next,
                            )
                        }
                    }
                }
            }
        }
    }
}
