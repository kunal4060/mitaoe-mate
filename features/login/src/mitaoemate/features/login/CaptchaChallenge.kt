package mitaoemate.features.login

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp
import mitaoemate.ui.appStrings

/**
 * Real ERP login gate — OPEN for the manual-captcha flow (Kunal's
 * order, 23 Dec 2026: complete app on the wiring-real-erp branch, the
 * student types the captcha himself, auto-captcha later).
 *
 * The full manual flow is wired behind this gate, unified on the core
 * session owner: username/password fields then a manual-captcha step
 * on [LoginScreen], [FfiLoginFlowGateway] over the core login exports
 * (`fetchLoginChallenge` / `refreshLoginCaptcha` / `submitLogin` in
 * `rust/mmate-ffi/src/account.rs`) driving the MasterSoft `erp-client`
 * login dance (form discovered as served, one attempt-gate permit =
 * one POST, submission only on the student's tap, no retry at any
 * layer). The core holds the pending session, installs and saves it
 * on success (including the `AlreadySignedIn` fetch arm), persists
 * the attempt gate's budget/cooldown, and moves the shell on through
 * its phase transition — the standalone `ErpLoginFlow` exports are no
 * longer used by Kotlin. The shell's old demo-only fail-closed gate
 * is lifted in the same change (App.kt renders a real account; the
 * demo account stays labelled demo, and the two namespaces never
 * cross — see DemoGate.kt), login failures reach the UI at the
 * granularity the core expresses (captcha wrong / cooldown / lockout
 * are distinct messages — see [LoginFailureKind]), and the real-login
 * copy is EN/HI/MR (LoginStrings.kt).
 *
 * Auto-captcha is still NOT used: no real captcha sample has been
 * captured (format/length/charset unknown), the classifier is
 * uncalibrated (`AUTO_CAPTCHA_CALIBRATED` stays false in Rust and
 * Kotlin), the core's solver declines, and the gateway maps any auto
 * outcome to manual — every challenge is typed by the student, and
 * the manual field is always present and always editable. Flipping
 * auto-captcha additionally needs consented labelled samples meeting
 * the calibration bar (docs/CAPTCHA-AUTO-SOLVE-PREP.md §5) — separate
 * from, and after, this gate. The first live verification is the
 * student's own consented sign-in; nothing here submits, retries, or
 * replays credentials by itself, and there is no payment anywhere in
 * this flow (fees stay read-only).
 */
internal const val REAL_ERP_LOGIN_ENABLED = true

/** Mirrors the Rust `ChallengeOutcome` / `ManualReason` states the UI renders. */
internal sealed interface CaptchaAutoStatus {
    /** Challenge shown, solver has not run yet. */
    data object NotTried : CaptchaAutoStatus

    /** Solver is reading the image on-device. */
    data object Checking : CaptchaAutoStatus

    /** Solver pre-filled the field; the student reviews/edits, then submits. */
    data object AutoFilled : CaptchaAutoStatus

    /** Student edited the pre-fill; it is now a manual answer. */
    data object Edited : CaptchaAutoStatus

    /** Solver declined / low confidence / uncalibrated: student types it. */
    data object ManualRequired : CaptchaAutoStatus
}

/**
 * Captcha challenge field: image, auto-fill status, and the manual answer
 * field that is always present and always editable (manual fallback is never
 * removed). This composable never submits anything and never sees the
 * username or password; the caller owns the answer state and the one
 * user-initiated submit through the attempt gate.
 *
 * Copy is EN/HI/MR from LoginStrings.kt, keyed by the app language.
 */
@Composable
internal fun CaptchaChallengeField(
    image: ImageBitmap?,
    answer: String,
    onAnswerChange: (String) -> Unit,
    autoStatus: CaptchaAutoStatus,
    onRefresh: () -> Unit,
    // The caller's step-focus requester for the answer field: the
    // caller moves focus here when the captcha step arrives (the
    // credentials fields just left composition, taking focus with
    // them). This field never requests focus itself, and Done on
    // the keyboard still only dismisses it — no keyboard submit.
    focusRequester: FocusRequester,
    modifier: Modifier = Modifier,
    // False while a fetch/submit is in flight: the refresh button
    // stays composed but disabled (see below), never removed.
    refreshEnabled: Boolean = true,
    // The captcha-scoped login error, if the current failure judged
    // the captcha (see loginErrorFields): carried in this field's
    // semantics so a screen reader focusing the field hears the error
    // with it, not only from the live region below. Failures that
    // judged no field (network, cooldown, …) pass null here and are
    // announced by the live region only.
    captchaError: String? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val strings = loginStrings(appStrings.appLanguage)
    Column(modifier.fillMaxWidth().testTag("login.captcha")) {
        Box(
            Modifier.fillMaxWidth().height(72.dp)
                .background(scheme.surfaceVariant, MaterialTheme.shapes.medium)
                .testTag("login.captcha.image"),
            contentAlignment = Alignment.Center,
        ) {
            if (image != null) {
                // The description names the image and where to type
                // what it shows — never the answer itself, which only
                // the student reading the image can supply. A null
                // description left a screen reader with no stop here
                // at all, so the challenge was invisible to it.
                Image(image, contentDescription = strings.captchaImageDescription, modifier = Modifier.fillMaxHeight())
            } else {
                Text(
                    strings.captchaPlaceholder,
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        // One status node, polite live region: a status change (solver
        // checking, auto-filled, back to manual) is announced instead of
        // only changing silently under the image. The node carries the
        // words itself (the ProblemBanner/ErpSearch pattern), and the
        // per-status test tags are unchanged.
        val status = when (autoStatus) {
            CaptchaAutoStatus.Checking -> strings.captchaChecking to "login.captcha.status.checking"
            CaptchaAutoStatus.AutoFilled -> strings.captchaAutoFilled to "login.captcha.status.autofilled"
            CaptchaAutoStatus.Edited -> strings.captchaEdited to "login.captcha.status.edited"
            CaptchaAutoStatus.ManualRequired -> strings.captchaManual to "login.captcha.status.manual"
            CaptchaAutoStatus.NotTried -> null
        }
        status?.let { (text, tag) ->
            Text(
                text,
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                modifier = Modifier.testTag(tag).semantics {
                    contentDescription = text
                    liveRegion = LiveRegionMode.Polite
                },
            )
        }
        Spacer(Modifier.height(8.dp))
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = answer,
                // Cap pasted input; a captcha answer is a short string. The value
                // is never transformed (no upper-casing): charset/case are
                // uncaptured, and the ERP may be case-sensitive. The cap must
                // not split a surrogate pair: a lone high surrogate at the cap
                // is not a character the student typed or can submit.
                onValueChange = {
                    onAnswerChange(
                        it.take(MAX_CAPTCHA_ANSWER_LENGTH)
                            .let { t -> if (t.lastOrNull()?.isHighSurrogate() == true) t.dropLast(1) else t },
                    )
                },
                modifier = Modifier.weight(1f).focusRequester(focusRequester).testTag("login.captcha.answer")
                    .semantics { if (!captchaError.isNullOrBlank()) error(captchaError) },
                singleLine = true,
                // Visual half of the error association above.
                isError = !captchaError.isNullOrBlank(),
                label = { Text(strings.captchaLabel) },
                // No autocorrect either: it must not "fix" a captcha
                // answer into a dictionary word. Done, not Next: this
                // is the last field of the step, and the sign-in tap
                // below stays the only submit.
                keyboardOptions = KeyboardOptions(
                    capitalization = KeyboardCapitalization.None,
                    autoCorrectEnabled = false,
                    imeAction = ImeAction.Done,
                ),
            )
            // Always composed, disabled while loading/submitting
            // rather than removed: removing the node dropped screen-
            // reader focus (and shifted the row) exactly when the
            // student had just tapped it. A disabled button cannot
            // double-refresh — and the caller's refresh guards the
            // in-flight state again before fetching.
            Spacer(Modifier.width(8.dp))
            TextButton(
                onRefresh,
                Modifier.testTag("login.captcha.refresh")
                    // "New image" alone does not say new image of
                    // what out of visual context; the accessible
                    // label names the captcha it replaces. Merged,
                    // so label and visible text are one button stop,
                    // not a described button plus a stray text stop.
                    .semantics(mergeDescendants = true) {
                        contentDescription = strings.captchaRefreshDescription
                    },
                enabled = refreshEnabled,
            ) {
                Text(strings.captchaNewImage)
            }
        }
    }
}
