package mitaoemate.features.marks

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.*
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.*
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.RollingText
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.tone

/**
 * One ERP Internal Marks component: Assessment Type, Marks
 * Obtained, Max Marks. No weightage or weighted contribution
 * exists in that data, so the only derived number is this
 * component's own obtained/max percentage. An undeclared
 * component's obtained is null, never 0.
 */
@Composable
internal fun AssessmentRow(component: MarksComponentRecord, insights: Boolean = true, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tone = if (insights) component.displayBand.tone() else neutralTone
    val obtained = component.obtained
    val max = component.validMax
    val percent = component.percent
    // A blank type is a blank row TalkBack can only call by its score.
    val title = component.assessmentType.ifBlank { "Assessment" }
    Column(
        // Merged: the content description already says title, score
        // and percent, so the child texts/chips/progress must not
        // each become their own TalkBack stop repeating it.
        modifier.fillMaxWidth().padding(vertical = Space.md).semantics(mergeDescendants = true) {
            contentDescription = listOfNotNull(
                title,
                component.scoreLabel,
                if (insights) percent?.let { "${it.percentLabel()} of max marks" } else null,
            ).joinToString(", ")
        },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (insights) {
                if (percent != null) {
                    Box(Modifier.widthIn(min = 48.dp).height(30.dp).background(tone.subtle, AppTheme.shapes.chip).padding(horizontal = 6.dp), Alignment.Center) {
                        RollingText(percent.percentLabel(), style = MaterialTheme.typography.labelMedium.nums(), color = tone.onSubtle)
                    }
                } else {
                    Box(Modifier.size(10.dp).background(tone.base, AppTheme.shapes.bar))
                }
                Spacer(Modifier.width(Space.sm))
            }
            Text(
                title,
                Modifier.weight(1f),
                style = MaterialTheme.typography.titleSmall,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.width(Space.sm))
            if (component.isDeclared && obtained != null) {
                // Obtained rolls on a refresh, as the card total does;
                // the max is the fixed denominator beside it.
                Row(verticalAlignment = Alignment.CenterVertically) {
                    RollingText(
                        obtained.marks(),
                        style = MaterialTheme.typography.titleSmall.nums(fontWeight = FontWeight.Bold),
                    )
                    if (max != null) {
                        Text(
                            " / ${max.marks()}",
                            style = MaterialTheme.typography.titleSmall.nums(),
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                        )
                    }
                }
            } else {
                StatusChip(component.scoreLabel, tone)
            }
        }
        if (insights && percent != null && obtained != null && max != null) {
            Row(Modifier.padding(top = Space.sm), verticalAlignment = Alignment.CenterVertically) {
                ProgressBar((percent / 100).toFloat().coerceIn(0f, 1f), tone.base, Modifier.weight(1f), height = 4.dp)
                Spacer(Modifier.width(Space.md))
                Text(
                    "${obtained.marks()} of ${max.marks()}",
                    // A fixed width, so every row's bar ends at the same place.
                    Modifier.widthIn(min = 84.dp),
                    textAlign = TextAlign.End,
                    style = MaterialTheme.typography.labelMedium.nums(),
                    color = scheme.onSurfaceVariant,
                )
            }
        }
    }
}
