package mitaoemate.features.coursepage

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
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
    // Served state before the feature flag: telling an already-registered (or
    // closed-form) student "not switched on yet, use the ERP portal" implies
    // they still need to register there, when the ERP has already answered.
    state == RegistrationFormStateUi.AlreadyRegistered ->
        "Already registered in the ERP — nothing to submit."
    state == RegistrationFormStateUi.Closed -> "Registration is not open in the ERP right now."
    !writeEnabled -> "Registration from the app is not switched on yet. Use the ERP portal."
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
    // One tap, one confirmation: latch on the first press so a double-tap (or a
    // tap while the parent is still submitting) cannot invoke onConfirm twice
    // and race the Rust one-POST permit from two coroutines. Saveable, and
    // bound to the fingerprint it confirmed: plain remember lost the latch on
    // rotation/process recreation mid-submit and re-offered the button, while
    // a restored latch for a *different* summary must not block (or claim) a
    // confirmation the student has not given for it. Stored as text: a Long?
    // is not saveable on every platform this common code runs on.
    var confirmedFor by rememberSaveable { mutableStateOf<String?>(null) }
    val confirmed = confirmedFor == summary.fingerprint.toString()
    // Keyed by fingerprint: a new summary in place must start at its top, not at
    // the previous summary's scroll offset with its first lines already passed.
    val scroll = remember(summary.fingerprint) { ScrollState(0) }
    Column(
        // Scrollable: a long mandatory summary must never push the confirm/back
        // buttons off-screen where they cannot be reached at all.
        modifier.fillMaxWidth().verticalScroll(scroll).padding(Space.md).testTag("registration.confirm"),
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
        if (summary.selected.isEmpty()) {
            // No submit is offered for an empty selection; say so instead of an
            // empty "You are registering" heading with only a Back button.
            Text(
                "Nothing is selected, so there is nothing to submit. Go back and choose first.",
                style = MaterialTheme.typography.bodyMedium,
            )
        } else {
            RegistrationSummarySection("You are registering", summary.selected)
        }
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
            val submit: (() -> Unit)? = if (confirmed) null else {
                {
                    // Re-check inside the lambda, not only at composition: a
                    // second tap dispatched before recomposition disables the
                    // button still holds this lambda, and without the guard it
                    // invoked onConfirm a second time. The snapshot read here
                    // already sees the first tap's latch.
                    if (confirmedFor != summary.fingerprint.toString()) {
                        confirmedFor = summary.fingerprint.toString()
                        onConfirm(summary.fingerprint)
                    }
                }
            }
            Button(
                onPress = submit,
                modifier = Modifier.fillMaxWidth().testTag("registration.confirm.submit"),
                variant = ButtonVariant.Danger,
            ) { Text(if (confirmed) "Submitting…" else "Submit registration once") }
        }
        Button(
            // Disabled once confirmed, as on the OD seam: leaving mid-submit
            // and re-entering composed a fresh latch and offered a second
            // confirmation while the first POST was still in flight. The
            // parent owns the transition out (unknown/success), not Back.
            onPress = if (confirmed) null else onBack,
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
        // Scrollable, as on the confirmation screen: at large font scales the
        // warning must not push the only way forward off-screen.
        modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(Space.md).testTag("registration.unknown"),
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
