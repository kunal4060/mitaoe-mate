package mitaoemate.features.coursepage

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.ChevronRight
import com.composables.icons.lucide.FlaskConical
import com.composables.icons.lucide.Lucide
import mitaoemate.core.CourseGroup
import mitaoemate.core.CoursePart
import mitaoemate.ui.AppTheme
import mitaoemate.ui.SectionCard
import mitaoemate.ui.Space
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.tappable

private val MINOR_WORDS = setOf("and", "of", "the", "to", "in", "for")

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CourseCard(group: CourseGroup, onOpen: (CoursePart) -> Unit, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    // Blank-coded groups are each their own course; hashing the blank code
    // gave every one the same mark and tone. The title tells them apart.
    val pick = group.code.ifBlank { group.title }.hashCode()
    val mark = listOf(MaterialShapes.Cookie7Sided, MaterialShapes.Clover4Leaf, MaterialShapes.Sunny, MaterialShapes.Cookie6Sided)[pick.mod(4)]
    val markTone = listOf(tones.accentTone, tones.lab, tones.success, tones.warning)[(pick / 4).mod(4)]
    val monogram = remember(group.title, group.code) {
        // \p{M} stays inside a word: a Devanagari vowel sign is a combining
        // mark, and splitting on it shredded the title into single consonants
        // ("डेटा" -> ड + ट) for a monogram of the wrong letters.
        group.title.split(Regex("[^\\p{L}\\p{M}\\p{N}]+")).filter { it.isNotEmpty() && it.lowercase() !in MINOR_WORDS }
            // firstGlyph again after uppercase: "ß" -> "SS" is two glyphs.
            .take(2).joinToString("") { it.firstGlyph().uppercase().firstGlyph() }
            .ifEmpty { Regex("\\p{L}").findAll(group.code).take(2).joinToString("") { it.value.uppercase().firstGlyph() }.ifEmpty { "•" } }
    }
    SectionCard(modifier.fillMaxWidth(), shape = AppTheme.shapes.extraLarge) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            // Decorative: the title next to it is what a screen reader reads.
            Box(Modifier.size(46.dp).background(markTone.subtle, mark.toShape()).clearAndSetSemantics {}, Alignment.Center) {
                Text(monogram, style = MaterialTheme.typography.labelLargeEmphasized, color = markTone.onSubtle, maxLines = 1)
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                if (group.code.isNotBlank()) {
                    Text(group.code, style = MaterialTheme.typography.labelMedium, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                Text(group.title.ifBlank { group.code.ifBlank { "Course" } }, style = MaterialTheme.typography.titleMediumEmphasized, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
        }
        if (group.parts.isNotEmpty()) Spacer(Modifier.height(Space.md))
        if (group.parts.isNotEmpty()) Row(Modifier.fillMaxWidth().clip(AppTheme.shapes.pill), horizontalArrangement = Arrangement.spacedBy(ListItemDefaults.SegmentedGap)) {
            group.parts.forEach { part ->
                val tone = if (part.lab) AppTheme.tones.lab else AppTheme.tones.accentTone
                Row(
                    Modifier.weight(1f)
                        .height(48.dp)
                        .background(tone.subtle, ListItemDefaults.segmentedShapes(1, 3).shape)
                        .tappable({ onOpen(part) }, part.label.ifBlank { part.title.ifBlank { part.code.ifBlank { "Open" } } }, Role.Button, haptic = true, pressedScale = 0.97f)
                        .testTag("coursepage.part.${part.id}")
                        .padding(horizontal = Space.sm),
                    horizontalArrangement = Arrangement.Center,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(if (part.lab) Lucide.FlaskConical else Lucide.BookOpen, null, Modifier.size(16.dp), tint = tone.onSubtle)
                    Spacer(Modifier.width(Space.sm))
                    Text(part.label.ifBlank { "Open" }, style = MaterialTheme.typography.labelLarge, color = tone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Spacer(Modifier.width(Space.xs))
                    Icon(Lucide.ChevronRight.autoMirrored(), null, Modifier.size(15.dp), tint = tone.onSubtle)
                }
            }
        }
    }
}
