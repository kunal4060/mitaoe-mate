package mitaoemate.ui

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import mitaoemate.ui.system.SurfaceRole

val neutralTone: Tone
    @Composable get() = AppTheme.colors.run { Tone(mutedForeground, secondary, mutedForeground) }

@Composable
fun ToneBadge(
    label: String,
    modifier: Modifier = Modifier,
    tone: Tone = neutralTone,
    icon: ImageVector? = null,
    solid: Boolean = false,
) {
    val fg = if (solid) AppTheme.colors.background else tone.onSubtle
    val design = AppTheme.design
    // No label and no icon is an empty padded pill, not a badge.
    if (label.isBlank() && icon == null) return
    design.surface.Container(
        role = SurfaceRole.Chip,
        modifier = modifier,
        shape = design.shapes.pill,
        fill = if (solid) tone.base else tone.subtle,
        borderColor = null,
        onClick = null,
        padding = PaddingValues(horizontal = 8.dp, vertical = 3.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            icon?.let {
                Icon(it, null, Modifier.size(11.dp), tint = fg)
                Spacer(Modifier.width(4.dp))
            }
            // Letter-spacing breaks joined/complex scripts — the Devanagari
            // shirorekha (see Type.kt's complexScript rule), Arabic joining, Indic
            // conjuncts, Thai marks; this badge bypasses the typography scale, so
            // it must drop the tracking itself for such labels, whatever the app
            // language is. U+0590..U+18AF spans Hebrew through Mongolian, i.e.
            // every joining/combining script block; Latin/Greek/Cyrillic keep it.
            val tracking = if (label.any { it in '\u0590'..'\u18AF' }) 0.sp else 0.4.sp
            Text(label, style = numStyle(10.5.sp, FontWeight.W700, fg, 1.3.em, tracking), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}
