package mitaoemate.features.fees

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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Ban
import com.composables.icons.lucide.BellRing
import com.composables.icons.lucide.CircleCheck
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Wallet
import mitaoemate.data.istDay
import mitaoemate.ui.AppTheme
import mitaoemate.ui.EmptyView
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ItemSwitch
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip
import mitaoemate.ui.Surface
import mitaoemate.ui.ThemeBadge
import mitaoemate.ui.TrailingValue
import mitaoemate.ui.UpdatedFooter
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Fees, read-only (docs/SCREENS.md #18): the bridge record rendered
 * as printed — Applied / Paid / Excess / Outstanding Amount per row,
 * grouped by printed year/semester, instalments with no invented
 * paid state. Receipt number/date render under the amounts when ERP
 * printed them; a cancelled row is visibly void (danger title and
 * badge, struck receipt line, excluded-from-totals note) and never
 * reads Paid or outstanding — the totals already exclude it.
 * Deliberately no pay button and no pay or portal link —
 * payment happens outside the app. [data] comes from FeesPage: the
 * bridge record over the page watch for a real account, the labelled
 * demo bundle only on the explicit demo account. The due-date
 * reminder row is an honest disabled state: no notification is
 * scheduled until local notifications are wired, so it
 * never claims a reminder will arrive.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FeesScreen(data: FeesData = demoFees) {
    val tones = AppTheme.tones
    val now by rememberNow()
    val today = istDay(now)
    // Empty only when ERP printed nothing at all: instalments without
    // fee rows are still fee details and must not hide behind it.
    if (data.rows.isEmpty() && data.instalments.isEmpty()) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            if (data.isDemo) {
                DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
            }
            EmptyView(
                Lucide.Wallet,
                "No fee details yet",
                Modifier.testTag("fees.empty"),
                message = "Fee details from ERP will appear here once they are posted.",
            )
        }
        return
    }
    // Bridge verdicts, rendered as resolved: cleared is per-row and
    // never netted, so an excess on one row cannot mask another
    // row's outstanding amount here either.
    val cleared = data.isCleared
    val nextDueDate = if (cleared) null else data.nextDueDate?.collapseWhitespace()?.takeIf { it.isNotEmpty() }
    val overdue = nextDueDate?.let { feeDueDay(it)?.let { due -> due < today } } == true
    Column(Modifier.fillMaxSize()) {
        // Above the list, not its first item: the label must stay
        // visible however far the fictional figures are scrolled
        // (docs/SCREENS-DATA-AUDIT.md L5).
        if (data.isDemo) {
            DemoDataLabel(Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs))
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("fees.list"),
            contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
        ) {
            if (data.rows.isNotEmpty()) item("fees.hero") {
                Surface(
                    modifier = Modifier.fillMaxWidth().animateItem().padding(horizontal = Space.lg, vertical = Space.sm)
                        .testTag("fees.hero"),
                    padding = PaddingValues(horizontal = Space.lg, vertical = 14.dp),
                    color = when {
                        cleared -> tones.success.subtle
                        overdue -> tones.danger.subtle
                        else -> tones.accentTone.subtle
                    },
                    role = SurfaceRole.Card,
                    // Hero radius (DESIGN-AUDIT §4.4): extraLarge 24dp,
                    // not Surface's default large (16dp) card shape.
                    shape = AppTheme.shapes.extraLarge,
                ) {
                    Row(
                        Modifier.fillMaxWidth().heroCookie(),
                        horizontalArrangement = Arrangement.spacedBy(Space.md),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        ThemeBadge(
                            BadgeRole.Hero,
                            if (cleared) tones.success.base else tones.accent,
                            Modifier.size(54.dp),
                        ) {
                            Icon(
                                if (cleared) Lucide.CircleCheck else Lucide.Wallet,
                                null,
                                Modifier.size(24.dp),
                                tint = tones.onAccent,
                            )
                        }
                        Column(Modifier.weight(1f)) {
                            Text(
                                // Outstanding can be zero while an
                                // instalment amount is still unknown
                                // or due: never print "₹0 due".
                                when {
                                    cleared -> "All paid"
                                    data.outstandingPaise > 0L ->
                                        "${rupeesPaise(data.outstandingPaise)} outstanding"
                                    else -> "Fees still due"
                                },
                                style = MaterialTheme.typography.titleLargeEmphasized.nums(),
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                            Text(
                                "${data.kind.collapseWhitespace().ifBlank { "Fees" }} ledger · as printed in ERP",
                                style = MaterialTheme.typography.bodySmall,
                                color = tones.accentTone.onSubtle,
                            )
                            if (data.excessPaiseTotal > 0L) {
                                Text(
                                    "${rupeesPaise(data.excessPaiseTotal)} excess with the college",
                                    style = MaterialTheme.typography.bodyMedium.nums(),
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                            nextDueDate?.let { due ->
                                Text(
                                    if (overdue) "Instalment was due $due" else "Next instalment due $due",
                                    style = MaterialTheme.typography.bodyMedium.nums(),
                                    color = tones.accentTone.onSubtle,
                                )
                            }
                        }
                        StatusChip(
                            when {
                                cleared -> "Paid"
                                overdue -> "Overdue"
                                // Rows fully paid but not cleared (an
                                // instalment amount is unknown/due) is
                                // not "partially paid".
                                data.outstandingPaise > 0L && data.paidPaiseTotal > 0 -> "Partially paid"
                                else -> "Due"
                            },
                            when {
                                cleared -> tones.success
                                overdue -> tones.danger
                                else -> tones.warning
                            },
                        )
                    }
                }
            }
            if (data.rows.isNotEmpty()) item("fees.summary") {
                ListGroup(
                    "Summary",
                    modifier = Modifier.animateItem(),
                    footer = if (data.isDemo) {
                        "Read-only demo figures, not from ERP. MITAOE Mate doesn't take payments — " +
                            "there's no pay button here or anywhere in the app."
                    } else {
                        "Read-only, as printed in ERP. MITAOE Mate doesn't take payments — " +
                            "there's no pay button here or anywhere in the app."
                    },
                ) {
                    GroupItem(
                        "Applied",
                        "fees.applied",
                        Lucide.Wallet,
                        trailing = { TrailingValue(rupeesPaise(data.appliedPaiseTotal)) },
                    )
                    GroupItem(
                        "Paid",
                        "fees.paid",
                        Lucide.CircleCheck,
                        tone = tones.success,
                        trailing = { TrailingValue(rupeesPaise(data.paidPaiseTotal)) },
                    )
                    if (data.excessPaiseTotal != 0L) {
                        GroupItem(
                            "Excess",
                            "fees.excess",
                            Lucide.CircleCheck,
                            tone = tones.success,
                            trailing = { TrailingValue(rupeesPaise(data.excessPaiseTotal)) },
                        )
                    }
                    GroupItem(
                        "Outstanding",
                        "fees.outstanding",
                        Lucide.Clock,
                        tone = when {
                            cleared -> tones.success
                            overdue -> tones.danger
                            else -> tones.warning
                        },
                        trailing = { TrailingValue(rupeesPaise(data.outstandingPaise)) },
                    )
                }
            }
            data.rowGroups.forEachIndexed { groupIndex, (label, rows) ->
                item("fees.rows.$groupIndex") {
                    ListGroup(label, modifier = Modifier.animateItem()) {
                        rows.forEachIndexed { index, row ->
                            val receipt = row.receiptLabel()
                            GroupItem(
                                row.displayCategory(),
                                // Index keeps tags unique when ERP prints
                                // the same category twice in one group.
                                "fees.row.$groupIndex.$index.${row.category}",
                                Lucide.Wallet,
                                supporting = "Applied ${rupeesPaise(row.appliedPaise)} · " +
                                    "Paid ${rupeesPaise(row.paidPaise)} · " +
                                    "Excess ${rupeesPaise(row.excessPaise)} · " +
                                    "Outstanding ${rupeesPaise(row.outstandingPaise)}",
                                // A cancelled receipt is void: danger
                                // title/badge and a struck receipt line,
                                // never a Paid/outstanding chip. The row
                                // stays enabled — it is information, not
                                // an unavailable action.
                                tone = if (row.isCancelled) tones.danger else null,
                                trailing = {
                                    StatusChip(
                                        row.statusChipLabel(),
                                        when {
                                            row.isCancelled -> tones.danger
                                            // != 0, matching statusChipLabel: a
                                            // negative (corrupt) outstanding
                                            // must not wear the success tone.
                                            row.outstandingPaise != 0L -> tones.warning
                                            else -> tones.success
                                        },
                                        icon = if (row.isCancelled) Lucide.Ban else null,
                                    )
                                },
                                below = if (receipt == null && !row.isCancelled) {
                                    null
                                } else {
                                    {
                                        Column {
                                            receipt?.let {
                                                Text(
                                                    it,
                                                    style = MaterialTheme.typography.bodyMedium.nums(),
                                                    color = if (row.isCancelled) {
                                                        tones.danger.onSubtle
                                                    } else {
                                                        MaterialTheme.colorScheme.onSurfaceVariant
                                                    },
                                                    textDecoration = if (row.isCancelled) {
                                                        TextDecoration.LineThrough
                                                    } else {
                                                        null
                                                    },
                                                )
                                            }
                                            if (row.isCancelled) {
                                                Text(
                                                    CANCELLED_FEE_NOTE,
                                                    style = MaterialTheme.typography.bodyMedium,
                                                    color = tones.danger.base,
                                                )
                                            }
                                        }
                                    }
                                },
                            )
                        }
                    }
                }
            }
            // Instalments render only when the read page prints them (docs/SCREENS.md #18).
            if (data.instalments.isNotEmpty()) item("fees.instalments") {
                ListGroup("Instalments", modifier = Modifier.animateItem()) {
                    data.instalments.forEachIndexed { index, instalment ->
                        val label = instalment.label?.collapseWhitespace()?.takeIf { it.isNotEmpty() } ?: "Instalment"
                        val dueDate = instalment.dueDate?.collapseWhitespace()?.takeIf { it.isNotEmpty() }
                        val fineDue = (instalment.finePaise ?: 0L) > 0L
                        val rowOverdue = instalment.hasAmountDue &&
                            dueDate?.let { feeDueDay(it)?.let { due -> due < today } } == true
                        GroupItem(
                            label,
                            "fees.instalment.$index.$label",
                            Lucide.Clock,
                            supporting = buildString {
                                append(
                                    when {
                                        dueDate == null -> "Due date not printed in ERP"
                                        // Settled early: a future date was
                                        // not "was due" yet.
                                        instalment.isSettled ->
                                            if (feeDueDay(dueDate)?.let { it < today } == true) {
                                                "Nothing due · was due $dueDate"
                                            } else {
                                                "Nothing due · due $dueDate"
                                            }
                                        else -> "Due $dueDate"
                                    },
                                )
                                // A printed zero/negative fine is no fine; never render "Fine ₹0".
                                instalment.finePaise?.takeIf { it > 0L }
                                    ?.let { append(" · Fine ${rupeesPaise(it)}") }
                                // An unprinted payable is unknown, never ₹0.
                                if (instalment.payablePaise == null) {
                                    append(" · Amount not printed in ERP")
                                }
                            },
                            tone = when {
                                instalment.isSettled -> tones.success
                                rowOverdue -> tones.danger
                                else -> tones.warning
                            },
                            trailing = {
                                Column(
                                    horizontalAlignment = Alignment.End,
                                    verticalArrangement = Arrangement.spacedBy(Space.xs),
                                ) {
                                    instalment.payablePaise?.let { TrailingValue(rupeesPaise(it)) }
                                    StatusChip(
                                        when {
                                            // ERP prints no paid flag: a
                                            // settled instalment is
                                            // "Nothing due", never "Paid",
                                            // and a printed fine beside it
                                            // is still due.
                                            instalment.isSettled -> "Nothing due"
                                            // Payable unknown (null) is more
                                            // than a fine: chip stays Due.
                                            fineDue &&
                                                instalment.payablePaise?.let { it <= 0L } == true ->
                                                if (rowOverdue) "Fine overdue" else "Fine due"
                                            rowOverdue -> "Overdue"
                                            else -> "Due"
                                        },
                                        when {
                                            instalment.isSettled -> tones.success
                                            rowOverdue -> tones.danger
                                            else -> tones.warning
                                        },
                                    )
                                }
                            },
                        )
                    }
                }
            }
            if (nextDueDate != null) item("fees.reminders") {
                ListGroup(
                    "Due-date reminders",
                    modifier = Modifier.animateItem(),
                    footer = "Reminders aren't available yet — nothing is scheduled and no " +
                        "notification will arrive. When they land they'll use the due dates " +
                        "printed in ERP and never open a payment page.",
                ) {
                    GroupItem(
                        "Remind me before the due date",
                        "fees.remind",
                        Lucide.BellRing,
                        supporting = "Not available yet — no reminder is scheduled.",
                        enabled = false,
                        trailing = { ItemSwitch(checked = false, onCheckedChange = null, enabled = false) },
                    )
                }
            }
            // PageScaffold supplies LocalUpdated on the real path; the demo
            // bundle has none, so this stays invisible there (no fake age).
            item("updated") { UpdatedFooter(Modifier.animateItem()) }
        }
    }
}

/**
 * Served text for one line: trimmed, internal whitespace runs
 * (tabs/newlines a parser can leave in a cell) collapsed to one
 * space — as receiptLabel/displayCategory already render. Without
 * it a due date or instalment label could break the hero/row
 * layout across lines.
 */
private fun String.collapseWhitespace(): String = trim().replace(Regex("\\s+"), " ")

/** Under a cancelled row: why its printed amounts count nowhere. */
internal const val CANCELLED_FEE_NOTE = "Cancelled receipt — void, excluded from totals"

/**
 * Receipt line as printed, or null when ERP printed neither column
 * (shape B / blank): an absent receipt is omitted, never invented as
 * "not printed" on every such row. Values render verbatim (trimmed,
 * whitespace collapsed); the date is not reformatted.
 */
internal fun FeeRowRecord.receiptLabel(): String? {
    val no = receiptNo?.trim()?.replace(Regex("\\s+"), " ")?.takeIf { it.isNotEmpty() }
    val date = receiptDate?.trim()?.replace(Regex("\\s+"), " ")?.takeIf { it.isNotEmpty() }
    return when {
        no != null && date != null -> "Receipt $no · $date"
        no != null -> "Receipt $no"
        date != null -> "Receipt dated $date"
        else -> null
    }
}

/**
 * Row badge: a cancelled receipt is void, so it reads Cancelled
 * whatever its printed amounts say — never Paid, excess or
 * outstanding, which would claim money the totals exclude.
 */
internal fun FeeRowRecord.statusChipLabel(): String = when {
    isCancelled -> "Cancelled"
    outstandingPaise != 0L -> "${rupeesPaise(outstandingPaise)} outstanding"
    excessPaise > 0L -> "${rupeesPaise(excessPaise)} excess"
    else -> "Paid"
}
