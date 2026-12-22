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
import mitaoemate.core.Assessment
import mitaoemate.core.ScoreBand
import mitaoemate.ui.AppTheme
import mitaoemate.ui.ProgressBar
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.tone

/**
 * One ERP Internal Marks component: Assessment Type, Marks Obtained, Max
 * Marks. No weightage or weighted contribution exists in that data, so the
 * only derived number is this component's own obtained/max percentage.
 */
@Composable
internal fun AssessmentRow(assessment: Assessment, latest: Boolean, insights: Boolean = true, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val tone = when {
        insights -> assessment.displayBand.tone()
        assessment.band == ScoreBand.ABSENT -> AppTheme.tones.danger
        else -> neutralTone
    }
    val obtained = assessment.obtained
    val max = assessment.maxMarks
    val percent = assessment.obtainedPercent
    // A blank title is a blank row TalkBack can only call by its score.
    val title = assessment.title.ifBlank { "Assessment" }
    Column(
        // Merged: the content description already says title, score,
        // percent and remark, so the child texts/chips/progress must
        // not each become their own TalkBack stop repeating it.
        modifier.fillMaxWidth().padding(vertical = Space.md).semantics(mergeDescendants = true) {
            contentDescription = listOfNotNull(
                title,
                assessment.scoreLabel,
                if (insights) percent?.let { "${it.percentLabel()} of max marks" } else null,
                assessment.remark?.trim()?.takeIf { it.isNotEmpty() },
            ).joinToString(", ")
        },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (insights) {
                if (percent != null) {
                    Box(Modifier.widthIn(min = 48.dp).height(30.dp).background(tone.subtle, AppTheme.shapes.chip).padding(horizontal = 6.dp), Alignment.Center) {
                        Text(percent.percentLabel(), style = MaterialTheme.typography.labelMedium.nums(), color = tone.onSubtle, maxLines = 1)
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
            if (insights && latest) {
                Spacer(Modifier.width(Space.sm))
                StatusChip("Latest", AppTheme.tones.accentTone)
            }
            if (insights && assessment.reevaluation) {
                Spacer(Modifier.width(Space.sm))
                StatusChip("Re-evaluation", ScoreBand.NOT_POSTED.tone())
            }
            Spacer(Modifier.width(Space.sm))
            if (obtained != null) {
                Text(
                    buildAnnotatedString {
                        withStyle(SpanStyle(fontWeight = FontWeight.Bold)) { append(obtained.marks()) }
                        if (max != null) {
                            withStyle(SpanStyle(color = scheme.onSurfaceVariant)) { append(" / ${max.marks()}") }
                        }
                    },
                    style = MaterialTheme.typography.titleSmall.nums(),
                )
            } else {
                StatusChip(assessment.scoreLabel, tone)
            }
        }
        if (insights && percent != null) {
            Row(Modifier.padding(top = Space.sm), verticalAlignment = Alignment.CenterVertically) {
                ProgressBar((percent / 100).toFloat().coerceIn(0f, 1f), tone.base, Modifier.weight(1f), height = 4.dp)
                Spacer(Modifier.width(Space.md))
                Text(
                    "${obtained!!.marks()} of ${max!!.marks()}",
                    // A fixed width, so every row's bar ends at the same place.
                    Modifier.widthIn(min = 84.dp),
                    textAlign = TextAlign.End,
                    style = MaterialTheme.typography.labelMedium.nums(),
                    color = scheme.onSurfaceVariant,
                )
            }
        }
        assessment.remark?.trim()?.takeIf { it.isNotEmpty() }?.let { remark ->
            Text(
                remark,
                Modifier.padding(top = Space.xs),
                style = MaterialTheme.typography.labelMedium,
                color = scheme.onSurfaceVariant,
                // Capped visually (the merged TalkBack description above
                // keeps the whole remark): a paragraph-length ERP remark
                // must not stretch one assessment row down the screen.
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}
