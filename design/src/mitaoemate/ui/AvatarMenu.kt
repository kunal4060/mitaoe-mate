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

@Composable
fun AvatarMenu(expanded: Boolean, onDismiss: () -> Unit, vtopPhoto: String? = null) {
    val scope = rememberCoroutineScope()
    val pickPhoto = rememberAvatarPicker { saveAvatar ->
        scope.launch {
            attempt {
                flow("profile.photo.pick") { id ->
                    if (saveAvatar == null) return@flow Log.info("ui.profile", "photo pick cancelled", id)
                    saveAvatar()
                    Log.info("ui.profile", "photo set", id)
                }
            }.onFailure { showToast("Couldn't use that photo", "Try another image.", tone = ToastTone.Error) }
        }
    }
    val saveVtopPhoto = rememberSaveVtopAvatar()
    DropdownMenu(expanded, onDismiss, Modifier.testTag("avatar.menu")) {
        DropdownMenuItem(
            text = { Text("Choose photo") },
            onClick = {
                onDismiss()
                pickPhoto()
            },
            leadingIcon = { Icon(Lucide.ImagePlus, null) },
            modifier = Modifier.testTag("avatar.choose"),
        )
        if (!vtopPhoto.isNullOrEmpty()) {
            DropdownMenuItem(
                text = { Text("Use ERP photo") },
                onClick = {
                    onDismiss()
                    scope.launch {
                        attempt {
                            flow("profile.photo.vtop") { id ->
                                saveVtopPhoto(vtopPhoto)
                                Log.info("ui.profile", "photo set from ERP", id)
                            }
                        }.onFailure { showToast("Couldn't use the ERP photo", "Choose one instead.", tone = ToastTone.Error) }
                    }
                },
                leadingIcon = { Icon(Lucide.IdCard, null) },
                modifier = Modifier.testTag("avatar.vtop"),
            )
        }
        if (Settings.current.avatarPath != null) {
            DropdownMenuItem(
                text = { Text("Remove photo") },
                onClick = {
                    onDismiss()
                    scope.launch { flow("profile.photo.remove") { id -> AvatarPhoto.remove().also { Log.info("ui.profile", "photo removed", id) } } }
                },
                leadingIcon = { Icon(Lucide.Trash2, null) },
                modifier = Modifier.testTag("avatar.remove"),
            )
        }
    }
}
