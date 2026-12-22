package mitaoemate.features.wrapped

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarRange
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.RefreshCw
import com.composables.icons.lucide.Share
import mitaoemate.core.WrappedReport
import mitaoemate.ui.AppTheme

/**
 * A short chip label that never invents an abbreviation: MITAOE's
 * "Semester 5 (2026-27)" becomes "Sem 5 (2026-27)", a known season plus year
 * ("Winter 2026-27") keeps its established short form ("Win 26-27"), and any
 * other ERP label is shown verbatim rather than truncated mid-word.
 */
internal fun semesterChip(name: String): String {
    val trimmed = name.trim().replace(Regex("\\s+"), " ")
    Regex("(?i)^semester\\s+(\\S+)(\\s+.+)?$").matchEntire(trimmed)?.let {
        return "Sem ${it.groupValues[1]}${it.groupValues[2]}"
    }
    Regex("(?i)^(winter|summer|fall|spring|autumn)\\s+(\\d{4}(?:-\\d{2,4})?)$").matchEntire(trimmed)?.let {
        val short = when (it.groupValues[1].lowercase()) {
            "winter" -> "Win"
            "summer" -> "Sum"
            else -> it.groupValues[1].lowercase().replaceFirstChar { c -> c.uppercase() }
        }
        // Both years shorten: "Winter 2026-2027" is "Win 26-27", not
        // "Win 26-2027" (only the first year was being dropped).
        val years = it.groupValues[2].split("-").joinToString("-") { y -> if (y.length == 4) y.drop(2) else y }
        return "$short $years"
    }
    return trimmed
}

@OptIn(ExperimentalLayoutApi::class)
internal fun outroSlide(r: WrappedReport) = Slide("outro", null, fixed = false, outro = true, shareable = { false }) { c ->
    val o = c.outro ?: return@Slide
    val ink = LocalInks.current
    Flow {
        H(c.name?.takeIf { it.isNotBlank() }?.let { "That's a wrap,\n$it" } ?: "That's a wrap", fits(42f, 36f))
        FlowRow(Modifier.fillMaxWidth().padding(top = 12.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Chip(r.shownTitle(Privacy()).label())
            r.attendance?.takeIf { it.percent in 0..100 }?.let { Chip("${it.percent}% attendance") }
        }
        if (LocalFrame.current.height >= 600f) Deck(r, Modifier.fillMaxWidth().weight(1f).padding(vertical = 12.dp).heightIn(min = 96.dp))
        else Spacer(Modifier.weight(1f).heightIn(min = 12.dp))
        val tiles = listOfNotNull<@Composable (Modifier) -> Unit>(
            { m -> Hub(m.testTag("wrapped.outro.share"), Ink.Accent, Lucide.Share, "Share a card", o.share) { HubLine("Story, wallpaper or receipt") } },
            // Blank id/name entries would render an empty chip that picks "".
            o.semesters.filter { it.first.isNotBlank() && it.second.isNotBlank() }.distinctBy { it.first }.takeIf { it.isNotEmpty() }?.let { list ->
                { m ->
                    Hub(m, Ink.Warning, Lucide.CalendarRange, "Switch semester", null) {
                        FlowRow(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                            list.take(3).forEach { (id, name) ->
                                // 48dp touch target around the ~29dp chip visual.
                                Box(
                                    Modifier.minimumInteractiveComponentSize()
                                        .clickable(role = Role.Button, onClickLabel = "Switch to $name") { o.pick(id) }
                                        .testTag("wrapped.outro.semester"),
                                    contentAlignment = Alignment.Center,
                                ) {
                                    Text(
                                        semesterChip(name),
                                        Modifier.background(MaterialTheme.colorScheme.surface.copy(alpha = 0.45f), AppTheme.shapes.tile)
                                            .padding(horizontal = 10.dp, vertical = 8.dp),
                                        color = LocalInks.current.text, style = type(11f, 700, 0f, 1.2f), maxLines = 1, overflow = TextOverflow.Ellipsis,
                                    )
                                }
                            }
                        }
                    }
                }
            },
            { m -> Hub(m.testTag("wrapped.outro.save"), Ink.Lab, Lucide.Download, "Save to Docs", o.save) { HubLine("Keep your summary for later") } },
        )
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            tiles.chunked(2).forEach { pair ->
                Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    pair.forEach { tile -> tile(Modifier.weight(1f).fillMaxHeight()) }
                    if (pair.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
        Row(
            Modifier.fillMaxWidth().padding(top = 8.dp).height(48.dp).clickable(role = Role.Button, onClick = o.replay).testTag("wrapped.outro.replay"),
            horizontalArrangement = Arrangement.Center,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Lucide.RefreshCw, null, Modifier.size(18.dp), tint = ink.text)
            Text("Replay from the start", Modifier.padding(start = 8.dp), color = ink.text, style = type(15f, 700, -0.01f, 1.2f))
        }
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Hub(modifier: Modifier, tone: Ink, icon: ImageVector, title: String, onClick: (() -> Unit)?, content: @Composable ColumnScope.() -> Unit) {
    val t = inks(tone)
    val compact = LocalFrame.current.compact
    var m = modifier.heightIn(min = if (compact) 104.dp else 124.dp).background(t.bg, MaterialTheme.shapes.extraLarge)
    if (onClick != null) m = m.clickable(role = Role.Button, onClick = onClick).semantics { contentDescription = title }
    androidx.compose.runtime.CompositionLocalProvider(LocalInks provides t) {
        Column(m.padding(start = 14.dp, top = 12.dp, end = 14.dp, bottom = 14.dp)) {
            Box(Modifier.size(40.dp).background(t.shape, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                Icon(icon, null, Modifier.size(19.dp), tint = t.onShape)
            }
            Spacer(Modifier.weight(1f).heightIn(min = 8.dp))
            Text(title, color = t.shape, style = type(17f, 800, -0.03f, 1.1f), maxLines = 2)
            content()
        }
    }
}

@Composable
private fun HubLine(text: String) {
    Text(text, Modifier.padding(top = 3.dp), color = LocalInks.current.text.copy(alpha = 0.85f), style = type(12f, 600, -0.01f, 1.3f), maxLines = 3)
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Deck(r: WrappedReport, modifier: Modifier) {
    val cards = listOfNotNull(
        r.attendance?.takeIf { it.percent in 0..100 }?.let { Triple(Ink.Lab, -12f, "${it.percent}%") },
        // Past three digits the value clips inside the cookie: no card
        // rather than a truncated fact.
        r.streak?.takeIf { it.length in 1..999 }?.let { Triple(Ink.Warning, 9f, "${it.length}") },
        // Under half an hour rounds to "0h": no card rather than a zero fact.
        r.time?.takeIf { hoursRounded(it.minutes) in 1..9999 }?.let { Triple(Ink.Accent, 0f, "${hoursRounded(it.minutes)}h") },
    )
    if (cards.isEmpty()) {
        Spacer(modifier)
        return
    }
    val surface = MaterialTheme.colorScheme.surface
    BoxWithConstraints(modifier, Alignment.Center) {
        val k = minOf(maxWidth / 312.dp, maxHeight / 190.dp)
        Box(Modifier.size(312.dp * k, 190.dp * k)) {
            val xs = listOf(40, 172, 106)
            cards.forEachIndexed { i, (tone, turn, value) ->
                val t = inks(tone)
                Column(
                    Modifier.offset(xs[i].dp * k, 14.dp * k).size(92.dp * k, 160.dp * k).rotate(turn)
                        .background(surface, RoundedCornerShape(AppTheme.shapes.cornerRadius(18.dp * k))).padding(3.dp * k)
                        .background(t.bg, RoundedCornerShape(AppTheme.shapes.cornerRadius(16.dp * k))).padding(14.dp * k),
                ) {
                    Box(Modifier.size(64.dp * k).background(t.shape, MaterialShapes.Cookie9Sided.toShape()), Alignment.Center) {
                        Text(value, color = t.onShape, style = type(19f * k, 800, -0.05f, 1f), maxLines = 1)
                    }
                    Box(Modifier.padding(top = 18.dp * k).size(54.dp * k, 8.dp * k).background(t.text.copy(alpha = 0.8f), AppTheme.shapes.tight))
                    Box(Modifier.padding(top = 8.dp * k).size(38.dp * k, 6.dp * k).background(t.text.copy(alpha = 0.45f), AppTheme.shapes.bar))
                }
            }
        }
    }
}
