package mitaoemate.ui

import androidx.compose.foundation.*
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import mitaoemate.platform.PERSONAL_COPY_LABEL
import mitaoemate.platform.Platform

@Composable
fun rememberCopy(): (String) -> Unit = remember { { value: String ->
    // Never echo the copied value in the toast: every caller copies profile
    // data (address, phone, email, registration number, mentor message), and
    // a four-second on-screen repeat is shoulder-surfable long after the tap.
    // The personal label says the same to the clipboard: an address or a
    // mentor message has no email/phone shape for the platform scan to see.
    if (value.isBlank()) {
        showToast("Couldn't copy", "Nothing to copy.", tone = ToastTone.Error)
    } else if (Platform.actions.copyText(PERSONAL_COPY_LABEL, value)) {
        showToast("Copied", "Ready to paste.", tone = ToastTone.Success)
    } else {
        showToast("Couldn't copy", "Please try again.", tone = ToastTone.Error)
    }
} }

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.copyable(value: String, onTap: (() -> Unit)? = null): Modifier {
    val copy = rememberCopy()
    val haptics = rememberHaptics()
    // minimumInteractive inside the clickable: several copyable rows are
    // bare text (~32dp tall), and minimumInteractiveComponentSize only
    // pads the layout — outside the clickable the padded ring was dead
    // space and the tap target stayed text-height. Inside, the clickable
    // bounds are the full 48dp.
    return combinedClickable(
        // With no onTap the click itself copies. It used to do nothing (copy was
        // long-press only, on the theory that an explicit copy button sits beside
        // these rows — true for profile InfoRow, but not for the mentor cabin
        // pill, mentor message bubble or profile FieldRow, which have none).
        // A no-op click left keyboard users with no copy path at all (there is
        // no keyboard long-press) and TalkBack activation doing nothing; now
        // tap, double-tap, Enter and long-press all copy, as RegnoPill's tap
        // already did.
        onClickLabel = if (onTap == null) "Copy" else null,
        onLongClickLabel = "Copy",
        role = Role.Button,
        onClick = { if (onTap != null) onTap() else copy(value) },
        onLongClick = {
            haptics.longPress()
            copy(value)
        },
    ).minimumInteractiveComponentSize()
}
