package mitaoemate.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp

@Composable
fun TextDialog(
    title: String,
    note: String,
    current: String,
    number: Boolean,
    check: (String) -> Boolean,
    onDismiss: () -> Unit,
    onDefault: () -> Unit,
    onSave: (String) -> Unit,
) {
    // Keyed by current: reusing this dialog for another row must not show the last row's text.
    val text = remember(current) { TextFieldState(current) }
    val value = text.text.toString().trim()
    val valid = check(value)
    // One outcome per dialog: a double-tap on Save (or Save then Default before
    // the dismiss recomposes) wrote the tunable twice, the second write racing
    // the first on the settings writer.
    var done by remember(title, current) { mutableStateOf(false) }
    fun finish(run: () -> Unit) {
        if (!done) {
            done = true
            run()
            onDismiss()
        }
    }
    AppDialog(
        onDismiss,
        title,
        "Save",
        { finish { onSave(value) } },
        confirmEnabled = valid,
        confirmTag = "dev.edit.save",
        extra = {
            TextButton({ finish(onDefault) }, Modifier.testTag("dev.edit.default")) { Text("Default") }
        },
    ) {
        Text(note)
        OutlinedTextField(
            text,
            Modifier.padding(top = 12.dp).testTag("dev.edit.field"),
            // The field's own label, not just the dialog title above it.
            label = { Text(title) },
            isError = !valid,
            keyboardOptions = KeyboardOptions(keyboardType = if (number) KeyboardType.Number else KeyboardType.Uri),
            lineLimits = TextFieldLineLimits.SingleLine,
        )
    }
}
