package mitaoemate.features.write

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import mitaoemate.platform.PlatformLock
import mitaoemate.platform.withPlatformLock
import mitaoemate.ui.AppDialog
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
 * Nothing in the hub reaches this yet — OD's form is captured,
 * Feedback is half-captured and Grievance blank-bodied
 * (docs/WRITE-FORM-CAPTURE-22DEC.md), and real submit stays
 * disabled until Kunal's order — so the pattern is exercised by
 * tests only until an action's wiring lands on that order.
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
     * than asking the student to confirm a blank. A payment summary
     * is refused too: payment is unrepresentable in the app, so this
     * shared pattern must never become its confirmation step, whatever
     * a caller hands it ([isExcludedPaymentLabel] is the guard).
     */
    val isShowable: Boolean
        get() = actionTitle.isNotBlank() && lines.isNotEmpty() &&
            lines.all { it.label.isNotBlank() } && submitLabel.isNotBlank() &&
            hiddenFieldCount >= 0 &&
            !isExcludedPaymentLabel(actionTitle) &&
            !isExcludedPaymentLabel(submitLabel)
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
    // Snapshot state, not plain vars: the dialog reads canConfirm in
    // composition, so arming/confirming/cancelling must recompose it
    // instead of leaving a stale enabled button until some unrelated
    // state change happens to redraw the screen.
    var phase: ConfirmationPhase by mutableStateOf(ConfirmationPhase.Idle)
        private set
    var summary: ConfirmationSummaryModel? by mutableStateOf(null)
        private set

    // Transitions are check-then-set; without the lock two replayed
    // confirm events on different threads could both observe Showing
    // and both return true, breaking the exactly-once promise.
    private val lock = PlatformLock()

    val canConfirm: Boolean get() = phase == ConfirmationPhase.Showing

    /**
     * True only while [candidate] is the very summary this gate
     * armed. The dialog displays a summary passed by its caller; if
     * that is not the armed one, confirming would submit a payload
     * the student never saw, so it must fail closed.
     */
    fun canConfirmFor(candidate: ConfirmationSummaryModel): Boolean =
        canConfirm && summary == candidate

    /** Arm a prepared summary for confirmation. Refuses unshowable ones. */
    fun show(summary: ConfirmationSummaryModel): Boolean = withPlatformLock(lock) {
        if (phase != ConfirmationPhase.Idle || !summary.isShowable) {
            false
        } else {
            this.summary = summary
            phase = ConfirmationPhase.Showing
            true
        }
    }

    /**
     * The one confirmation. True exactly once per shown summary;
     * every later call — double-tap, replay, confirm after cancel —
     * returns false and the caller sends nothing. Prefer
     * [confirmFor]: this form trusts the caller to have checked that
     * the displayed summary is the armed one.
     */
    fun confirm(): Boolean = withPlatformLock(lock) {
        if (!canConfirm) {
            false
        } else {
            phase = ConfirmationPhase.Confirmed
            true
        }
    }

    /**
     * The one confirmation, bound to the displayed summary: identity
     * and phase are checked and the transition taken under one lock,
     * so no interleaving can confirm a payload other than the one
     * shown. A wrong candidate returns false and does not consume
     * the one confirmation.
     */
    fun confirmFor(candidate: ConfirmationSummaryModel): Boolean =
        withPlatformLock(lock) {
            if (phase != ConfirmationPhase.Showing || summary != candidate) {
                false
            } else {
                phase = ConfirmationPhase.Confirmed
                true
            }
        }

    /**
     * Abandon before confirming. After confirming there is no cancel.
     * Cancelling before anything was shown is terminal too: a gate
     * dismissed during preparation must not arm afterwards — editing
     * or retrying means a new preparation and a new gate.
     */
    fun cancel() {
        withPlatformLock(lock) {
            if (phase == ConfirmationPhase.Idle || phase == ConfirmationPhase.Showing) {
                summary = null
                phase = ConfirmationPhase.Cancelled
            }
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
                // Weighted halves: an unweighted row lets a long label
                // push the exact value off the dialog edge (or clip
                // it), so the student would confirm a payload they
                // could not fully read. Both sides wrap instead.
                // Explicit onSurface: AppDialog's content slot
                // provides onSurfaceVariant, which would mute the
                // exact payload lines the student is confirming.
                Text(
                    line.label,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    line.displayValue,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurface,
                    textAlign = TextAlign.End,
                    modifier = Modifier.weight(1f).padding(start = Space.sm),
                )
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
 * The mandatory confirmation dialog, on the design system's
 * [AppDialog] so the theme pack's dialog surface and controls
 * render it (raw Material dialog/buttons bypassed both).
 * Confirm carries the served submit label verbatim and is enabled
 * only while [gate] can still confirm and no submit is in flight;
 * dismiss is inert while submitting, so a stray tap cannot abandon
 * a sent POST's outcome. AppDialog's dismissEnabled locks every
 * exit (Cancel, scrim, back), matching the old inert-dismiss rule.
 */
@Composable
fun ConfirmationSummaryDialog(
    summary: ConfirmationSummaryModel,
    gate: ConfirmationGate,
    submitting: Boolean,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    // Scrim/back dismiss is a cancel, exactly like the Cancel
    // button: leaving the gate armed after the student dismissed
    // the dialog would let a later recomposition confirm a
    // summary they already turned away from.
    val cancelAndDismiss = {
        if (!submitting) {
            gate.cancel()
            onDismiss()
        }
    }
    AppDialog(
        onDismiss = cancelAndDismiss,
        title = "Confirm ${summary.actionTitle}",
        confirm = summary.submitLabel,
        onConfirm = {
            // Re-check at tap time, not just in confirmEnabled: the
            // armed summary must be the displayed one, atomically.
            if (!submitting && gate.confirmFor(summary)) onConfirm()
        },
        confirmEnabled = gate.canConfirmFor(summary) && !submitting,
        dismissEnabled = !submitting,
        confirmTag = "write.confirmation_confirm",
        dismissTag = "write.confirmation_cancel",
        onDismissButton = cancelAndDismiss,
    ) {
        ConfirmationSummaryContent(summary)
    }
}
