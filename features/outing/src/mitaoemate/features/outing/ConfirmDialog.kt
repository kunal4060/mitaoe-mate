package mitaoemate.features.outing

import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MapPin
import mitaoemate.ui.AppDialog
import mitaoemate.ui.DialogRows

@Composable
internal fun ConfirmDialog(title: String, rows: List<Pair<String, String>>, onApply: () -> Unit, onEdit: () -> Unit) {
    AppDialog(
        onEdit,
        title,
        confirm = "Apply",
        onConfirm = onApply,
        modifier = Modifier.testTag("outing.confirm"),
        icon = Lucide.MapPin,
        confirmTag = "outing.confirm.apply",
        dismiss = "Edit",
        dismissTag = "outing.confirm.edit",
    ) { DialogRows(rows) }
}
