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
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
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
 * [records] is mock until ERP sync lands: demo records are gated to the demo account
 * and labelled at the top when shown. The hero counts approved days in the semester
 * [odHeroSemester] resolves — the mock semester only alongside demo records, else
 * [currentSemester] as supplied by ERP sync — and is suppressed entirely in the
 * gated/unsynced state; the chip is the latest record by applied-on date.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun OdScreen(records: List<OdRecord> = mockOdRecords, currentSemester: String? = null) {
    val tones = AppTheme.tones
    val openDetail = LocalOpenDetail.current
    // Keyed by account: a status filter picked on one account must not
    // greet the next account as an unexplained empty list.
    var filter by rememberSaveable(AppStore.view.account.username) { mutableStateOf(ALL) }
    val demoAccount = AppStore.view.account.demo
    val visible = records.visibleOdRecords(demoAccount)
    val showingDemo = visible.any { it.isDemo }
    val gatedDemo = visible.isEmpty() && records.any { it.isDemo }
    val heroSemester = odHeroSemester(currentSemester, showingDemo, gatedDemo)
    val sorted = visible.sortedByLatestOd()
    val heroMetric = heroSemester?.let { visible.odHeroMetric(it) }
    val latest = heroSemester?.let { visible.latestOdRecord(it) }
    val options = listOf(ALL) + OdStatus.entries.map { it.label }
    // A restored filter that is no longer an option (app update, stale
    // saved state) falls back to All instead of an unexplained empty
    // list with no chip selected.
    val effectiveFilter = if (filter in options) filter else ALL
    val shown = if (effectiveFilter == ALL) {
        sorted
    } else {
        sorted.filter { it.status.label == effectiveFilter }
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("od.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        if (showingDemo) item("od.demo_label") {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
        }
        if (heroSemester != null) item("od.hero") {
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
                        // Days only when odHeroMetric can prove them from the
                        // printed spans; otherwise approved records, never
                        // invented days (docs/SCREENS.md #20).
                        val metric = heroMetric ?: OdHeroMetric(0, isDays = true)
                        Text(
                            when {
                                metric.isDays && metric.count == 1 -> "1 OD day this semester"
                                metric.isDays -> "${metric.count} OD days this semester"
                                metric.count == 1 -> "1 approved OD record this semester"
                                else -> "${metric.count} approved OD records this semester"
                            },
                            style = MaterialTheme.typography.titleLargeEmphasized.nums(),
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            (if (!metric.isDays) {
                                "Approved OD records in $heroSemester"
                            } else {
                                "Approved on-duty days in $heroSemester"
                            }) + if (showingDemo) "" else ", as recorded in ERP",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                        latest?.let {
                            Text(
                                "Latest: ${it.displayReason()} · applied ${it.appliedOn.trim()}",
                                style = MaterialTheme.typography.bodySmall,
                                color = tones.accentTone.onSubtle,
                            )
                        }
                    }
                    latest?.let { StatusChip(it.status.label, it.status.tone(), icon = it.status.icon()) }
                }
            }
        }
        item("od.filter") {
            ConnectedChoice(
                options,
                effectiveFilter,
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
                        when {
                            gatedDemo -> "OD records aren't synced yet"
                            // Demo account with no records at all: do
                            // not claim anything about ERP.
                            visible.isEmpty() && demoAccount -> "No demo OD records"
                            visible.isEmpty() -> "No OD records in ERP"
                            else -> "No ${effectiveFilter.lowercase()} OD records"
                        },
                        Modifier.testTag("od.empty"),
                        message = when {
                            gatedDemo ->
                                "ERP sync isn't wired yet, so there are no real OD records to show. " +
                                    "Demo records only appear on the demo account."
                            visible.isEmpty() && demoAccount ->
                                "This is the demo account — fictional OD records would appear here."
                            visible.isEmpty() -> "On-duty records from ERP will appear here."
                            else -> null
                        },
                    )
                }
            }
        } else {
            item("od.records") {
                ListGroup("Records") {
                    shown.forEach { record ->
                        GroupItem(
                            record.displayReason(),
                            "od.item.${record.id}",
                            Lucide.CalendarDays,
                            supporting = listOf(record.period, record.type.trim())
                                .filter { it.isNotEmpty() }.joinToString(" · "),
                            onClick = { openDetail.open(record.id, record.displayReason()) },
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
                footer = if (showingDemo) {
                    "Demo data — ERP sync isn't wired yet, so these records are fictional. " +
                        "OD days also show in the attendance date view."
                } else {
                    "OD days also show in the attendance date view."
                },
            ) {
                GroupItem(
                    "Apply for OD",
                    "od.apply",
                    Lucide.PenLine,
                    supporting = "Applying opens in a later version — records are read-only for now",
                    // Behind OD_APPLY_ENABLED (off): a write, v1.1 two-step.
                    enabled = OD_APPLY_ENABLED,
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
    val record = records.visibleOdRecords(AppStore.view.account.demo).firstOrNull { it.id == item }
    if (record == null) {
        val gatedDemo = records.isGatedDemoOdRecord(item)
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(
                Lucide.CalendarCheck,
                if (gatedDemo) "OD record isn't synced yet" else "OD record not found",
                Modifier.testTag("od.detail.empty"),
                message = if (gatedDemo) {
                    "ERP sync isn't wired yet. Demo records only appear on the demo account."
                } else {
                    null
                },
            )
        }
        return
    }
    LazyColumn(
        Modifier.fillMaxSize().testTag("od.detail"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        if (record.isDemo) item("od.detail.demo_label") {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.sm))
        }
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
                            record.displayReason(),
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
            ListGroup(
                "Details",
                footer = if (record.isDemo) {
                    "Fictional demo record — not printed in ERP."
                } else {
                    "Status and dates as printed in ERP."
                },
            ) {
                GroupItem("Type", "od.detail.type", supporting = record.type.trim().ifBlank { "Not printed in ERP" })
                GroupItem("From", "od.detail.from", supporting = record.from.trim().ifBlank { "Not printed in ERP" })
                GroupItem("To", "od.detail.to", supporting = record.to.trim().ifBlank { "Not printed in ERP" })
                GroupItem(
                    "Days",
                    "od.detail.days",
                    supporting = odDaysLabel(record.days),
                )
                GroupItem(
                    "Applied on",
                    "od.detail.applied",
                    supporting = record.appliedOn.trim().ifBlank { "Not printed in ERP" },
                )
                GroupItem(
                    "Semester",
                    "od.detail.semester",
                    supporting = record.semester.trim().ifBlank { "Not printed in ERP" },
                )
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
