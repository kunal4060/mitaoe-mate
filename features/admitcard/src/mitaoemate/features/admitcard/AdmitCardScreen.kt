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
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Admit card (docs/SCREENS.md, "Admit card"): student hero, seat number and registration
 * status, Exam TT mini-timeline with Reg/Backlog chips. Mirrors printed fields only — no
 * venue or room unless ERP prints it. [data] is mock until ERP sync lands; PDF actions stay
 * disabled rather than faking a download.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun AdmitCardScreen(data: AdmitCardData? = mockAdmitCard) {
    val tones = AppTheme.tones
    if (data == null) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(
                Lucide.IdCard,
                "No admit card yet",
                Modifier.testTag("admit-card.empty"),
                message = "Your admit card from ERP will appear here once it is issued.",
            )
        }
        return
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("admit-card.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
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
                            data.studentName,
                            style = MaterialTheme.typography.titleLargeEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "${data.semester} · ${data.programme}",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                        Text(
                            "Student ID ${data.identifier}",
                            style = MaterialTheme.typography.bodyMedium.nums(),
                            color = tones.accentTone.onSubtle,
                        )
                    }
                    StatusChip(data.registrationStatus, tones.success)
                }
            }
        }
        item("admit-card.facts") {
            ListGroup(
                "Exam details",
                footer = "Seat number and status as printed in ERP. The identifier label follows ERP once synced.",
            ) {
                GroupItem(
                    "Seat number",
                    "admit-card.seat",
                    Lucide.Hash,
                    supporting = "Same seat for every paper below",
                    trailing = { TrailingValue(data.seatNumber) },
                )
                GroupItem(
                    "Exam registration",
                    "admit-card.registration",
                    Lucide.GraduationCap,
                    supporting = "${data.semester} · ${data.academicYear}",
                    tone = tones.success,
                    trailing = { StatusChip(data.registrationStatus, tones.success) },
                )
            }
        }
        item("admit-card.papers") {
            ListGroup("Papers") {
                data.papers.forEach { paper ->
                    GroupItem(
                        paper.course,
                        "admit-card.paper.${paper.code}",
                        supporting = "${paper.date} · ${paper.slot} · ${paper.code}",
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
                footer = "Demo data — ERP sync isn't wired yet, so this card is fictional. " +
                    "Carry the ERP-issued admit card to the exam hall.",
            ) {
                GroupItem(
                    "Open PDF",
                    "admit-card.open_pdf",
                    Lucide.FileText,
                    supporting = "Available once ERP sync lands",
                    enabled = false,
                )
                GroupItem(
                    "Save to Docs",
                    "admit-card.save_docs",
                    Lucide.Download,
                    supporting = "Keeps the admit card PDF in Docs for offline use",
                    enabled = false,
                )
            }
        }
    }
}
