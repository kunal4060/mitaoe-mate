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
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.BellRing
import com.composables.icons.lucide.CircleCheck
import com.composables.icons.lucide.Clock
import com.composables.icons.lucide.History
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
import mitaoemate.ui.autoMirrored
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.rememberNow
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Fees, read-only (docs/SCREENS.md #18): hero due amount, total/paid/balance, fee heads
 * and instalments. Deliberately no pay button and no pay or portal link — payment
 * happens outside the app. [data] is mock until ERP sync lands and is labelled demo
 * data at the top of the screen whenever [FeesData.isDemo]. The due-date reminder row
 * is an honest disabled state: no notification is scheduled until ERP sync and local
 * notifications are wired, so it never claims a reminder will arrive.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FeesScreen(data: FeesData = mockFees) {
    val tones = AppTheme.tones
    val now by rememberNow()
    val today = istDay(now)
    // Empty only when ERP printed nothing at all: instalments/previous years without fee
    // heads are still fee details and must not be hidden behind the empty state.
    if (data.heads.isEmpty() && data.instalments.isEmpty() && data.previousYears.isEmpty()) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            if (data.isDemo) {
                DemoDataLabel(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp))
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
    // Overpayment (negative balance) is settled-with-credit, not a negative amount "due".
    // Per-head/instalment, never netted (see FeesData.allPaid).
    val allPaid = data.allPaid
    val nextDue = if (allPaid) null else data.nextDue
    val overdue = nextDue?.let { feeDueDay(it.dueDate)?.let { due -> due < today } } == true
    LazyColumn(
        Modifier.fillMaxSize().testTag("fees.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        if (data.isDemo) item("fees.demo_label") {
            DemoDataLabel(Modifier.padding(start = 16.dp, end = 16.dp, top = 8.dp))
        }
        if (data.heads.isNotEmpty()) item("fees.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("fees.hero"),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = when {
                    allPaid -> tones.success.subtle
                    overdue -> tones.danger.subtle
                    else -> tones.accentTone.subtle
                },
                role = SurfaceRole.Card,
            ) {
                Row(
                    Modifier.fillMaxWidth().heroCookie(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    ThemeBadge(BadgeRole.Hero, if (allPaid) tones.success.base else tones.accent, Modifier.size(54.dp)) {
                        Icon(
                            if (allPaid) Lucide.CircleCheck else Lucide.Wallet,
                            null,
                            Modifier.size(24.dp),
                            tint = tones.onAccent,
                        )
                    }
                    Column(Modifier.weight(1f)) {
                        Text(
                            // Net balance can be zero/credit while a head or
                            // instalment is still due (credit on another
                            // head): never print "₹0 due" / "-₹500 due".
                            when {
                                allPaid -> "All paid"
                                data.balance > 0L -> "${rupees(data.balance)} due"
                                else -> "Fees still due"
                            },
                            style = MaterialTheme.typography.titleLargeEmphasized.nums(),
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "${data.academicYear} · ${data.semester}",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                        if (data.balance < 0L) {
                            Text(
                                "${rupeesAbs(data.balance)} credit with the college",
                                style = MaterialTheme.typography.bodyMedium.nums(),
                                color = tones.accentTone.onSubtle,
                            )
                        }
                        nextDue?.let { next ->
                            Text(
                                if (overdue) "Instalment was due ${next.dueDate}" else "Next instalment due ${next.dueDate}",
                                style = MaterialTheme.typography.bodyMedium.nums(),
                                color = tones.accentTone.onSubtle,
                            )
                        }
                    }
                    StatusChip(
                        when {
                            allPaid -> "Paid"
                            overdue -> "Overdue"
                            data.paid > 0 -> "Partially paid"
                            else -> "Due"
                        },
                        when {
                            allPaid -> tones.success
                            overdue -> tones.danger
                            else -> tones.warning
                        },
                    )
                }
            }
        }
        if (data.heads.isNotEmpty()) item("fees.summary") {
            ListGroup(
                "This year",
                footer = if (data.isDemo) {
                    "Read-only demo figures, not from ERP. MITAOE Mate doesn't take payments — " +
                        "there's no pay button here or anywhere in the app."
                } else {
                    "Read-only, as printed in ERP. MITAOE Mate doesn't take payments — " +
                        "there's no pay button here or anywhere in the app."
                },
            ) {
                GroupItem("Total fees", "fees.total", Lucide.Wallet, trailing = { TrailingValue(rupees(data.total)) })
                GroupItem("Paid so far", "fees.paid", Lucide.CircleCheck, tone = tones.success, trailing = { TrailingValue(rupees(data.paid)) })
                GroupItem(
                    if (data.balance < 0L) "Credit balance" else "Balance due",
                    "fees.balance",
                    Lucide.Clock,
                    tone = when {
                        allPaid -> tones.success
                        overdue -> tones.danger
                        else -> tones.warning
                    },
                    trailing = { TrailingValue(rupeesAbs(data.balance)) },
                )
            }
        }
        if (data.heads.isNotEmpty()) item("fees.heads") {
            ListGroup("Fee heads") {
                data.heads.forEachIndexed { index, head ->
                    GroupItem(
                        head.name,
                        // Index keeps tags unique when ERP prints the same head name twice.
                        "fees.head.$index.${head.name}",
                        supporting = "${rupees(head.paid)} of ${rupees(head.total)} paid",
                        trailing = {
                            StatusChip(
                                when {
                                    head.due < 0L -> "${rupeesAbs(head.due)} credit"
                                    head.due == 0L -> "Paid"
                                    else -> "${rupees(head.due)} due"
                                },
                                if (head.due <= 0L) tones.success else tones.warning,
                            )
                        },
                    )
                }
            }
        }
        // Instalments render only when the read page prints them (docs/SCREENS.md #18).
        if (data.instalments.isNotEmpty()) item("fees.instalments") {
            ListGroup("Instalments") {
                data.instalments.forEachIndexed { index, instalment ->
                    // Same settled rule as allPaid/nextDue: an unpaid row with
                    // no amount and no fine due is not "Due"/"Overdue".
                    val nothingDue = !instalment.paid && !instalment.hasAmountDue
                    val rowOverdue = instalment.hasAmountDue &&
                        feeDueDay(instalment.dueDate)?.let { it < today } == true
                    GroupItem(
                        instalment.label,
                        "fees.instalment.$index.${instalment.label}",
                        Lucide.Clock,
                        supporting = buildString {
                            append(if (instalment.paid) "Paid · was due ${instalment.dueDate}" else "Due ${instalment.dueDate}")
                            // A printed zero/negative fine is no fine; never render "Fine ₹0".
                            instalment.fine?.takeIf { it > 0 }?.let { append(" · Fine ${rupees(it)}") }
                        },
                        tone = when {
                            !instalment.hasAmountDue -> tones.success
                            rowOverdue -> tones.danger
                            else -> tones.warning
                        },
                        trailing = {
                            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                TrailingValue(rupees(instalment.amount))
                                StatusChip(
                                    when {
                                        // Paid amount, fine still printed: the
                                        // fine is due, never a plain "Paid".
                                        instalment.paid && instalment.hasAmountDue ->
                                            if (rowOverdue) "Fine overdue" else "Fine due"
                                        instalment.paid -> "Paid"
                                        nothingDue -> "Nothing due"
                                        rowOverdue -> "Overdue"
                                        else -> "Due"
                                    },
                                    when {
                                        !instalment.hasAmountDue -> tones.success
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
        if (nextDue != null) item("fees.reminders") {
            ListGroup(
                "Due-date reminders",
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
        if (data.previousYears.isNotEmpty()) item("fees.previous") {
            ListGroup("Previous years") {
                data.previousYears.forEachIndexed { index, (year, amount) ->
                    GroupItem(
                        year,
                        "fees.previous.$index.$year",
                        Lucide.History.autoMirrored(),
                        // A negative settled total is a credit with the
                        // college, not a paid amount: never "-₹500 · Paid".
                        supporting = if (amount < 0L) {
                            "${rupeesAbs(amount)} credit with the college"
                        } else {
                            "${rupees(amount)} · nothing outstanding"
                        },
                        tone = tones.success,
                        trailing = {
                            StatusChip(if (amount < 0L) "Credit" else "Paid", tones.success)
                        },
                    )
                }
            }
        }
    }
}
