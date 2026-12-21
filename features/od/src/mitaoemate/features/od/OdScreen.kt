package mitaoemate.features.od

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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.CircleCheck
import com.composables.icons.lucide.Hourglass
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PenLine
import com.composables.icons.lucide.TriangleAlert
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Chevron
import mitaoemate.ui.ConnectedChoice
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.LocalOpenDetail
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.Tone
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

@Composable
private fun OdStatus.tone(): Tone {
    val tones = AppTheme.tones
    return when (this) {
        OdStatus.Approved -> tones.success
        OdStatus.Pending -> tones.warning
        OdStatus.Rejected -> tones.danger
    }
}

private fun OdStatus.icon() = when (this) {
    OdStatus.Approved -> Lucide.CircleCheck
    OdStatus.Pending -> Lucide.Hourglass
    OdStatus.Rejected -> Lucide.TriangleAlert
}

private const val ALL = "All"

/**
 * OD records (docs/SCREENS.md #20): approved-days hero, status filter, connected record rows
 * with the status as ERP prints it, detail per record. Records only — applying is write-later.
 * [records] is mock until ERP sync lands.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun OdScreen(records: List<OdRecord> = mockOdRecords) {
    val tones = AppTheme.tones
    val openDetail = LocalOpenDetail.current
    var filter by rememberSaveable { mutableStateOf(ALL) }
    val approvedDays = records.filter { it.status == OdStatus.Approved }.sumOf { it.days }
    val latest = records.firstOrNull()
    val options = listOf(ALL) + OdStatus.entries.map { it.label }
    val shown = if (filter == ALL) records else records.filter { it.status.label == filter }
    LazyColumn(
        Modifier.fillMaxSize().testTag("od.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        item("od.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("od.hero"),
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
                        Icon(Lucide.CalendarCheck, null, Modifier.size(24.dp), tint = tones.onAccent)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            if (approvedDays == 1) "1 OD day this semester" else "$approvedDays OD days this semester",
                            style = MaterialTheme.typography.titleLargeEmphasized.nums(),
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "Approved on-duty days, as recorded in ERP",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                    }
                    latest?.let { StatusChip(it.status.label, it.status.tone(), icon = it.status.icon()) }
                }
            }
        }
        item("od.filter") {
            ConnectedChoice(
                options,
                filter,
                onSelect = { filter = it },
                tag = "od.filter",
                key = { it.lowercase() },
                label = { it },
                modifier = Modifier.padding(horizontal = 16.dp, vertical = Space.sm),
            )
        }
        if (shown.isEmpty()) {
            item("od.empty") {
                Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                    EmptyView(
                        Lucide.CalendarCheck,
                        if (records.isEmpty()) "No OD records in ERP" else "No ${filter.lowercase()} OD records",
                        Modifier.testTag("od.empty"),
                        message = if (records.isEmpty()) "On-duty records from ERP will appear here." else null,
                    )
                }
            }
        } else {
            item("od.records") {
                ListGroup("Records") {
                    shown.forEach { record ->
                        GroupItem(
                            record.reason,
                            "od.item.${record.id}",
                            Lucide.CalendarDays,
                            supporting = "${record.period} · ${record.type}",
                            onClick = { openDetail.open(record.id, record.reason) },
                            trailing = {
                                Row(
                                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                ) {
                                    StatusChip(record.status.label, record.status.tone(), icon = record.status.icon())
                                    Chevron()
                                }
                            },
                        )
                    }
                }
            }
        }
        item("od.apply") {
            ListGroup(
                null,
                footer = "Demo data — ERP sync isn't wired yet, so these records are fictional. " +
                    "OD days also show in the attendance date view.",
            ) {
                GroupItem(
                    "Apply for OD",
                    "od.apply",
                    Lucide.PenLine,
                    supporting = "Applying opens in a later version — records are read-only for now",
                    enabled = false,
                )
            }
        }
    }
}

/** One OD record, mirroring the printed fields. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun OdDetailScreen(item: String, records: List<OdRecord> = mockOdRecords) {
    val tones = AppTheme.tones
    val record = records.firstOrNull { it.id == item }
    if (record == null) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(Lucide.CalendarCheck, "OD record not found", Modifier.testTag("od.detail.empty"))
        }
        return
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("od.detail"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        item("od.detail.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = tones.accentTone.subtle,
                role = SurfaceRole.Card,
            ) {
                Row(
                    Modifier.fillMaxWidth().heroCookie(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ThemeBadge(BadgeRole.Hero, tones.accent, Modifier.size(44.dp)) {
                        Icon(Lucide.CalendarCheck, null, Modifier.size(20.dp), tint = tones.onAccent)
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            record.reason,
                            style = MaterialTheme.typography.titleMediumEmphasized,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            record.period,
                            style = MaterialTheme.typography.bodyMedium.nums(),
                            color = tones.accentTone.onSubtle,
                        )
                    }
                    StatusChip(record.status.label, record.status.tone(), icon = record.status.icon())
                }
            }
        }
        item("od.detail.fields") {
            ListGroup("Details", footer = "Status and dates as printed in ERP.") {
                GroupItem("Type", "od.detail.type", supporting = record.type)
                GroupItem("From", "od.detail.from", supporting = record.from)
                GroupItem("To", "od.detail.to", supporting = record.to)
                GroupItem(
                    "Days",
                    "od.detail.days",
                    supporting = if (record.days == 1) "1 day" else "${record.days} days",
                )
                GroupItem("Applied on", "od.detail.applied", supporting = record.appliedOn)
                GroupItem(
                    "Status",
                    "od.detail.status",
                    supporting = record.status.label,
                    trailing = { StatusChip(record.status.label, record.status.tone(), icon = record.status.icon()) },
                )
            }
        }
    }
}
