package mitaoemate.features.exams

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Space
import mitaoemate.ui.nums

/**
 * One sitting as a standalone card, Vitap Mate's `ExamCard` "Full"
 * geometry exactly: full-width `shapes.large` card on
 * `colors.card`, [Space.lg] padding, title/supporting column
 * weighted against the end-aligned time column across a
 * [Space.md] gap, then the fact-tile grid ([Space.md] above,
 * `shapes.large` clip, 4dp gaps, two tiles per row).
 *
 * Content is printed fields only. The time column is the printed
 * slot label verbatim — split into start / "to end" only when the
 * label itself prints two times (see [examTimeParts]) — never
 * reformatted through the device clock and never derived from
 * minutes while a label exists. The fact tiles carry the printed
 * registration kind and semester; there is no venue, seat or
 * reporting tile because the record carries none (seats live on
 * the Admit Card page) and none is invented here. Vitap's
 * next/done states are not carried over: they read the clock,
 * not the printed record, so no card is highlighted, folded or
 * tappable.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun ExamCard(
    exam: ExamRecord,
    recordSemester: String?,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val name = examTitle(exam)
    Card(
        modifier.fillMaxWidth().semantics {
            contentDescription = listOfNotNull(
                name,
                exam.date.clean().takeIf { it.isNotEmpty() },
                examSlotText(exam),
                exam.registrationKind.clean().takeIf { it.isNotEmpty() },
            ).joinToString(", ")
        },
        shape = AppTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = AppTheme.colors.card),
    ) {
        Column(Modifier.padding(Space.lg)) {
            Row(verticalAlignment = Alignment.Top) {
                Column(Modifier.weight(1f)) {
                    Text(
                        name,
                        style = MaterialTheme.typography.titleMedium,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    examSupporting(exam)?.let { supporting ->
                        Spacer(Modifier.height(2.dp))
                        Text(
                            supporting,
                            style = MaterialTheme.typography.labelMedium,
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
                Spacer(Modifier.width(Space.md))
                Column(horizontalAlignment = Alignment.End) {
                    val time = examTimeParts(exam)
                    Text(
                        time?.first ?: "–",
                        style = MaterialTheme.typography.titleMediumEmphasized.nums(),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    time?.second?.let { end ->
                        Text(
                            "to $end",
                            style = MaterialTheme.typography.labelMedium.nums(),
                            color = scheme.onSurfaceVariant,
                            maxLines = 1,
                        )
                    }
                }
            }
            val facts = examFacts(exam, recordSemester)
            if (facts.isNotEmpty()) {
                Column(
                    Modifier.padding(top = Space.md).clip(AppTheme.shapes.large),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    facts.chunked(2).forEach { row ->
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                            row.forEach { fact -> Fact(fact, Modifier.weight(1f)) }
                            if (row.size == 1) Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

/** One fact tile: printed label over printed value, Vitap `Fact` geometry. */
@Composable
private fun Fact(fact: ExamFact, modifier: Modifier) {
    val scheme = MaterialTheme.colorScheme
    Column(
        modifier.background(fact.fill, AppTheme.shapes.tight)
            .padding(horizontal = Space.md, vertical = Space.sm),
    ) {
        Text(fact.label.uppercase(), style = MaterialTheme.typography.labelSmall, color = scheme.onSurfaceVariant)
        Spacer(Modifier.height(2.dp))
        Text(
            fact.value,
            style = MaterialTheme.typography.titleSmall.nums(),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** A printed fact for the tile grid; [fill] is resolved by [examFacts]. */
internal data class ExamFact(val label: String, val value: String, val fill: Color)

/**
 * The tiles a sitting earns from its printed fields: registration
 * kind and semester (the row's own, else the record's), each only
 * when printed non-blank. No venue/seat/reporting fact exists to
 * add. A backlog registration tile takes the warning subtle fill —
 * the one signal the old status chip carried — on the same tile
 * geometry; every other tile is `surfaceContainerHigh`, Vitap's
 * non-next tile fill.
 */
@Composable
internal fun examFacts(exam: ExamRecord, recordSemester: String?): List<ExamFact> {
    val tile = MaterialTheme.colorScheme.surfaceContainerHigh
    return examFactValues(exam, recordSemester).map { (label, value) ->
        ExamFact(
            label = label,
            value = value,
            fill = if (label == "Registration" && exam.isBacklog) {
                AppTheme.tones.warning.subtle
            } else {
                tile
            },
        )
    }
}

/** The printed (label, value) tiles, before fills; see [examFacts]. */
internal fun examFactValues(exam: ExamRecord, recordSemester: String?): List<Pair<String, String>> =
    buildList {
        exam.registrationKind.clean().takeIf { it.isNotEmpty() }
            ?.let { add("Registration" to it) }
        val semester = exam.semester?.clean()?.takeIf { it.isNotEmpty() }
            ?: recordSemester?.clean()?.takeIf { it.isNotEmpty() }
        semester?.let { add("Semester" to it) }
    }

private val PRINTED_TIME = Regex("""\d{1,2}:\d{2}(\s*[AaPp][Mm])?""")
private val SLOT_SEPARATOR = Regex("""\s*[-–—]\s*""")

/**
 * The time column's two lines from the printed slot only: a label
 * printing exactly two times (`10:00-13:00`, `10:00 AM - 01:00
 * PM`) splits into its own verbatim start and end; any other
 * label (`Slot 2`, a range with extra text) stays one verbatim
 * line rather than being guessed apart. A blank label falls back
 * to [examSlotText]'s derived minutes as one line; no label and
 * no usable minutes is null, rendered as Vitap's "–".
 */
internal fun examTimeParts(exam: ExamRecord): Pair<String, String?>? {
    val label = exam.slotLabel.clean()
    if (label.isEmpty()) return examSlotText(exam)?.let { it to null }
    val parts = label.split(SLOT_SEPARATOR)
    return if (parts.size == 2 && parts.all { PRINTED_TIME.matches(it) }) {
        parts[0] to parts[1]
    } else {
        label to null
    }
}
