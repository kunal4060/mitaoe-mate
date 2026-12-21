package mitaoemate.features.admitcard

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Download
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Hash
import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.Lucide
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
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
    val visible = data.visibleAdmitCard(AppStore.view.account.demo)
    if (visible == null) {
        val gatedDemo = data?.isDemo == true
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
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
                            visible.displayName(),
                            style = MaterialTheme.typography.titleLargeEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        listOf(visible.semester.trim(), visible.programme.trim())
                            .filter { it.isNotEmpty() }.joinToString(" · ")
                            .takeIf { it.isNotEmpty() }?.let { line ->
                                Text(
                                    line,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                        if (visible.identifier.isNotBlank()) {
                            Text(
                                // The identifier's label (PRN vs roll number) is
                                // unverified, so only the demo card names it;
                                // a real card prints the value bare rather
                                // than mislabelling it "Student ID".
                                if (visible.isDemo) {
                                    "Student ID ${visible.identifier.trim()}"
                                } else {
                                    visible.identifier.trim()
                                },
                                style = MaterialTheme.typography.bodyMedium.nums(),
                                color = tones.accentTone.onSubtle,
                            )
                        }
                    }
                    StatusChip(visible.displayStatus(), statusTone)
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
                        visible.seatNumber.isBlank() -> "No seat number printed in ERP yet"
                        // No papers below to share the seat with yet.
                        visible.papers.isEmpty() -> "Seat number as printed in ERP"
                        else -> "Same seat for every paper below"
                    },
                    trailing = { TrailingValue(visible.displaySeat()) },
                )
                GroupItem(
                    "Exam registration",
                    "admit-card.registration",
                    Lucide.GraduationCap,
                    supporting = listOf(visible.semester.trim(), visible.academicYear.trim())
                        .filter { it.isNotEmpty() }.joinToString(" · ")
                        .ifBlank { "Semester not printed in ERP" },
                    tone = statusTone,
                    trailing = { StatusChip(visible.displayStatus(), statusTone) },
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
                        paper.displayCourse(),
                        // Index included: the same course code can sit on
                        // two dates (regular + backlog), and duplicate
                        // test tags make the rows indistinguishable.
                        "admit-card.paper.${paper.code.trim()}.$index",
                        supporting = paper.displaySupporting(),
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
                        "Keeps the admit card PDF in Docs for offline use"
                    } else {
                        "Saving to Docs isn't wired yet"
                    },
                    enabled = false,
                )
            }
        }
    }
}
