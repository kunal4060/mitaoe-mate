package mitaoemate.features.grades

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import mitaoemate.ui.AppTheme

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun GradeBadge(grade: String, modifier: Modifier = Modifier, size: Dp = 44.dp) {
    val tone = gradeTone(grade)
    val letter = grade.trim().uppercase()
    val shape = if (letter == "S") MaterialShapes.Cookie9Sided.toShape() else AppTheme.shapes.tile
    Box(modifier.size(size).background(tone.subtle, shape), Alignment.Center) {
        // One line, never wrapped: a multi-character grade ("A+") in the
        // fixed-size badge must not break across lines or push the row taller.
        Text(letter.takeIf { it.isNotEmpty() && it != "-" } ?: "–", style = MaterialTheme.typography.titleMediumEmphasized, color = tone.onSubtle, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis)
    }
}
