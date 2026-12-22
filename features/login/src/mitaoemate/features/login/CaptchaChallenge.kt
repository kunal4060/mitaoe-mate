package mitaoemate.features.login

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.unit.dp

/**
 * Real ERP login gate — still CLOSED, deliberately.
 *
 * The full manual flow is now wired behind this gate: username/password/
 * manual-captcha fields on [LoginScreen], [FfiLoginFlowGateway] over the
 * Rust `ErpLoginFlow` FFI exports (`rust/mmate-ffi/src/login.rs`) driving
 * the MasterSoft `erp-client` login dance (form discovered as served, one
 * attempt-gate permit = one POST, submission only on the student's tap),
 * and the shell passing the gateway in. Auto-captcha is not used at all:
 * no real captcha sample has been captured (format/length/charset
 * unknown), the classifier is uncalibrated, the FFI layer hands
 * `erp-client` a solver that always declines, and the gateway maps any
 * auto outcome to manual — every challenge is typed by the student.
 *
 * Flipping this gate to true needs, in order:
 * 1. The legacy ERP path in mmate-core replaced, adopting this flow's
 *    session (cookie jar + menu) into the core account state — today a
 *    successful submit authenticates only the FFI handle, and the shell's
 *    demo gate would still block a non-demo account.
 * 2. The attempt gate's budget/cooldown persisted across process death
 *    by that core owner (today it is process-wide in-memory only).
 * 3. The manual flow verified end-to-end against the real ERP with a
 *    consented account (login mechanics are discovered from the served
 *    form, not yet captured live).
 * 4. EN/HI/MR strings for the real-login copy (inline English today).
 * Auto-captcha additionally needs consented labelled samples meeting the
 * calibration bar (docs/CAPTCHA-AUTO-SOLVE-PREP.md §5) and flipping
 * `AUTO_CAPTCHA_CALIBRATED` in Rust and Kotlin together — separate from,
 * and after, this gate. Until then the screen stays demo-only (P0-1) and
 * this composable is unreachable.
 */
internal const val REAL_ERP_LOGIN_ENABLED = false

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
 * Copy is inline English for now; EN/HI/MR string keys are owed by the
 * branding/i18n owner before the gate above opens.
 */
@Composable
internal fun CaptchaChallengeField(
    image: ImageBitmap?,
    answer: String,
    onAnswerChange: (String) -> Unit,
    autoStatus: CaptchaAutoStatus,
    onRefresh: (() -> Unit)?,
    modifier: Modifier = Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    Column(modifier.fillMaxWidth().testTag("login.captcha")) {
        Box(
            Modifier.fillMaxWidth().height(72.dp)
                .background(scheme.surfaceVariant, MaterialTheme.shapes.medium)
                .testTag("login.captcha.image"),
            contentAlignment = Alignment.Center,
        ) {
            if (image != null) {
                // No content description: describing the image would be the answer.
                Image(image, contentDescription = null, modifier = Modifier.fillMaxHeight())
            } else {
                Text(
                    "Captcha image will appear here",
                    style = MaterialTheme.typography.bodyMedium,
                    color = scheme.onSurfaceVariant,
                )
            }
        }
        Spacer(Modifier.height(8.dp))
        when (autoStatus) {
            CaptchaAutoStatus.Checking -> Text(
                "Reading the captcha on this phone…",
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                modifier = Modifier.testTag("login.captcha.status.checking"),
            )

            CaptchaAutoStatus.AutoFilled -> Text(
                "Auto-filled — check it against the image before signing in. You can edit it.",
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                modifier = Modifier.testTag("login.captcha.status.autofilled"),
            )

            CaptchaAutoStatus.Edited -> Text(
                "Edited — signing in will use exactly what you typed.",
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                modifier = Modifier.testTag("login.captcha.status.edited"),
            )

            CaptchaAutoStatus.ManualRequired -> Text(
                "Type the captcha shown above.",
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                modifier = Modifier.testTag("login.captcha.status.manual"),
            )

            CaptchaAutoStatus.NotTried -> Unit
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
                modifier = Modifier.weight(1f).testTag("login.captcha.answer"),
                singleLine = true,
                label = { Text("Captcha") },
                // No autocorrect either: it must not "fix" a captcha
                // answer into a dictionary word.
                keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false),
            )
            if (onRefresh != null) {
                Spacer(Modifier.width(8.dp))
                TextButton(onRefresh, Modifier.testTag("login.captcha.refresh")) {
                    Text("New image")
                }
            }
        }
    }
}
