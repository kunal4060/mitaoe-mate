package mitaoemate.features.feedback

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MessageCircle
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space

/**
 * Feedback history (read-only), the bridge record rendered as
 * printed ([FeedbackRecord]): every row's fields verbatim under
 * their own labels, status included exactly as ERP prints it —
 * never classified into a tone, bucket or rewording, because the
 * grid's columns and status vocabulary are unverified. There is no
 * submit button, form or any other write affordance on this screen;
 * submitting feedback stays with the write hub's separate seam.
 * [data] comes from FeedbackPage: the bridge record for a real
 * account, the labelled demo bundle only on the explicit demo
 * account, with the demo label first — above the list, so it stays
 * visible however far the fictional rows are scrolled.
 */
@Composable
internal fun FeedbackScreen(data: FeedbackRecord, isDemo: Boolean) {
    val rows = data.rows.filter { row -> row.fields.any { it.value.isNotBlank() } }
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
            )
        }
        if (rows.isEmpty()) {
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
                    Lucide.MessageCircle,
                    "No feedback history yet",
                    Modifier.testTag("feedback.empty"),
                    message = if (isDemo) {
                        "This is the demo account — fictional feedback rows would appear here."
                    } else {
                        "Feedback rows from ERP will appear here once ERP prints them."
                    },
                )
            }
        } else LazyColumn(
            Modifier.fillMaxSize().testTag("feedback.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("feedback.rows") {
                ListGroup(
                    "Feedback history",
                    footer = if (isDemo) {
                        "Fictional demo rows — not printed in ERP."
                    } else {
                        "Rows and status exactly as printed in ERP."
                    },
                ) {
                    rows.forEachIndexed { index, row ->
                        GroupItem(
                            row.displayTitle(),
                            // Index included: two rows can print the
                            // same fields, and duplicate test tags
                            // make the rows indistinguishable.
                            "feedback.row.$index",
                            Lucide.MessageCircle,
                            supporting = row.displaySupporting(),
                        )
                    }
                }
            }
        }
    }
}

/**
 * Row headline: the first printed field that is not the status, so
 * the row names what the feedback was about; a status-only row (or
 * one whose fields are all blank) is stated plainly instead of
 * headlining a status as if it were a subject.
 */
internal fun FeedbackRowRecord.displayTitle(): String =
    fields.firstOrNull { field ->
        !field.label.trim().equals("status", ignoreCase = true) &&
            cleanFeedbackField(field.value).isNotEmpty()
    }?.let { cleanFeedbackField(it.value) }
        ?: "Feedback"

/**
 * Row subline: every remaining printed field verbatim as
 * `label: value` — the status field included, in its printed place,
 * unclassified. When the bridge lifted a status that no printed
 * field carries, it is appended verbatim rather than dropped. Blank
 * label/value fields are dropped, never rendered as empty claims.
 */
internal fun FeedbackRowRecord.displaySupporting(): String? {
    val titleField = fields.firstOrNull { field ->
        !field.label.trim().equals("status", ignoreCase = true) &&
            cleanFeedbackField(field.value).isNotEmpty()
    }
    val parts = buildList {
        fields.forEach { field ->
            if (field === titleField) return@forEach
            val label = cleanFeedbackField(field.label)
            val value = cleanFeedbackField(field.value)
            if (label.isNotEmpty() && value.isNotEmpty()) add("$label: $value")
        }
        val lifted = status?.let(::cleanFeedbackField)?.takeIf { it.isNotEmpty() }
        val printed = fields.any { field ->
            field.label.trim().equals("status", ignoreCase = true) &&
                cleanFeedbackField(field.value).isNotEmpty()
        }
        if (lifted != null && !printed) add("Status: $lifted")
    }
    return parts.joinToString(" · ").takeIf { it.isNotEmpty() }
}

/**
 * One printed field on one line: whitespace collapsed, and
 * control/format characters neutralised as AdmitCardScreen does. An
 * ERP value carrying a newline, a U+2028 line separator or a bidi
 * format control could otherwise fake a second line of UI copy or
 * reorder the line into saying something else. The words themselves
 * are never reworded or classified.
 */
internal fun cleanFeedbackField(value: String): String {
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
