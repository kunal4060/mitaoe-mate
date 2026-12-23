package mitaoemate.features.grievance

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Flag
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.neutralTone

/**
 * Grievance history, read-only: the bridge record rendered as
 * printed ([GrievanceRecord]) — every history row's columns
 * verbatim under their printed headers, with the status shown
 * exactly as ERP printed it and never classified into a tone or
 * bucket this app invents (the chip is neutral for every status).
 * There is deliberately no filing button or form: submitting a
 * grievance is a write action with no path here. An empty history
 * is legitimate (nothing filed), not an error. [data] comes from
 * GrievancePage: the bridge record for a real account, the
 * labelled demo bundle only on the explicit demo account.
 */
@Composable
internal fun GrievanceScreen(data: GrievanceRecord, isDemo: Boolean) {
    if (data.history.isEmpty()) {
        Column(Modifier.fillMaxSize()) {
            if (isDemo) {
                DemoDataLabel(
                    Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
                )
            }
            // Scrollable with the list's bottom padding: at large font
            // scales the empty state is taller than the space above
            // the floating nav bar, and a plain Column clipped its
            // message with no way to reach it.
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                    .padding(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                EmptyView(
                    Lucide.Flag,
                    "No grievances filed",
                    Modifier.testTag("grievance.empty"),
                    message = if (isDemo) {
                        "This is the demo account — fictional grievances would appear here."
                    } else {
                        "Grievances you file in ERP will appear here with their status."
                    },
                )
            }
        }
        return
    }
    Column(Modifier.fillMaxSize()) {
        // First, above the list, not its first item: the label must
        // stay visible however far the fictional data is scrolled
        // (as Placement/Dashboard do).
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("grievance.list"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            item("grievance.history") {
                ListGroup(
                    "Grievance history",
                    footer = if (isDemo) {
                        "Fictional demo rows — not printed in ERP."
                    } else {
                        "History and status as printed in ERP."
                    },
                ) {
                    data.history.forEachIndexed { index, row ->
                        GroupItem(
                            row.displayTitle(),
                            // Index included: two rows can print the
                            // same columns, and duplicate test tags
                            // make the rows indistinguishable.
                            "grievance.row.$index",
                            Lucide.Flag,
                            supporting = row.displaySupporting(),
                            trailing = row.status?.takeIf { it.isNotBlank() }?.let { status ->
                                {
                                    // Verbatim status, neutral tone: the
                                    // printed words are never classified
                                    // as good/bad by an invented rule.
                                    // Capped so a long status cannot
                                    // squeeze the title column to nothing.
                                    StatusChip(
                                        cleanGrievanceField(status),
                                        neutralTone,
                                        Modifier.widthIn(max = 160.dp),
                                    )
                                }
                            },
                        )
                    }
                }
            }
        }
    }
}

/** Row headline: the first printed column as "label: value", else stated. */
internal fun GrievanceRowRecord.displayTitle(): String =
    fields.firstNotNullOfOrNull { field -> field.displayPair() } ?: "Grievance"

/**
 * Row subline: every remaining printed column as "label: value",
 * in printed order. Blank label/value pairs are dropped, never
 * rendered as empty claims; nothing is added that ERP did not print.
 */
internal fun GrievanceRowRecord.displaySupporting(): String? {
    val pairs = fields.mapNotNull { it.displayPair() }
    return pairs.drop(1).joinToString(" · ").ifBlank { null }
}

/** One printed column on one line, or null when either side is blank. */
private fun GrievanceField.displayPair(): String? {
    val cleanLabel = cleanGrievanceField(label)
    val cleanValue = cleanGrievanceField(value)
    return if (cleanLabel.isNotEmpty() && cleanValue.isNotEmpty()) {
        "$cleanLabel: $cleanValue"
    } else {
        null
    }
}

/**
 * One printed field on one line: whitespace collapsed, and
 * control/format characters neutralised as AdmitCardScreen does.
 * An ERP value carrying a newline, a U+2028 line separator or a
 * bidi format control could otherwise fake a second line of UI
 * copy or reorder the line into saying something else. The words
 * themselves are unchanged — status stays verbatim.
 */
internal fun cleanGrievanceField(value: String): String {
    val out = StringBuilder(value.length)
    var i = 0
    while (i < value.length) {
        val ch = value[i]
        if (ch.isHighSurrogate() && i + 1 < value.length && value[i + 1].isLowSurrogate()) {
            // Supplementary-plane format characters (tag characters
            // U+E0001/U+E0020–U+E007F, shorthand/musical format controls,
            // variation selectors U+E0100–U+E01EF) are invisible and pass a
            // per-Char category check as two surrogates; drop the pair.
            val codePoint = 0x10000 + ((ch.code - 0xD800) shl 10) + (value[i + 1].code - 0xDC00)
            if (codePoint !in 0xE0001..0xE007F && codePoint !in 0x1BCA0..0x1BCA3 &&
                codePoint !in 0x1D173..0x1D17A && codePoint !in 0xE0100..0xE01EF
            ) {
                out.append(ch).append(value[i + 1])
            }
            i += 2
            continue
        }
        when {
            // An unpaired surrogate renders as a replacement glyph; drop it.
            ch.isHighSurrogate() || ch.isLowSurrogate() -> Unit
            ch.isISOControl() || ch.category in setOf(
                CharCategory.LINE_SEPARATOR,
                CharCategory.PARAGRAPH_SEPARATOR,
                CharCategory.SPACE_SEPARATOR,
            ) -> out.append(' ')
            ch.category == CharCategory.FORMAT -> Unit
            else -> out.append(ch)
        }
        i++
    }
    return out.toString().trim().replace(Regex("\\s+"), " ")
}
