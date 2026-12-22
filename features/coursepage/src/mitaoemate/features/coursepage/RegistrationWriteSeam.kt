package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import mitaoemate.ui.Button
import mitaoemate.ui.ButtonVariant
import mitaoemate.ui.Space

/**
 * Elective + course registration write seam — UI half of the strictest gate in the app
 * (Kunal, 22 Dec 2026: submit asli ho, payment kabhi nahi, asli submit test me nahi).
 *
 * The Rust seam (`rust/erp-client/src/registration.rs`) owns discovery, the mandatory
 * confirmation summary, the one-confirmation-one-POST permit and the unknown-outcome
 * terminal state. This file owns only what the student sees, and its rules mirror the
 * Rust gate exactly:
 *
 * - [REGISTRATION_WRITE_ENABLED] is OFF and the demo account can never submit: the row
 *   renders disabled with the reason, never a live button. Flip the flag only together
 *   with the captured real form (docs/REGISTRATION-WRITE-CAPTURE.md), never on its own.
 * - Already-registered / closed forms offer no submit at all — not a disabled button,
 *   no button ([registrationSubmitOffer]).
 * - The confirmation summary screen is mandatory: selected, already-registered and
 *   dropped options are separate labelled sections, verbatim as the ERP served them,
 *   and the confirm action exists only on that screen.
 * - Unknown outcome is a blocking warning with no retry affordance anywhere near it
 *   ([RegistrationUnknownOutcomeWarning]); verification is read-only (Course Registered).
 */

/** Registration writes ship dark until the real form is captured. See file doc. */
internal const val REGISTRATION_WRITE_ENABLED = false

/** The two write paths, by their exact served menu labels. */
enum class RegistrationKindUi(val menuLabel: String) {
    Elective("Student Elective Registration"),
    Course("Student Course Registration"),
}

/** Served-form state, mirroring the Rust `RegistrationState`. */
enum class RegistrationFormStateUi { Open, AlreadyRegistered, Closed }

/** One verbatim option line, as the ERP served it; the app never renames it. */
data class RegistrationSummaryLineUi(val label: String, val value: String)

/** The mandatory confirmation summary, mirroring the Rust `RegistrationConfirmationSummary`. */
data class RegistrationSummaryUi(
    val kind: RegistrationKindUi,
    val selected: List<RegistrationSummaryLineUi>,
    val alreadyRegistered: List<RegistrationSummaryLineUi>,
    val droppedInitiallySelected: List<RegistrationSummaryLineUi>,
    val fingerprint: Long,
)

/** Loud, blocking, verbatim — keep in sync with the Rust `UNKNOWN_OUTCOME_WARNING`. */
internal const val REGISTRATION_UNKNOWN_OUTCOME_WARNING =
    "STOP — do not submit again. Your registration may already be recorded in the ERP, " +
        "and submitting again could register the wrong courses. Open Course Registered " +
        "in the ERP (or ask your department) and check what is recorded before doing " +
        "anything else."

/**
 * True only when a submit affordance may exist at all: feature enabled, not the demo
 * account, form open, and a non-empty selection. Already-registered and closed forms
 * return false so the UI renders no button — offering one, even disabled, invites a
 * tap the ERP state has already answered.
 */
internal fun registrationSubmitOffer(
    state: RegistrationFormStateUi,
    selectionCount: Int,
    demoAccount: Boolean,
    writeEnabled: Boolean = REGISTRATION_WRITE_ENABLED,
): Boolean =
    writeEnabled && !demoAccount && state == RegistrationFormStateUi.Open && selectionCount > 0

/** Why the registration row is inert, in the student's words; null when it may act. */
internal fun registrationUnavailableReason(
    state: RegistrationFormStateUi,
    demoAccount: Boolean,
    writeEnabled: Boolean = REGISTRATION_WRITE_ENABLED,
): String? = when {
    demoAccount -> "Registration is not available on the demo account."
    !writeEnabled -> "Registration from the app is not switched on yet. Use the ERP portal."
    state == RegistrationFormStateUi.AlreadyRegistered ->
        "Already registered in the ERP — nothing to submit."
    state == RegistrationFormStateUi.Closed -> "Registration is not open in the ERP right now."
    else -> null
}

/**
 * The mandatory confirmation screen. [onConfirm] receives the summary fingerprint the
 * student actually saw; the Rust gate refuses any mismatch. The confirm button exists
 * only here, only for an open form with a selection, and only when writes are enabled
 * for a non-demo account — otherwise the summary is read-only information.
 */
@Composable
fun RegistrationConfirmationScreen(
    summary: RegistrationSummaryUi,
    state: RegistrationFormStateUi,
    demoAccount: Boolean,
    onConfirm: (Long) -> Unit,
    onBack: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.fillMaxWidth().padding(Space.md).testTag("registration.confirm"),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Text(
            "Confirm ${summary.kind.menuLabel}",
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            "Check every line. This submits exactly this selection to the ERP, once. " +
                "There is no undo in the app.",
            style = MaterialTheme.typography.bodyMedium,
        )
        RegistrationSummarySection("You are registering", summary.selected)
        if (summary.alreadyRegistered.isNotEmpty()) {
            RegistrationSummarySection(
                "Already registered — this submit cannot change these",
                summary.alreadyRegistered,
            )
        }
        if (summary.droppedInitiallySelected.isNotEmpty()) {
            RegistrationSummarySection(
                "Served pre-selected, but NOT in your selection — these will be dropped",
                summary.droppedInitiallySelected,
            )
        }
        val reason = registrationUnavailableReason(state, demoAccount)
        if (reason != null) {
            Text(reason, style = MaterialTheme.typography.bodyMedium)
        }
        if (registrationSubmitOffer(state, summary.selected.size, demoAccount)) {
            Button(
                onPress = { onConfirm(summary.fingerprint) },
                modifier = Modifier.fillMaxWidth().testTag("registration.confirm.submit"),
                variant = ButtonVariant.Danger,
            ) { Text("Submit registration once") }
        }
        Button(
            onPress = onBack,
            modifier = Modifier.fillMaxWidth().testTag("registration.confirm.back"),
            variant = ButtonVariant.Outline,
        ) { Text("Back — do not submit") }
    }
}

@Composable
private fun RegistrationSummarySection(title: String, lines: List<RegistrationSummaryLineUi>) {
    Column(verticalArrangement = Arrangement.spacedBy(Space.xs)) {
        Text(title, style = MaterialTheme.typography.titleSmall)
        lines.forEach { line ->
            // Verbatim ERP label + value; never renamed, translated or judged.
            Text("• ${line.label} (${line.value})", style = MaterialTheme.typography.bodyMedium)
        }
    }
}

/**
 * Blocking unknown-outcome state. Deliberately takes no retry callback: there is no
 * retry to offer. The only way forward is read-only verification in the ERP.
 */
@Composable
fun RegistrationUnknownOutcomeWarning(
    onCheckCourseRegistered: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier.fillMaxWidth().padding(Space.md).testTag("registration.unknown"),
        verticalArrangement = Arrangement.spacedBy(Space.sm),
    ) {
        Text("Registration outcome unknown", style = MaterialTheme.typography.titleLarge)
        Text(REGISTRATION_UNKNOWN_OUTCOME_WARNING, style = MaterialTheme.typography.bodyMedium)
        Button(
            onPress = onCheckCourseRegistered,
            modifier = Modifier.fillMaxWidth().testTag("registration.unknown.check"),
            variant = ButtonVariant.Primary,
        ) { Text("Check Course Registered") }
    }
}
