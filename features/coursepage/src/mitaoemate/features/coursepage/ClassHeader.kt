package mitaoemate.features.coursepage

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowLeftRight
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.Lucide
import mitaoemate.core.CourseView
import mitaoemate.data.Settings
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonSize
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.Space
import mitaoemate.ui.ToneBadge
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ClassHeader(view: CourseView, today: Int, onSwitch: (() -> Unit)?, modifier: Modifier = Modifier) {
    val section = view.sections.firstOrNull { it.classId == view.selected } ?: return
    val scheme = MaterialTheme.colorScheme
    val tones = AppTheme.tones
    val insights = Settings.current.calculatedInsights
    val lectures = view.plan?.lectures.orEmpty()
    Column(
        modifier.fillMaxWidth().clip(AppTheme.shapes.extraLarge).background(tones.accentTone.subtle).heroCookie()
            .testTag("coursepage.header").padding(18.dp),
    ) {
        val codeLine = listOf(view.course.code, view.course.label).filter { it.isNotBlank() }.joinToString(" · ")
        if (codeLine.isNotBlank()) {
            Text(codeLine, style = MaterialTheme.typography.labelMedium, color = tones.accentTone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Text(view.course.title.ifBlank { view.course.code.ifBlank { "Course" } }, style = MaterialTheme.typography.headlineSmallEmphasized, color = scheme.onSurface)
        Spacer(Modifier.height(Space.md))
        Row(verticalAlignment = Alignment.CenterVertically) {
            // Decorative: the faculty name beside it is what a screen reader reads.
            Box(Modifier.size(42.dp).background(AppTheme.colors.card, AppTheme.shapes.pill).clearAndSetSemantics {}, Alignment.Center) {
                Text(initials(section.faculty), style = MaterialTheme.typography.titleSmall, color = scheme.onSurface)
            }
            Spacer(Modifier.width(Space.md))
            Column(Modifier.weight(1f)) {
                Text(section.faculty.ifBlank { "Faculty not listed" }, style = MaterialTheme.typography.titleSmall, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (section.school.isNotBlank()) {
                    Text(section.school, style = MaterialTheme.typography.bodyMedium, color = tones.accentTone.onSubtle, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        // No slot and insights off: skip the row entirely, or its spacer
        // leaves a blank band above the button/progress below.
        if (section.slot.isNotBlank() || insights) {
            Spacer(Modifier.height(Space.md))
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (section.slot.isNotBlank()) {
                    Row(
                        Modifier.weight(1f, fill = false).background(AppTheme.colors.card, AppTheme.shapes.pill).padding(horizontal = 10.dp, vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Icon(Lucide.Clock, null, Modifier.size(14.dp), tint = scheme.onSurfaceVariant)
                        Spacer(Modifier.width(6.dp))
                        Text("Slot ${section.slot}", style = MaterialTheme.typography.labelLarge, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                if (insights) {
                    if (section.slot.isNotBlank()) Spacer(Modifier.width(Space.sm))
                    if (section.mine) ToneBadge("YOUR SECTION", tone = tones.accentTone, solid = true) else ToneBadge("OTHER SECTION")
                }
            }
        }
        // Undated lectures count neither way: ERP gave no date, so they are not
        // evidence of coverage and must not cap the bar below full either.
        val dated = lectures.count { it.day != null }
        if (insights && dated > 0) {
            val covered = lectures.count { (it.day ?: Int.MAX_VALUE) < today }
            ProgressBar(covered.toFloat() / dated, tones.accent, Modifier.padding(top = Space.md))
            Text(
                "$covered of $dated lectures covered",
                Modifier.padding(top = 6.dp),
                style = MaterialTheme.typography.labelMedium.nums(),
                color = tones.accentTone.onSubtle,
            )
        }
        onSwitch?.let {
            Button(it, Modifier.padding(top = Space.md).testTag("coursepage.sections.open"), ButtonVariant.Outline, ButtonSize.Sm, prefix = Lucide.ArrowLeftRight) {
                Text("See all ${view.sections.size} sections")
            }
        }
    }
}

internal fun initials(name: String): String {
    // Tab/newline/NBSP separate name words too (an ERP cell can carry any of
    // them); splitting on ' ' alone made "Meera\u00A0Nair" one word, one initial.
    val words = name.split(' ', '.', '\t', '\n', '\r', '\u00A0').map { it.trimWordEdges() }
        .filter { it.isNotBlank() && it.lowercase() !in TITLES }
    // firstGlyph again after uppercase: "ß".uppercase() is "SS", two glyphs
    // for one initial, overflowing the avatar beside the name.
    return listOfNotNull(words.firstOrNull(), words.drop(1).lastOrNull()).joinToString("") { it.firstGlyph().uppercase().firstGlyph() }.ifEmpty { "•" }
}

/**
 * [trim] of the non-alphanumeric edges ("(Meera)" -> "Meera"), code-point aware:
 * `trim { !it.isLetterOrDigit() }` strips a supplementary-plane letter whole, as
 * neither surrogate half is a letter on its own — Deseret "𐐨bc" lost both halves
 * and its initial fell through to "B". A well-formed surrogate pair at an edge is
 * kept; a lone surrogate is still trimmed as the broken glyph it is.
 */
private fun String.trimWordEdges(): String {
    var start = 0
    var end = length
    while (start < end) {
        if (this[start].isHighSurrogate() && start + 1 < end && this[start + 1].isLowSurrogate()) break
        if (this[start].isLetterOrDigit()) break
        start++
    }
    while (end > start) {
        if (this[end - 1].isLowSurrogate() && end - 2 >= start && this[end - 2].isHighSurrogate()) break
        if (this[end - 1].isLetterOrDigit()) break
        end--
    }
    return substring(start, end)
}

private val TITLES = setOf("dr", "prof", "mr", "mrs", "ms")

/** First code point as a string: take(1) would halve a surrogate pair (e.g. Deseret). */
internal fun String.firstGlyph(): String =
    if (length >= 2 && this[0].isHighSurrogate() && this[1].isLowSurrogate()) substring(0, 2) else take(1)
