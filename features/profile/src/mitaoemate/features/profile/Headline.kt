package mitaoemate.features.profile

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.*
import mitaoemate.ui.Tone

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun Headline(tone: Tone, title: String, lines: List<String>, icon: ImageVector? = null, initials: String = "", size: Dp = 42.dp, shape: Shape = CircleShape) {
    Row(horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) IconCircle(icon, tone, size, shape)
        else Box(Modifier.size(size).background(tone.subtle, shape), Alignment.Center) {
            Text(capInitials(initials).ifBlank { firstLetter(title) }, style = MaterialTheme.typography.titleSmallEmphasized, color = tone.onSubtle)
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleMediumEmphasized, color = MaterialTheme.colorScheme.onSurface)
            lines.filter { it.isNotBlank() }.forEach { Text(it, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
        }
    }
}

/** At most two code points of [initials]: an uncapped parser value overflowed the circle. */
internal fun capInitials(initials: String): String {
    val trimmed = initials.trim()
    var end = 0
    var points = 0
    while (end < trimmed.length && points < 2) {
        end += if (trimmed[end].isHighSurrogate() && end + 1 < trimmed.length &&
            trimmed[end + 1].isLowSurrogate()) 2 else 1
        points++
    }
    return trimmed.substring(0, end)
}

/** [title]'s first code point, uppercased; a lone surrogate half rendered as a broken glyph. */
private fun firstLetter(title: String): String {
    val trimmed = title.trim()
    if (trimmed.isEmpty()) return "?"
    val end = if (trimmed[0].isHighSurrogate() && trimmed.length > 1 &&
        trimmed[1].isLowSurrogate()) 2 else 1
    return trimmed.substring(0, end).uppercase()
}
