package mitaoemate.features.write

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import mitaoemate.ui.Space

/**
 * The shared confirmation-summary pattern every write action uses
 * (docs/WRITE-ACTIONS-CAPTURE-22DEC.md): before the one POST, the
 * student sees the exact payload — served field labels with the
 * chosen values verbatim — and confirms that, nothing else.
 *
 * This component owns no submit path. The caller prepares a
 * [ConfirmationSummaryModel] from the Rust seam's validated
 * preparation, shows it through [ConfirmationSummaryDialog], and
 * runs the single Rust submit only when [ConfirmationGate.confirm]
 * returns true — which it does exactly once per summary.
 * Double-taps, replayed events and confirm-after-cancel all return
 * false and send nothing. There is no retry transition: an unknown
 * outcome is checked in the ERP, never resent from here.
 *
 * Nothing in the hub reaches this yet — every action is
 * form-capture-pending — so the pattern is exercised by tests only
 * until the first action's capture and wiring land.
 */

/** One summary line: served label, exact value that will be sent. */
data class ConfirmationSummaryLine(
    val label: String,
    /** Chosen printed option label / entered value, verbatim. */
    val value: String,
) {
    /** Blank is shown as blank, never silently dropped or invented. */
    val displayValue: String get() = value.ifBlank { "—" }
}

/**
 * What the confirmation step shows. [lines] are in served order;
 * [submitLabel] is the served submit control's label verbatim, so
 * the confirm button says exactly what the ERP form says.
 * [notes] are printed ERP notices / honest warnings, verbatim.
 * Hidden fields never reach the UI; only their count may ride
 * along ([hiddenFieldCount]) so the summary can say they are
 * carried through untouched.
 */
data class ConfirmationSummaryModel(
    val actionTitle: String,
    val lines: List<ConfirmationSummaryLine>,
    val submitLabel: String,
    val notes: List<String> = emptyList(),
    val hiddenFieldCount: Int = 0,
) {
    /**
     * A summary with no title, no lines or no submit label is not a
     * confirmation of anything — the gate refuses to show it rather
     * than asking the student to confirm a blank.
     */
    val isShowable: Boolean
        get() = actionTitle.isNotBlank() && lines.isNotEmpty() &&
            lines.all { it.label.isNotBlank() } && submitLabel.isNotBlank() &&
            hiddenFieldCount >= 0
}

enum class ConfirmationPhase {
    Idle,
    Showing,
    /** The one confirmation was given; the caller runs the one POST. */
    Confirmed,
    Cancelled,
}

/**
 * One-confirmation state machine for a prepared summary.
 *
 * [show] arms exactly one summary; [confirm] returns true exactly
 * once for it. Editing means a new preparation and a new gate —
 * a shown summary is never mutated into a different payload.
 */
class ConfirmationGate {
    var phase: ConfirmationPhase = ConfirmationPhase.Idle
        private set
    var summary: ConfirmationSummaryModel? = null
        private set

    val canConfirm: Boolean get() = phase == ConfirmationPhase.Showing

    /** Arm a prepared summary for confirmation. Refuses unshowable ones. */
    fun show(summary: ConfirmationSummaryModel): Boolean {
        if (phase != ConfirmationPhase.Idle || !summary.isShowable) return false
        this.summary = summary
        phase = ConfirmationPhase.Showing
        return true
    }

    /**
     * The one confirmation. True exactly once per shown summary;
     * every later call — double-tap, replay, confirm after cancel —
     * returns false and the caller sends nothing.
     */
    fun confirm(): Boolean {
        if (!canConfirm) return false
        phase = ConfirmationPhase.Confirmed
        return true
    }

    /** Abandon before confirming. After confirming there is no cancel. */
    fun cancel() {
        if (phase == ConfirmationPhase.Showing) {
            summary = null
            phase = ConfirmationPhase.Cancelled
        }
    }

    /** No outcome ever retries automatically, and the UI offers no retry. */
    val mayRetryAutomatically: Boolean get() = false
}

const val CONFIRMATION_HIDDEN_FIELDS_NOTE =
    "Hidden ERP fields are carried through exactly as served."
const val CONFIRMATION_ONCE_NOTE =
    "Confirming submits this once. If the result can't be confirmed, " +
        "check the ERP before submitting again — it is never resent automatically."

/** The summary body: exact lines verbatim, then the honest notes. */
@Composable
fun ConfirmationSummaryContent(
    summary: ConfirmationSummaryModel,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.fillMaxWidth().testTag("write.confirmation_summary"),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        summary.lines.forEach { line ->
            Row(
                Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(line.label, style = MaterialTheme.typography.bodyMedium)
                Text(line.displayValue, style = MaterialTheme.typography.bodyMedium)
            }
        }
        if (summary.hiddenFieldCount > 0) {
            Text(
                CONFIRMATION_HIDDEN_FIELDS_NOTE,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        summary.notes.filter { it.isNotBlank() }.forEach { note ->
            Text(
                note,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        Text(
            CONFIRMATION_ONCE_NOTE,
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

/**
 * The mandatory confirmation dialog. Confirm carries the served
 * submit label verbatim and is enabled only while [gate] can still
 * confirm and no submit is in flight; dismiss is inert while
 * submitting, so a stray tap cannot abandon a sent POST's outcome.
 */
@Composable
fun ConfirmationSummaryDialog(
    summary: ConfirmationSummaryModel,
    gate: ConfirmationGate,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = { if (!submitting) onDismiss() },
        title = { Text("Confirm ${summary.actionTitle}") },
        text = { ConfirmationSummaryContent(summary) },
        confirmButton = {
            Button(
                onClick = { if (gate.confirm()) onConfirm() },
                enabled = gate.canConfirm && !submitting,
                modifier = Modifier.testTag("write.confirmation_confirm"),
            ) {
                Text(summary.submitLabel)
            }
        },
        dismissButton = {
            OutlinedButton(
                onClick = {
                    gate.cancel()
                    onDismiss()
                },
                enabled = !submitting,
                modifier = Modifier.testTag("write.confirmation_cancel"),
            ) {
                Text("Cancel")
            }
        },
    )
}
