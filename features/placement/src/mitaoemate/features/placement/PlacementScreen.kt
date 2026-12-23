package mitaoemate.features.placement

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
import com.composables.icons.lucide.Award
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
 * Placement drives, read-only: the bridge record rendered as printed
 * ([PlacementsRecord]) — company, date, salary, eligibility and
 * degree & branch exactly as ERP printed them, in the bridge's order
 * (by date, undated last). Salary is verbatim text, never parsed,
 * sorted or reformatted as a number, and a field ERP did not print
 * is simply not shown. Deliberately no apply button and no apply
 * link: applying happens in ERP, outside the app. [data] comes from
 * PlacementPage: the bridge record for a real account, the labelled
 * demo bundle only on the explicit demo account.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PlacementScreen(data: PlacementsRecord, isDemo: Boolean) {
    val tones = AppTheme.tones
    Column(Modifier.fillMaxSize()) {
        // First, above the list, not its first item: the label must
        // stay visible however far the fictional drives are scrolled
        // (docs/SCREENS-DATA-AUDIT.md L5/L6, as Notices/Fees do).
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
            )
        }
        if (data.drives.isEmpty()) {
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
                    Lucide.Award,
                    "No placement drives yet",
                    Modifier.testTag("placement.empty"),
                    message = if (isDemo) {
                        "This is the demo account — fictional placement drives would appear here."
                    } else {
                        "Placement drives from ERP will appear here once they are scheduled."
                    },
                )
                UpdatedFooter()
            }
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("placement.list"),
            contentPadding = PaddingValues(
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
            ),
        ) {
            item("placement.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem()
                        .padding(horizontal = Space.lg, vertical = Space.sm)
                        .testTag("placement.hero"),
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
                            Icon(Lucide.Award, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                "Placement drives",
                                style = MaterialTheme.typography.titleMediumEmphasized,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                placementHeroSupporting(data.drives.size, isDemo),
                                style = MaterialTheme.typography.bodyMedium,
                                color = tones.accentTone.onSubtle,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        // Capped like AdmitCard's chip: an unbounded chip
                        // measured first in the row could squeeze the
                        // title column to nothing.
                        StatusChip(
                            "Read-only",
                            tones.accentTone,
                            Modifier.widthIn(max = 160.dp),
                        )
                    }
                }
            }
            item("placement.drives") {
                ListGroup(
                    "Scheduled drives",
                    modifier = Modifier.animateItem(),
                    footer = if (isDemo) {
                        "Fictional demo drives — not printed in ERP."
                    } else {
                        "Company, date, salary, eligibility and degree & branch as printed " +
                            "in ERP. Applying happens in ERP — this list is read-only."
                    },
                ) {
                    data.drives.forEachIndexed { index, drive ->
                        GroupItem(
                            drive.displayTitle(),
                            // Index included: one company can run several
                            // drives, and duplicate test tags make the
                            // rows indistinguishable.
                            "placement.drive.$index",
                            Lucide.Award,
                            supporting = drive.displaySupporting(),
                        )
                    }
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/** Hero subline: drive count as printed, never a status the page does not print. */
internal fun placementHeroSupporting(driveCount: Int, isDemo: Boolean): String {
    val drives = when (driveCount) {
        0 -> "No drives printed in ERP"
        1 -> "1 drive as printed in ERP"
        else -> "$driveCount drives as printed in ERP"
    }
    return if (isDemo) "$drives (demo)" else drives
}

/** Row headline: the company as printed, else stated — cleaned like every printed field. */
internal fun PlacementDriveRecord.displayTitle(): String =
    cleanPlacementField(company).ifEmpty { "Placement drive" }

/**
 * Row subline from whichever fields ERP printed, each under its
 * printed meaning: date, salary (verbatim text, never coerced to a
 * number), eligibility, degree & branch. Blank fields are dropped,
 * never rendered as empty claims.
 */
internal fun PlacementDriveRecord.displaySupporting(): String {
    val parts = buildList {
        cleanPlacementField(date.orEmpty()).takeIf { it.isNotEmpty() }
            ?.let { add("Date: $it") }
        cleanPlacementField(salary.orEmpty()).takeIf { it.isNotEmpty() }
            ?.let { add("Salary: $it") }
        cleanPlacementField(eligibility.orEmpty()).takeIf { it.isNotEmpty() }
            ?.let { add("Eligibility: $it") }
        cleanPlacementField(degreeBranch.orEmpty()).takeIf { it.isNotEmpty() }
            ?.let { add("Degree & Branch: $it") }
    }
    return parts.joinToString(" · ").ifBlank { "Details not printed in ERP" }
}

/**
 * One printed field on one line: whitespace collapsed, and
 * control/format characters neutralised as AdmitCardScreen does. An
 * ERP value carrying a newline, a U+2028 line separator or a bidi
 * format control could otherwise fake a second line of UI copy or
 * reorder the line into saying something else. The printed characters
 * themselves — a salary range included — are otherwise untouched.
 */
internal fun cleanPlacementField(value: String): String {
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
