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
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Hash
import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalUser
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.TrailingValue
import mitaoemate.ui.heroCookie
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Admit card (docs/SCREENS.md, "Admit card"): student hero, seat number and registration
 * status, Exam TT mini-timeline with Reg/Backlog chips. Mirrors printed fields only — no
 * venue or room unless ERP prints it. [data] is mock until ERP sync lands: the demo
 * card is gated to the demo account and labelled at the top when shown; PDF actions
 * stay disabled rather than faking a download.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AdmitCardScreen(data: AdmitCardData? = mockAdmitCard) {
    val tones = AppTheme.tones
    // Demo by identity as well as standing, any real identity winning, as
    // the shell's gate judges it: standing alone hid the demo card from
    // the demo account while its standing had not flipped yet (flashing
    // "only appears on the demo account" at it), and a stale Demo standing
    // must never show the fictional card to a real identity.
    val identities = listOf(AppStore.view.account.username.orEmpty(), LocalUser.current.orEmpty())
        .filter { it.isNotBlank() }
    val demoAccount = identities.none { !it.equals(DEMO_USERNAME, ignoreCase = true) } &&
        (AppStore.view.account.demo ||
            identities.any { it.equals(DEMO_USERNAME, ignoreCase = true) })
    val visible = data.visibleAdmitCard(demoAccount)
    if (visible == null) {
        val gatedDemo = data?.isDemo == true
        // Scrollable with the list's bottom padding: at large font scales the
        // empty state is taller than the space above the floating nav bar,
        // and a plain Column clipped its message with no way to reach it.
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState())
                .padding(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            EmptyView(
                Lucide.IdCard,
                if (gatedDemo) "Admit card isn't synced yet" else "No admit card yet",
                Modifier.testTag("admit-card.empty"),
                message = if (gatedDemo) {
                    "ERP sync isn't wired yet, so there is no real admit card to show. " +
                        "The demo admit card only appears on the demo account."
                } else {
                    "Your admit card from ERP will appear here once it is issued."
                },
            )
        }
        return
    }
    // Every ERP-printed field goes through cleanAdmitField, not just the
    // hero's semester/programme/identifier: the display* helpers only
    // collapse ASCII whitespace, so a name/status/seat/course carrying a
    // U+2028 line separator or a bidi format control could still fake a
    // second line of UI copy or reorder its line. A field that is nothing
    // but such characters cleans to blank and states its absence instead.
    val statusText = cleanAdmitField(visible.displayStatus()).ifBlank { "Status not printed" }
    // Judged on the cleaned value: a seat of nothing but control/format
    // characters is no seat, and its supporting line must not claim one.
    val seatText = cleanAdmitField(visible.displaySeat())
    val statusTone = when (registrationTone(visible.registrationStatus)) {
        RegistrationTone.Success -> tones.success
        RegistrationTone.Warning -> tones.warning
        RegistrationTone.Danger -> tones.danger
        RegistrationTone.Neutral -> neutralTone
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("admit-card.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        if (visible.isDemo) item("demo_label") {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
        }
        item("admit-card.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("admit-card.hero"),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = tones.accentTone.subtle,
                role = SurfaceRole.Card,
            ) {
                Row(
                    Modifier.fillMaxWidth().heroCookie(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(54.dp)) {
                        Icon(Lucide.IdCard, null, Modifier.size(24.dp), tint = tones.onAccent)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            cleanAdmitField(visible.displayName()).ifBlank { "Name not printed in ERP" },
                            style = MaterialTheme.typography.titleLargeEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                        listOf(cleanAdmitField(visible.semester), cleanAdmitField(visible.programme))
                            .filter { it.isNotEmpty() }.joinToString(" · ")
                            .takeIf { it.isNotEmpty() }?.let { line ->
                                Text(
                                    line,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = tones.accentTone.onSubtle,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        val identifier = cleanAdmitField(visible.identifier)
                        if (identifier.isNotEmpty()) {
                            Text(
                                // The identifier's label (PRN vs roll number) is
                                // unverified, so only the demo card names it;
                                // a real card prints the value bare rather
                                // than mislabelling it "Student ID".
                                if (visible.isDemo) {
                                    "Student ID $identifier"
                                } else {
                                    identifier
                                },
                                style = MaterialTheme.typography.bodyMedium.nums(),
                                color = tones.accentTone.onSubtle,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                    // Capped like TrailingValue: the status is free ERP text,
                    // and an unbounded chip measured first in the row could
                    // squeeze the name column to nothing.
                    StatusChip(statusText, statusTone, Modifier.widthIn(max = 160.dp))
                }
            }
        }
        item("admit-card.facts") {
            ListGroup(
                "Exam details",
                footer = if (visible.isDemo) {
                    "Fictional demo seat number and status — not printed in ERP."
                } else {
                    "Seat number, status and identifier as printed in ERP."
                },
            ) {
                GroupItem(
                    "Seat number",
                    "admit-card.seat",
                    Lucide.Hash,
                    supporting = when {
                        seatText.isBlank() -> "No seat number printed in ERP yet"
                        // No papers below to share the seat with yet.
                        visible.papers.isEmpty() -> "Seat number as printed in ERP"
                        else -> "Same seat for every paper below"
                    },
                    trailing = { TrailingValue(seatText.ifBlank { "Not printed" }) },
                )
                GroupItem(
                    "Exam registration",
                    "admit-card.registration",
                    Lucide.GraduationCap,
                    supporting = listOf(cleanAdmitField(visible.semester), cleanAdmitField(visible.academicYear))
                        .filter { it.isNotEmpty() }.joinToString(" · ")
                        .ifBlank { "Semester not printed in ERP" },
                    tone = statusTone,
                    trailing = { StatusChip(statusText, statusTone, Modifier.widthIn(max = 160.dp)) },
                )
            }
        }
        item("admit-card.papers") {
            ListGroup("Papers") {
                val papers = visible.papers.sortedAdmitPapers()
                if (papers.isEmpty()) {
                    GroupItem(
                        "No papers printed yet",
                        "admit-card.papers.empty",
                        supporting = "Papers appear here once ERP prints the exam timetable",
                    )
                }
                papers.forEachIndexed { index, paper ->
                    GroupItem(
                        cleanAdmitField(paper.displayCourse()).ifBlank { "Paper" },
                        // Index included: the same course code can sit on
                        // two dates (regular + backlog), and duplicate
                        // test tags make the rows indistinguishable.
                        "admit-card.paper.${cleanAdmitField(paper.code)}.$index",
                        supporting = cleanAdmitField(paper.displaySupporting())
                            .ifBlank { "Date not printed in ERP" },
                        trailing = {
                            StatusChip(
                                if (paper.backlog) "Backlog" else "Regular",
                                if (paper.backlog) tones.warning else tones.accentTone,
                            )
                        },
                    )
                }
            }
        }
        item("admit-card.actions") {
            ListGroup(
                null,
                footer = "Carry the ERP-issued admit card to the exam hall.",
            ) {
                GroupItem(
                    "Open PDF",
                    "admit-card.open_pdf",
                    Lucide.FileText,
                    supporting = if (visible.isDemo) {
                        "Available once ERP sync lands"
                    } else {
                        "PDF download isn't wired yet — use the ERP-issued card"
                    },
                    enabled = false,
                )
                GroupItem(
                    "Save to Docs",
                    "admit-card.save_docs",
                    Lucide.Download,
                    supporting = if (visible.isDemo) {
                        // Future tense like Open PDF above: this row is
                        // disabled and saving is not wired, so it must not
                        // describe a working offline copy in the present.
                        "Available once ERP sync lands"
                    } else {
                        "Saving to Docs isn't wired yet"
                    },
                    enabled = false,
                )
            }
        }
    }
}

// The demo account's username, as AccountScreen and the shell's demo gate name it.
private const val DEMO_USERNAME = "DEMO2026"

/**
 * One printed field on one line: whitespace collapsed like the display*
 * helpers in MockAdmitCard.kt, and control/format characters neutralised
 * as AccountScreen does for the username. These fields were trim()-only,
 * so an ERP value carrying a newline, a U+2028 line separator or a bidi
 * format control could fake a second line of UI copy or reorder the line
 * into saying something else.
 */
private fun cleanAdmitField(value: String): String {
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
