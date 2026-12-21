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
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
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
import mitaoemate.ui.heroCookie
import mitaoemate.ui.nums
import mitaoemate.ui.system.BadgeRole
import mitaoemate.ui.system.SurfaceRole

/**
 * Fees, read-only (docs/SCREENS.md #18): hero due amount, total/paid/balance, fee heads,
 * instalments and a due-date reminder opt-in. Deliberately no pay button and no pay or
 * portal link — payment happens outside the app. [data] is mock until ERP sync lands.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun FeesScreen(data: FeesData = mockFees) {
    val tones = AppTheme.tones
    var remind by rememberSaveable { mutableStateOf(true) }
    if (data.heads.isEmpty()) {
        Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyView(
                Lucide.Wallet,
                "No fee details yet",
                Modifier.testTag("fees.empty"),
                message = "Fee details from ERP will appear here once they are posted.",
            )
        }
        return
    }
    val allPaid = data.balance == 0L
    LazyColumn(
        Modifier.fillMaxSize().testTag("fees.list"),
        contentPadding = PaddingValues(bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg),
    ) {
        item("fees.hero") {
            Surface(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp).testTag("fees.hero"),
                padding = PaddingValues(horizontal = 16.dp, vertical = 14.dp),
                color = if (allPaid) tones.success.subtle else tones.accentTone.subtle,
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
                            if (allPaid) "All paid" else "${rupees(data.balance)} due",
                            style = MaterialTheme.typography.titleLargeEmphasized.nums(),
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                        Text(
                            "${data.academicYear} · ${data.semester}",
                            style = MaterialTheme.typography.bodyMedium,
                            color = tones.accentTone.onSubtle,
                        )
                        data.nextDue?.let { next ->
                            Text(
                                "Next instalment due ${next.dueDate}",
                                style = MaterialTheme.typography.bodyMedium.nums(),
                                color = tones.accentTone.onSubtle,
                            )
                        }
                    }
                    StatusChip(
                        when {
                            allPaid -> "Paid"
                            data.paid > 0 -> "Partially paid"
                            else -> "Due"
                        },
                        if (allPaid) tones.success else tones.warning,
                    )
                }
            }
        }
        item("fees.summary") {
            ListGroup(
                "This year",
                footer = "Read-only, as printed in ERP. MITAOE Mate doesn't take payments — " +
                    "there's no pay button here or anywhere in the app.",
            ) {
                GroupItem("Total fees", "fees.total", Lucide.Wallet, trailing = { TrailingValue(rupees(data.total)) })
                GroupItem("Paid so far", "fees.paid", Lucide.CircleCheck, tone = tones.success, trailing = { TrailingValue(rupees(data.paid)) })
                GroupItem(
                    "Balance due",
                    "fees.balance",
                    Lucide.Clock,
                    tone = if (allPaid) tones.success else tones.warning,
                    trailing = { TrailingValue(rupees(data.balance)) },
                )
            }
        }
        item("fees.heads") {
            ListGroup("Fee heads") {
                data.heads.forEach { head ->
                    GroupItem(
                        head.name,
                        "fees.head.${head.name}",
                        supporting = "${rupees(head.paid)} of ${rupees(head.total)} paid",
                        trailing = {
                            StatusChip(
                                if (head.due == 0L) "Paid" else "${rupees(head.due)} due",
                                if (head.due == 0L) tones.success else tones.warning,
                            )
                        },
                    )
                }
            }
        }
        item("fees.instalments") {
            ListGroup("Instalments") {
                data.instalments.forEach { instalment ->
                    GroupItem(
                        instalment.label,
                        "fees.instalment.${instalment.label}",
                        Lucide.Clock,
                        supporting = buildString {
                            append(if (instalment.paid) "Paid · was due ${instalment.dueDate}" else "Due ${instalment.dueDate}")
                            instalment.fine?.let { append(" · Fine ${rupees(it)}") }
                        },
                        tone = if (instalment.paid) tones.success else tones.warning,
                        trailing = {
                            Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                TrailingValue(rupees(instalment.amount))
                                StatusChip(
                                    if (instalment.paid) "Paid" else "Due",
                                    if (instalment.paid) tones.success else tones.warning,
                                )
                            }
                        },
                    )
                }
            }
        }
        if (!allPaid) item("fees.reminders") {
            ListGroup(
                "Due-date reminders",
                footer = "Reminders only, from the due dates printed in ERP. " +
                    "They never open a payment page.",
            ) {
                GroupItem(
                    "Remind me before the due date",
                    "fees.remind",
                    Lucide.BellRing,
                    supporting = data.nextDue?.let {
                        "A local reminder 7 days and 1 day before ${it.dueDate}, so the instalment never sneaks up."
                    } ?: "A local reminder before each instalment due date.",
                    onClick = { remind = !remind },
                    trailing = { ItemSwitch(remind, { remind = it }) },
                )
            }
        }
        if (data.previousYears.isNotEmpty()) item("fees.previous") {
            ListGroup("Previous years", footer = "Demo data — ERP sync isn't wired yet, so these figures are fictional.") {
                data.previousYears.forEach { (year, amount) ->
                    GroupItem(
                        year,
                        "fees.previous.$year",
                        Lucide.History,
                        supporting = "${rupees(amount)} · nothing outstanding",
                        tone = tones.success,
                        trailing = { StatusChip("Paid", tones.success) },
                    )
                }
            }
        }
    }
}
