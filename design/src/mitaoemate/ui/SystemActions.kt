package mitaoemate.ui

import mitaoemate.platform.Platform

fun copyText(label: String, text: String): Boolean {
    // Mirror Copyable's guard: copying blank text clobbers whatever was on
    // the clipboard with nothing, and reporting success for it is a lie.
    if (text.isBlank()) {
        showToast("Couldn't copy", "Nothing to copy.", tone = ToastTone.Error)
        return false
    }
    val ok = Platform.actions.copyText(label, text)
    if (!ok) showToast("Couldn't copy", "Please try again.", tone = ToastTone.Error)
    return ok
}

fun canNotify(): Boolean = Platform.actions.canNotify()
