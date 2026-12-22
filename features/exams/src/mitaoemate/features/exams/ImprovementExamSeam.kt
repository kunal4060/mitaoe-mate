package mitaoemate.features.exams

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextAlign
import mitaoemate.ui.Space

/**
 * Improvement Exam Registration UI seam (Kunal's order, 22 Dec 2026:
 * the submit happens in the app for real; payment never does).
 *
 * The write path itself lives in Rust (`erp-client`
 * `improvement_exam`): served-form discovery verbatim, a
 * payment-shaped form/response/redirect refuses and flags with
 * "complete it on the ERP portal" guidance, a mandatory
 * confirmation summary, one confirmation = one POST, and an
 * unknown outcome is never retried. This file is only the seam
 * the FFI layer will implement — until it lands there is no
 * gateway, so the entry renders disabled rather than pretending.
 *
 * Demo is disabled unconditionally: the demo account's data is
 * fictional, and a demo tap must never reach a submit path.
 */

/** One served option, verbatim (mirrors the Rust view). */
data class ImprovementExamOptionUi(
    val value: String,
    val label: String,
    val defaultSelected: Boolean,
    val disabled: Boolean,
)

/** One served field, verbatim label; hidden fields never reach UI. */
data class ImprovementExamFieldUi(
    val name: String,
    val label: String,
    val required: Boolean,
    val multiple: Boolean,
    val options: List<ImprovementExamOptionUi>,
    val defaultValue: String?,
)

data class ImprovementExamFormUi(
    val fields: List<ImprovementExamFieldUi>,
    val submitLabel: String,
)

/** One confirmation-summary line: served label, chosen labels verbatim. */
data class ImprovementExamSummaryLineUi(
    val fieldLabel: String,
    val chosen: List<String>,
)

data class ImprovementExamSummaryUi(
    val lines: List<ImprovementExamSummaryLineUi>,
    val submitLabel: String,
)

/** Terminal outcomes; every one is final for that confirmation. */
sealed interface ImprovementExamOutcomeUi {
    data object Registered : ImprovementExamOutcomeUi
    data object AlreadyRegistered : ImprovementExamOutcomeUi

    /** Fee/payment step required: flag shown, student sent to the ERP. */
    data class PaymentRequired(val guidance: String, val postSent: Boolean) :
        ImprovementExamOutcomeUi

    data object Rejected : ImprovementExamOutcomeUi
    data object NotSent : ImprovementExamOutcomeUi

    /** May have reached the ERP; never retried, check the ERP. */
    data object OutcomeUnknown : ImprovementExamOutcomeUi
}

sealed interface ImprovementExamFetchUi {
    data class Ready(val form: ImprovementExamFormUi) : ImprovementExamFetchUi
    data class PaymentRequired(val guidance: String) : ImprovementExamFetchUi
    data object AlreadyRegistered : ImprovementExamFetchUi
}

/**
 * The gateway the FFI layer will implement over the Rust client.
 * [prepare] returns the mandatory summary; [submit] consumes the
 * one confirmation that [prepare] issued (opaque handle) and can
 * never be called twice for it — the Rust token is single-use,
 * and [ImprovementExamGate] mirrors that in UI state.
 */
interface ImprovementExamGateway {
    suspend fun fetch(): ImprovementExamFetchUi
    suspend fun prepare(selections: Map<String, List<String>>): ImprovementExamSummaryUi
    suspend fun submit(): ImprovementExamOutcomeUi
}

/** Why the entry is disabled, when it is. */
enum class ImprovementExamDisabledReason {
    Demo,
    NotWired,
}

/**
 * Pure gate logic (unit-tested): demo always disables; no gateway
 * disables; submit is possible only with a shown summary, not
 * while a submit is in flight, and never twice for one summary.
 */
object ImprovementExamGate {
    fun disabledReason(demo: Boolean, gatewayPresent: Boolean): ImprovementExamDisabledReason? =
        when {
            demo -> ImprovementExamDisabledReason.Demo
            !gatewayPresent -> ImprovementExamDisabledReason.NotWired
            else -> null
        }

    fun canOpen(demo: Boolean, gatewayPresent: Boolean): Boolean =
        disabledReason(demo, gatewayPresent) == null

    fun canSubmit(summaryShown: Boolean, submitting: Boolean, alreadySubmitted: Boolean): Boolean =
        summaryShown && !submitting && !alreadySubmitted
}

const val IMPROVEMENT_EXAM_TITLE = "Improvement Exam Registration"
const val IMPROVEMENT_EXAM_DEMO_NOTE =
    "Not available in demo — this submits to your real ERP account."
const val IMPROVEMENT_EXAM_NOT_WIRED_NOTE =
    "ERP sync isn't wired yet, so registration can't be submitted from the app yet."
const val IMPROVEMENT_EXAM_PAYMENT_NOTE =
    "If the ERP asks for exam fees, the app stops there — payment is completed on the ERP portal, never in the app."

/**
 * Entry card on the Exams screen. [gateway] is null until the FFI
 * wiring lands; [demo] disables unconditionally.
 */
@Composable
fun ImprovementExamEntry(
    demo: Boolean,
    gateway: ImprovementExamGateway?,
    onOpen: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val reason = ImprovementExamGate.disabledReason(demo, gateway != null)
    Column(
        modifier.fillMaxWidth().padding(horizontal = Space.md, vertical = Space.sm)
            .testTag("exams.improvement_entry"),
        verticalArrangement = Arrangement.spacedBy(Space.xs),
    ) {
        Text(IMPROVEMENT_EXAM_TITLE, style = MaterialTheme.typography.titleMedium)
        Text(
            when (reason) {
                ImprovementExamDisabledReason.Demo -> IMPROVEMENT_EXAM_DEMO_NOTE
                ImprovementExamDisabledReason.NotWired -> IMPROVEMENT_EXAM_NOT_WIRED_NOTE
                null -> IMPROVEMENT_EXAM_PAYMENT_NOTE
            },
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Button(
            onClick = onOpen,
            enabled = reason == null,
            modifier = Modifier.testTag("exams.improvement_open"),
        ) {
            Text(IMPROVEMENT_EXAM_TITLE)
        }
    }
}

/**
 * The mandatory confirmation: served labels and chosen option
 * labels verbatim, exactly what will be submitted. Confirm is
 * disabled while submitting and after one submit — one
 * confirmation, one POST, no double-tap path.
 */
@Composable
fun ImprovementExamConfirmDialog(
    summary: ImprovementExamSummaryUi,
    submitting: Boolean,
    alreadySubmitted: Boolean,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    // One tap, latched here as well as in the caller's state: two
    // taps landing before the caller flips submitting/alreadySubmitted
    // (and recomposition disables the button) must not invoke
    // onConfirm twice. Keyed by summary + alreadySubmitted so a new
    // confirmation (or a reset after the one submit) starts unlatched;
    // the Rust single-use token remains the hard guard.
    var confirmClicked by remember(summary, alreadySubmitted) { mutableStateOf(false) }
    AlertDialog(
        onDismissRequest = { if (!submitting) onDismiss() },
        title = { Text("Confirm $IMPROVEMENT_EXAM_TITLE") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(Space.sm)) {
                summary.lines.forEach { line ->
                    Row(
                        Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(Space.md),
                    ) {
                        // Weighted both sides: a long served label or
                        // chosen course name wraps in its own half
                        // instead of squeezing the other to nothing.
                        Text(
                            line.fieldLabel.trim().ifEmpty { "Field" },
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.weight(1f),
                        )
                        Text(
                            line.chosen.joinToString(", ").ifEmpty { "—" },
                            style = MaterialTheme.typography.bodyMedium,
                            textAlign = TextAlign.End,
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                Text(
                    IMPROVEMENT_EXAM_PAYMENT_NOTE,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    if (!confirmClicked) {
                        confirmClicked = true
                        onConfirm()
                    }
                },
                enabled = !confirmClicked && ImprovementExamGate.canSubmit(
                    summaryShown = true,
                    submitting = submitting,
                    alreadySubmitted = alreadySubmitted,
                ),
                modifier = Modifier.testTag("exams.improvement_confirm"),
            ) {
                // A blank served label must not leave an unlabelled
                // submit button on a real ERP write.
                Text(summary.submitLabel.trim().ifEmpty { "Confirm registration" })
            }
        },
        dismissButton = {
            OutlinedButton(
                onClick = onDismiss,
                enabled = !submitting,
                modifier = Modifier.testTag("exams.improvement_cancel"),
            ) {
                Text("Cancel")
            }
        },
    )
}

/** Student-facing line for a terminal outcome. */
fun improvementExamOutcomeText(outcome: ImprovementExamOutcomeUi): String = when (outcome) {
    ImprovementExamOutcomeUi.Registered -> "Registered on the ERP."
    ImprovementExamOutcomeUi.AlreadyRegistered -> "The ERP says you are already registered."
    // Blank guidance must not strand the student on an empty line:
    // payment is completed on the ERP portal, never in the app. When
    // the POST already went out, say so — otherwise the student can
    // read this as "not registered" and register a second time.
    is ImprovementExamOutcomeUi.PaymentRequired -> outcome.guidance.trim().ifEmpty {
        if (outcome.postSent) {
            "Your registration was sent, but the ERP requires a fee/payment step. " +
                "Complete it on the ERP portal — payment is never taken in the app, " +
                "and don't submit the registration again."
        } else {
            "The ERP requires a fee/payment step before this can be submitted. " +
                "Complete it on the ERP portal — payment is never taken in the app."
        }
    }
    ImprovementExamOutcomeUi.Rejected ->
        "The ERP rejected the registration. Reopen it to see the current form."
    // No cause is claimed: NotSent covers any pre-send refusal, not
    // only a network failure.
    ImprovementExamOutcomeUi.NotSent ->
        "Nothing was sent. Reopen and confirm again to submit."
    ImprovementExamOutcomeUi.OutcomeUnknown ->
        "The registration may have reached the ERP but couldn't be confirmed. " +
            "Check the ERP before trying again — it is never resent automatically."
}
