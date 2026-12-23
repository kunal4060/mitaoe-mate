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
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PenLine
import mitaoemate.data.AppStore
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
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.heroCookie
import mitaoemate.ui.neutralTone
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * The status chip: the ERP's printed status verbatim, always in the
 * neutral tone with the same icon. Status is unclassified (the
 * ERP's vocabulary is unverified), so the chip never colours or
 * icons a record as approved/pending/rejected on the app's guess.
 */
@Composable
private fun OdStatusChip(record: OdRecord) {
    StatusChip(record.displayStatus(), neutralTone, icon = Lucide.CalendarDays)
}

private const val ALL = "All"

/**
 * OD records (docs/SCREENS.md #20), the bridge record rendered as
 * printed ([OdRecordsRecord]): record-count hero, filter by exact
 * printed status, connected record rows with the status exactly as
 * ERP prints it, detail per record. Status is verbatim and
 * unclassified — the hero counts records only, never
 * approved/pending/rejected buckets, and the record carries no
 * typed day count or semester, so no approved-days or semester
 * claim is made either. [data] comes from OdPage: the bridge
 * record for a real account, the labelled demo bundle only on the
 * explicit demo account. Applying stays behind [OD_APPLY_ENABLED]
 * (off): the form is captured and the form screen is ready, but
 * real submit is not enabled.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun OdScreen(data: OdRecordsRecord, isDemo: Boolean) {
    val tones = AppTheme.tones
    val openDetail = LocalOpenDetail.current
    // Keyed by account: a status filter picked on one account must not
    // greet the next account as an unexplained empty list.
    var filter by rememberSaveable(AppStore.view.account.username) { mutableStateOf(ALL) }
    val visible = data.records.visibleOdRecords()
    val sorted = visible.sortedByLatestOd()
    val latest = visible.latestOdRecord()
    val options = visible.odFilterOptions()
    // A restored filter that is no longer an option (app update, stale
    // saved state) falls back to All instead of an unexplained empty
    // list with no chip selected.
    val effectiveFilter = if (filter in options) filter else ALL
    val shown = if (effectiveFilter == ALL) {
        sorted
    } else {
        sorted.odRecordsWithStatus(effectiveFilter)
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
            Modifier.fillMaxSize().testTag("od.list"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            if (visible.isNotEmpty()) item("od.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm).testTag("od.hero"),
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
                            Icon(Lucide.CalendarCheck, null, Modifier.size(20.dp), tint = tones.onAccent)
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                when (visible.size) {
                                    1 -> "1 OD record"
                                    else -> "${visible.size} OD records"
                                },
                                style = MaterialTheme.typography.titleMediumEmphasized.nums(),
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                if (isDemo) {
                                    "Demo data — fictional records"
                                } else {
                                    "As recorded in ERP · status exactly as printed"
                                },
                                style = MaterialTheme.typography.bodyMedium,
                                color = tones.accentTone.onSubtle,
                            )
                            latest?.let {
                                Text(
                                    "Latest: ${it.displayReason()} · ${it.period}",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                        }
                        latest?.let { OdStatusChip(it) }
                    }
                }
            }
            if (visible.isNotEmpty()) item("od.filter") {
                ConnectedChoice(
                    options,
                    effectiveFilter,
                    onSelect = { filter = it },
                    tag = "od.filter",
                    // Exact printed text is the key: statuses differing
                    // only in case are distinct chips, never merged.
                    key = { it },
                    label = { it },
                    modifier = Modifier.animateItem().padding(horizontal = Space.lg, vertical = Space.sm),
                )
            }
            if (shown.isEmpty()) {
                item("od.empty") {
                    Column(Modifier.fillMaxWidth().animateItem(), horizontalAlignment = Alignment.CenterHorizontally) {
                        EmptyView(
                            Lucide.CalendarCheck,
                            when {
                                visible.isEmpty() && isDemo -> "No demo OD records"
                                visible.isEmpty() -> "No OD records in ERP"
                                else -> "No OD records with this status"
                            },
                            Modifier.testTag("od.empty"),
                            message = when {
                                visible.isEmpty() && isDemo ->
                                    "This is the demo account — fictional OD records would appear here."
                                visible.isEmpty() -> "On-duty records from ERP will appear here."
                                else -> null
                            },
                        )
                    }
                }
            } else {
                item("od.records") {
                    ListGroup("Records", modifier = Modifier.animateItem()) {
                        shown.forEach { record ->
                            GroupItem(
                                record.displayReason(),
                                "od.item.${record.routeId}",
                                Lucide.CalendarDays,
                                supporting = record.period,
                                onClick = { openDetail.open(record.routeId, record.displayReason()) },
                                trailing = {
                                    Row(
                                        horizontalArrangement = Arrangement.spacedBy(Space.xs),
                                        verticalAlignment = Alignment.CenterVertically,
                                    ) {
                                        OdStatusChip(record)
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
                    modifier = Modifier.animateItem(),
                    footer = if (isDemo) {
                        "Demo data — these records are fictional. " +
                            "OD days also show in the attendance date view."
                    } else {
                        "OD days also show in the attendance date view."
                    },
                ) {
                    GroupItem(
                        "Apply for OD",
                        "od.apply",
                        Lucide.PenLine,
                        supporting = "The ERP form is captured — applying from the app " +
                            "isn't enabled yet, records are read-only for now",
                        // Behind OD_APPLY_ENABLED (off): real submit turns
                        // on only on Kunal's test order with the FFI gateway.
                        enabled = OD_APPLY_ENABLED,
                    )
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/** One OD record, mirroring the printed fields and verbatim extras. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun OdDetailScreen(record: OdRecord, isDemo: Boolean) {
    val tones = AppTheme.tones
    Column(Modifier.fillMaxSize()) {
        // First, above the list, not its first item: the label must
        // stay visible however far the fictional data is scrolled
        // (as Placement/Dashboard do).
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.sm),
            )
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("od.detail"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            item("od.detail.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm),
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
                        OdStatusChip(record)
                    }
                }
            }
            item("od.detail.fields") {
                ListGroup(
                    "Details",
                    modifier = Modifier.animateItem(),
                    footer = if (isDemo) {
                        "Fictional demo record — not printed in ERP."
                    } else {
                        "Status and dates as printed in ERP."
                    },
                ) {
                    GroupItem(
                        "From",
                        "od.detail.from",
                        Lucide.CalendarDays,
                        supporting = record.fromDate?.trim()?.ifBlank { null } ?: "Not printed in ERP",
                    )
                    GroupItem(
                        "To",
                        "od.detail.to",
                        Lucide.CalendarDays,
                        supporting = record.toDate?.trim()?.ifBlank { null } ?: "Not printed in ERP",
                    )
                    GroupItem(
                        "Status",
                        "od.detail.status",
                        supporting = record.displayStatus(),
                        trailing = { OdStatusChip(record) },
                    )
                    // Unmapped printed columns verbatim, under their own
                    // headers; blank label/value pairs are dropped, never
                    // rendered as empty claims.
                    record.extra.forEachIndexed { index, field ->
                        val label = field.label.trim().replace(Regex("\\s+"), " ")
                        val value = field.value.trim().replace(Regex("\\s+"), " ")
                        if (label.isNotEmpty() && value.isNotEmpty()) {
                            GroupItem(label, "od.detail.extra.$index", supporting = value)
                        }
                    }
                }
            }
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}
