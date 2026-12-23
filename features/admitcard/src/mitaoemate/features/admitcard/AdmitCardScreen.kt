package mitaoemate.features.admitcard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.heroCookie
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Admit card (docs/SCREENS.md, "Admit card"), the bridge record
 * rendered as printed ([AdmitCardRecord]): the ADMIT CARD table rows
 * verbatim — Course / Exam Type, with Session, Registration Type and
 * Semester as the ERP printed them — and whether the ERP offers the
 * hall-ticket download. No student name, identifier or seat number
 * is shown: the real page prints none of them (personal columns are
 * dropped by the parser, there is no Seat No column), and none is
 * invented here. [data] comes from AdmitCardPage: the bridge record
 * for a real account, the labelled demo bundle only on the explicit
 * demo account. PDF actions stay disabled rather than faking a
 * download: the document is a host download through the ERP session
 * and that path is not wired yet.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AdmitCardScreen(data: AdmitCardRecord, isDemo: Boolean) {
    val tones = AppTheme.tones
    val rows = data.rows.distinctAdmitRows()
    if (rows.isEmpty() && !data.downloadAvailable) {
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
                    Lucide.IdCard,
                    "No admit card yet",
                    Modifier.testTag("admit-card.empty"),
                    message = if (isDemo) {
                        "This is the demo account — a fictional admit card would appear here."
                    } else {
                        "Your admit card from ERP will appear here once it is issued."
                    },
                )
                UpdatedFooter()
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
            Modifier.fillMaxSize().testTag("admit-card.list"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            item("admit-card.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm).testTag("admit-card.hero"),
                    padding = PaddingValues(horizontal = Space.lg, vertical = 14.dp),
                    color = tones.accentTone.subtle,
                    role = SurfaceRole.Card,
                ) {
                    Row(
                        Modifier.fillMaxWidth().heroCookie(),
                        horizontalArrangement = Arrangement.spacedBy(Space.md),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                            Icon(Lucide.IdCard, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                "Exam hall ticket",
                                style = MaterialTheme.typography.titleMediumEmphasized,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                admitHeroSupporting(rows.size, data.downloadAvailable, isDemo),
                                style = MaterialTheme.typography.bodyMedium,
                                color = tones.accentTone.onSubtle,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        // Capped like TrailingValue: an unbounded chip
                        // measured first in the row could squeeze the
                        // title column to nothing.
                        StatusChip(
                            if (data.downloadAvailable) "Download offered" else "Not issued yet",
                            if (data.downloadAvailable) tones.success else tones.warning,
                            Modifier.widthIn(max = 160.dp),
                        )
                    }
                }
            }
            item("admit-card.rows") {
                ListGroup(
                    "Admit card",
                    modifier = Modifier.animateItem(),
                    footer = if (isDemo) {
                        "Fictional demo rows — not printed in ERP."
                    } else {
                        "Course, exam type, session and semester as printed in ERP."
                    },
                ) {
                    if (rows.isEmpty()) {
                        GroupItem(
                            "No rows printed yet",
                            "admit-card.rows.empty",
                            Lucide.IdCard,
                            supporting = "ERP offers a hall-ticket download, but printed no rows",
                        )
                    }
                    rows.forEachIndexed { index, row ->
                        GroupItem(
                            row.displayTitle(),
                            // Index included: two rows can share a course
                            // (regular + backlog semesters), and duplicate
                            // test tags make the rows indistinguishable.
                            "admit-card.row.$index",
                            Lucide.IdCard,
                            supporting = row.displaySupporting(),
                        )
                    }
                }
            }
            item("admit-card.actions") {
                ListGroup(
                    null,
                    modifier = Modifier.animateItem(),
                    footer = "Carry the ERP-issued admit card to the exam hall.",
                ) {
                    GroupItem(
                        "Open PDF",
                        "admit-card.open_pdf",
                        Lucide.FileText,
                        supporting = admitDownloadNote(data.downloadAvailable, isDemo),
                        enabled = false,
                    )
                    GroupItem(
                        "Save to Docs",
                        "admit-card.save_docs",
                        Lucide.Download,
                        supporting = if (isDemo) {
                            // Like Open PDF above: this row is disabled
                            // and there is no real document behind the
                            // demo card to save.
                            "Demo only — no real document to save"
                        } else {
                            "Saving to Docs isn't wired yet"
                        },
                        enabled = false,
                    )
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/** Hero subline: row count and download state, never a seat or status the page does not print. */
internal fun admitHeroSupporting(rowCount: Int, downloadAvailable: Boolean, isDemo: Boolean): String {
    val rows = when (rowCount) {
        0 -> "No rows printed in ERP"
        1 -> "1 row as printed in ERP"
        else -> "$rowCount rows as printed in ERP"
    }
    val download = if (downloadAvailable) {
        "hall-ticket download offered by ERP"
    } else {
        "no download offered yet"
    }
    return if (isDemo) "$rows · $download (demo)" else "$rows · $download"
}

/**
 * Why Open PDF is disabled, in words that never claim a download the
 * ERP withholds or one the app cannot perform yet.
 */
internal fun admitDownloadNote(downloadAvailable: Boolean, isDemo: Boolean): String = when {
    isDemo -> "Demo only — no real hall ticket to open"
    downloadAvailable -> "ERP offers the download — opening it in the app isn't wired yet, use ERP for now"
    else -> "ERP hasn't offered a hall-ticket download yet"
}

/**
 * Duplicate sync rows collapsed, recognised after whitespace/case
 * normalisation of every printed field — a row repeated with padded
 * cells is the same hall ticket, not a second one. Printed order is
 * kept: the ERP table's own order (newest semester first as served)
 * is not second-guessed.
 */
internal fun List<AdmitCardRowRecord>.distinctAdmitRows(): List<AdmitCardRowRecord> =
    distinctBy { row ->
        fun normalized(value: String?) =
            value.orEmpty().trim().replace(Regex("\\s+"), " ").lowercase()
        listOf(
            normalized(row.courseCode),
            normalized(row.courseName),
            normalized(row.examName),
            normalized(row.seatNo),
        ) + row.extra.map { "${normalized(it.label)}=${normalized(it.value)}" }
    }

/** Row headline: course, else exam, else code, else stated — cleaned like every printed field. */
internal fun AdmitCardRowRecord.displayTitle(): String =
    listOf(courseName, examName, courseCode)
        .map { cleanAdmitField(it.orEmpty()) }
        .firstOrNull { it.isNotEmpty() }
        ?: "Admit card row"

/**
 * Row subline from whichever fields ERP printed: exam type (when it
 * is not already the headline), code, then the verbatim extra
 * columns. No seat number is ever shown: the real page has no Seat
 * No column, so a value on the record could only be stale or
 * invented, and a wrong seat is worse than none. Blank label/value
 * extras are dropped, never rendered as empty claims.
 */
internal fun AdmitCardRowRecord.displaySupporting(): String {
    val title = displayTitle()
    val parts = buildList {
        cleanAdmitField(examName.orEmpty()).takeIf { it.isNotEmpty() && it != title }?.let(::add)
        cleanAdmitField(courseCode.orEmpty()).takeIf { it.isNotEmpty() && it != title }
            ?.let { add(it) }
        extra.forEach { field ->
            val label = cleanAdmitField(field.label)
            val value = cleanAdmitField(field.value)
            if (label.isNotEmpty() && value.isNotEmpty()) add("$label: $value")
        }
    }
    return parts.joinToString(" · ").ifBlank { "Details not printed in ERP" }
}

/**
 * One printed field on one line: whitespace collapsed, and
 * control/format characters neutralised as AccountScreen does for
 * the username. An ERP value carrying a newline, a U+2028 line
 * separator or a bidi format control could otherwise fake a second
 * line of UI copy or reorder the line into saying something else.
 */
internal fun cleanAdmitField(value: String): String {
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
