package mitaoemate.features.coursepage

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Check
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.Lucide
import mitaoemate.core.CourseSection
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.tappable

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun SectionRow(section: CourseSection, selected: Boolean, onPress: () -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val accent = AppTheme.tones.accentTone
    val mine = Settings.current.calculatedInsights && section.mine
    val faculty = section.faculty.trim()
    val detail = listOf(section.slot.trim(), section.school.trim()).filter { it.isNotEmpty() }.joinToString(" · ")
    // TalkBack gets what sighted users see: faculty, slot/school, YOURS, selected.
    // The old label was the faculty alone, so two sections of one faculty (or the
    // student's own) were indistinguishable without sight.
    val label = listOf(
        faculty.ifBlank { "Faculty not listed" },
        detail,
        if (mine) "yours" else "",
        if (selected) "selected" else "",
    ).filter { it.isNotEmpty() }.joinToString(", ")
    Card(
        modifier.fillMaxWidth()
            .tappable(onPress, label, Role.Button, haptic = true, pressedScale = 0.98f)
            .testTag("coursepage.section.${section.classId}"),
        shape = AppTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = if (selected) accent.subtle else AppTheme.colors.card),
    ) {
        Row(Modifier.padding(horizontal = Space.lg, vertical = Space.md), verticalAlignment = Alignment.CenterVertically) {
            // Decorative initials, as in ClassHeader: the name beside it is read.
            Box(
                Modifier.size(42.dp).clearAndSetSemantics {}.background(
                    if (mine) AppTheme.tones.accent else scheme.secondaryContainer,
                    if (mine) MaterialShapes.Cookie9Sided.toShape() else AppTheme.shapes.pill,
                ),
                Alignment.Center,
            ) {
                Text(
                    initials(section.faculty),
                    style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.W700),
                    color = if (mine) AppTheme.tones.onAccent else scheme.onSecondaryContainer,
                )
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        faculty.ifBlank { "Faculty not listed" },
                        Modifier.weight(1f, fill = false),
                        style = MaterialTheme.typography.titleSmall.copy(fontWeight = FontWeight.W700),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (mine) {
                        Spacer(Modifier.width(Space.sm))
                        ToneBadge("YOURS", tone = accent)
                    }
                }
                if (detail.isNotEmpty()) {
                    Spacer(Modifier.height(2.dp))
                    // Bounded like the faculty line above (and ClassHeader's
                    // slot/school): a drifted, paragraph-long slot/school
                    // wrapped without limit and made the row arbitrarily
                    // tall. The full detail stays in the TalkBack label.
                    Text(detail, style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 2, overflow = TextOverflow.Ellipsis)
                }
            }
            Icon(
                if (selected) Lucide.Check else Lucide.ChevronRight.autoMirrored(),
                null,
                Modifier.size(16.dp),
                tint = if (selected) accent.base else scheme.onSurfaceVariant,
            )
        }
    }
}
