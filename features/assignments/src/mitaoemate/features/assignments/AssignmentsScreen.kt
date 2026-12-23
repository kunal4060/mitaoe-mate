package mitaoemate.features.assignments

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
import com.composables.icons.lucide.ExternalLink
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ClipboardList
import mitaoemate.ui.AppTheme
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
 * Assignments (docs/SCREENS.md #23), the bridge record rendered
 * as printed ([AssignmentsRecord]): the dashboard Assignments
 * **count** and nothing else. Recon verified the count widget
 * only — no subject, due date or submission state is printed
 * behind it, and whether the count means pending or total is
 * unverified — so this screen shows no invented list and never
 * labels the count pending, due or total. [data] comes from
 * AssignmentsPage: the bridge record for a real account, the
 * labelled demo bundle only on the explicit demo account. "View
 * on ERP" stays disabled rather than faking a hand-off: opening
 * ERP from here is a host action that is not wired yet, and
 * Assignment Upload (the write surface, [AssignmentUploadFlow])
 * is never reached from this read screen.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun AssignmentsScreen(data: AssignmentsRecord, isDemo: Boolean) {
    val tones = AppTheme.tones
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
            Modifier.fillMaxSize().testTag("assignments.list"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            item("assignments.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm)
                        .testTag("assignments.hero"),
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
                            Icon(Lucide.ClipboardList, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                assignmentsHeadline(data.count),
                                style = MaterialTheme.typography.titleMediumEmphasized,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                            Text(
                                assignmentsSupporting(data.count, isDemo),
                                style = MaterialTheme.typography.bodyMedium,
                                color = tones.accentTone.onSubtle,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        // Capped like the admit-card hero chip: an
                        // unbounded chip measured first in the row could
                        // squeeze the title column to nothing.
                        StatusChip(
                            if (data.count == null) "Count unknown" else "As printed in ERP",
                            if (data.count == null) tones.warning else tones.success,
                            Modifier.widthIn(max = 160.dp),
                        )
                    }
                }
            }
            item("assignments.detail") {
                ListGroup(
                    "Assignments",
                    modifier = Modifier.animateItem(),
                    footer = assignmentsNote(isDemo),
                ) {
                    GroupItem(
                        "View on ERP",
                        "assignments.view_erp",
                        Lucide.ExternalLink,
                        supporting = if (isDemo) {
                            "Not available on the demo account"
                        } else {
                            "Opening ERP from here isn't wired yet — check the ERP dashboard for now"
                        },
                        enabled = false,
                    )
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/**
 * Hero headline: the printed count, or stated unknown. Never
 * "pending"/"due"/"total" — the dashboard label is just
 * `Assignments` and the count's meaning is unverified, so the
 * headline carries the number under that same plain label. A
 * printed 0 is data ("0 assignments"), not an empty state.
 */
internal fun assignmentsHeadline(count: UInt?): String = when (count) {
    null -> "Assignments"
    1u -> "1 assignment"
    else -> "$count assignments"
}

/** Hero subline: where the count came from; unknown is never zeroed. */
internal fun assignmentsSupporting(count: UInt?, isDemo: Boolean): String = when {
    isDemo -> "Fictional demo count — not printed in ERP"
    count == null -> "ERP dashboard didn't print a count we can read"
    else -> "Count as printed on your ERP dashboard"
}

/**
 * The honest note under the count: ERP prints no list behind the
 * widget that the app has verified, so none is invented here.
 */
internal fun assignmentsNote(isDemo: Boolean): String = if (isDemo) {
    "Demo count only — ERP prints an assignments count on its dashboard, " +
        "and the list behind it isn't verified yet."
} else {
    "ERP prints this count on its dashboard. The list behind it — subjects, " +
        "due dates, submission state — isn't verified yet, so it isn't shown here."
}
