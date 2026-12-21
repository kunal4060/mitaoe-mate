package mitaoemate.ui

import mitaoemate.platform.Platform

fun copyText(label: String, text: String): Boolean {
    val ok = Platform.actions.copyText(label, text)
    if (!ok) showToast("Couldn't copy", "Please try again.", tone = ToastTone.Error)
    return ok
}

fun canNotify(): Boolean = Platform.actions.canNotify()
