package mitaoemate.ui

import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.ImagePlus
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Trash2
import kotlinx.coroutines.launch
import mitaoemate.data.Settings
import mitaoemate.data.attempt
import mitaoemate.observability.Log
import mitaoemate.observability.flow

/**
 * Avatar change menu. [erpPhoto] is the student's own ERP photo (base64)
 * when sync has fetched it live through the origin-pinned session —
 * the src it came from is never stored (see
 * `erp_proto::types::PhotoPattern`); only the decoded bytes land in
 * the app-private avatar file, under [AvatarPhoto]'s size/decode caps.
 * Absent photo => no ERP item and the initials placeholder stands.
 * Demo preview refuses every change (see below), so no real photo can
 * be written over — or read as — the demo account's.
 */
@Composable
fun AvatarMenu(expanded: Boolean, onDismiss: () -> Unit, erpPhoto: String? = null) {
    val scope = rememberCoroutineScope()
    // A save still decoding: "Remove photo" stays offered so it can cancel the
    // in-flight change (remove bumps the generation, the stale commit drops).
    var changingToken by remember { mutableStateOf<Long?>(null) }
    val pickPhoto = rememberAvatarPicker { saveAvatar ->
        if (saveAvatar == null) {
            scope.launch { flow("profile.photo.pick") { id -> Log.info("ui.profile", "photo pick cancelled", id) } }
        } else if (AvatarPhoto.isDemoPreview()) {
            // Demo preview entered while the picker was open: refuse before
            // beginChange, whose generation bump would cancel a real pick
            // still decoding underneath (commit would refuse this anyway).
            showToast("Photo can't be changed in demo preview", "Leave demo preview to change it.", tone = ToastTone.Error)
        } else {
            val token = AvatarPhoto.beginChange()
            changingToken = token
            scope.launch {
                try {
                    attempt {
                        flow("profile.photo.pick") { id ->
                            saveAvatar(token)
                            Log.info("ui.profile", "photo set", id)
                        }
                    }.onFailure { showToast("Couldn't use that photo", "Try another image.", tone = ToastTone.Error) }
                } finally {
                    if (changingToken == token) changingToken = null
                }
            }
        }
    }
    val saveErpPhoto = rememberSaveErpAvatar()
    DropdownMenu(expanded, onDismiss, Modifier.testTag("avatar.menu")) {
        if (AvatarPhoto.isDemoPreview()) {
            // Every change is refused in demo preview (it would overwrite the
            // saved student's photo underneath): say so up front instead of
            // offering pick/remove and failing with a toast after the decode.
            DropdownMenuItem(
                text = { Text("Photo can't be changed in demo preview") },
                onClick = {},
                enabled = false,
                modifier = Modifier.testTag("avatar.demo_preview"),
            )
            return@DropdownMenu
        }
        DropdownMenuItem(
            text = { Text("Choose photo") },
            onClick = {
                onDismiss()
                pickPhoto()
            },
            leadingIcon = { Icon(Lucide.ImagePlus, null) },
            modifier = Modifier.testTag("avatar.choose"),
        )
        if (!erpPhoto.isNullOrBlank()) {
            DropdownMenuItem(
                text = { Text("Use ERP photo") },
                onClick = {
                    onDismiss()
                    // As in the pick callback: no generation bump in demo
                    // preview, even if it was entered after the menu opened.
                    if (AvatarPhoto.isDemoPreview()) {
                        showToast("Photo can't be changed in demo preview", "Leave demo preview to change it.", tone = ToastTone.Error)
                        return@DropdownMenuItem
                    }
                    val token = AvatarPhoto.beginChange()
                    changingToken = token
                    scope.launch {
                        try {
                            attempt {
                                flow("profile.photo.erp") { id ->
                                    saveErpPhoto(erpPhoto, token)
                                    Log.info("ui.profile", "photo set from ERP", id)
                                }
                            }.onFailure { showToast("Couldn't use the ERP photo", "Choose one instead.", tone = ToastTone.Error) }
                        } finally {
                            if (changingToken == token) changingToken = null
                        }
                    }
                },
                leadingIcon = { Icon(Lucide.IdCard, null) },
                modifier = Modifier.testTag("avatar.erp"),
            )
        }
        if (Settings.current.avatarPath != null || changingToken != null) {
            DropdownMenuItem(
                text = { Text("Remove photo") },
                onClick = {
                    onDismiss()
                    // Remove bumps the generation, cancelling any in-flight
                    // change either way: its token no longer marks a change
                    // this item could cancel, so keeping it re-offered
                    // "Remove photo" for a photo that was already gone
                    // (and, if the remove failed, for a pick already lost).
                    changingToken = null
                    scope.launch {
                        attempt {
                            flow("profile.photo.remove") { id ->
                                AvatarPhoto.remove()
                                Log.info("ui.profile", "photo removed", id)
                            }
                        }.onFailure { showToast("Couldn't remove the photo", "Try again.", tone = ToastTone.Error) }
                    }
                },
                leadingIcon = { Icon(Lucide.Trash2, null) },
                modifier = Modifier.testTag("avatar.remove"),
            )
        }
    }
}
