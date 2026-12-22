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
 * Kunal activated auto-captcha on 22 Dec 2026 (08:20 IST) and the solver is
 * wired in the Rust login flow (`rust/erp-proto/src/login_flow.rs`: solver
 * tries first once per challenge, manual fallback always, max one auto
 * attempt per login, submission only through the attempt gate on the
 * student's tap). This UI is wired behind this gate for the same reason the
 * solver submits nothing yet: there is no MasterSoft erp-client login dance,
 * and no real captcha sample has been captured (format/length/charset
 * unknown), so the classifier is uncalibrated and every challenge would fall
 * back to manual entry anyway. Flipping this gate needs, in order: captured
 * login mechanics, consented labelled samples meeting the calibration bar
 * (docs/CAPTCHA-AUTO-SOLVE-PREP.md §5), and the manual login flow shipped
 * first. Until then the screen stays demo-only (P0-1) and this composable is
 * unreachable.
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
