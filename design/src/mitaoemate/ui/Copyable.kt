package mitaoemate.ui

import androidx.compose.foundation.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import mitaoemate.platform.Platform

@Composable
fun rememberCopy(): (String) -> Unit = { value ->
    if (Platform.actions.copyText("mitaoemate", value)) {
        showToast("Copied", value, tone = ToastTone.Success)
    } else {
        showToast("Couldn't copy", "Please try again.", tone = ToastTone.Error)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun Modifier.copyable(value: String, onTap: (() -> Unit)? = null): Modifier {
    val copy = rememberCopy()
    val haptics = rememberHaptics()
    return combinedClickable(onClick = { onTap?.invoke() }, onLongClick = {
        haptics.longPress()
        copy(value)
    })
}
