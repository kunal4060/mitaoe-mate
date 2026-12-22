package mitaoemate.features.od

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Paperclip
import com.composables.icons.lucide.TriangleAlert
import mitaoemate.ui.AppSwitch
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Button
import mitaoemate.ui.Callout
import mitaoemate.ui.ChoiceChip
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space

/**
 * OD Apply form screen (seam): renders the fields of the
 * [OdApplyFormSchema] discovered from the served ERP form — never a
 * hardcoded field list — and hands the filled values to [onSubmit]
 * only after the student reviews the summary and taps Confirm.
 * That confirm tap is the one user confirmation the Rust submit
 * gate turns into exactly one POST; while [submitting], every
 * control that could send again is disabled.
 *
 * Demo mode renders the same form with submit disabled and labelled
 * ([OD_DEMO_SUBMIT_LABEL]): a demo account can look, never file.
 * A required field the app does not understand yet blocks submit
 * with the field named, in demo and real mode alike.
 *
 * The attachment picker is host-owned: [onPickAttachment] opens it
 * for a file field and the host reports the picked name back in
 * [attachmentNames]. Without a picker the file row renders disabled
 * and a required attachment keeps submit in MissingRequired —
 * honestly blocked, never silently dropped.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun OdApplyFormScreen(
    schema: OdApplyFormSchema,
    demoMode: Boolean,
    submitting: Boolean = false,
    attachmentNames: Map<String, String> = emptyMap(),
    onPickAttachment: ((fieldName: String) -> Unit)? = null,
    onSubmit: (values: Map<String, String>, checked: Map<String, Boolean>) -> Unit,
) {
    val tones = AppTheme.tones
    var values by remember(schema.formId) {
        mutableStateOf(
            schema.fields.mapNotNull { field ->
                field.prefilled?.let { field.name to it }
            }.toMap(),
        )
    }
    var checked by remember(schema.formId) {
        mutableStateOf(
            schema.fields
                .filter { it.kind == OdFieldKind.Checkbox }
                .associate { it.name to (it.prefilled != null) },
        )
    }
    var reviewing by remember(schema.formId) { mutableStateOf(false) }
    val state = odApplySubmitState(
        schema = schema,
        values = values,
        checked = checked,
        attachments = attachmentNames.keys,
        demoMode = demoMode,
        submitting = submitting,
    )
    val editable = !demoMode && !submitting && !reviewing

    LazyColumn(
        Modifier.fillMaxSize().testTag("od.apply.form"),
        contentPadding = PaddingValues(
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
    ) {
        if (demoMode) item("od.apply.demo_label") {
            DemoDataLabel(
                Modifier.padding(start = Space.lg, end = Space.lg, top = Space.xs, bottom = Space.xs),
            )
        }
        val unknown = schema.unknownRequiredFields
        if (unknown.isNotEmpty()) item("od.apply.unknown_required") {
            Callout(
                Lucide.TriangleAlert,
                tones.warning,
                "The ERP form asks for ${unknown.joinToString(", ")}, which the app " +
                    "doesn't understand yet. Submitting is blocked so a wrong " +
                    "application is never filed — apply on the ERP portal for now.",
                Modifier.padding(horizontal = Space.lg, vertical = Space.sm)
                    .testTag("od.apply.unknown_required"),
                title = "Can't submit from the app yet",
            )
        }
        item("od.apply.fields") {
            ListGroup(
                "Apply for OD",
                footer = "Fields and options are exactly as the ERP form serves them.",
            ) {
                schema.fields.forEach { field ->
                    OdApplyFieldRow(
                        field = field,
                        value = values[field.name] ?: "",
                        checked = checked[field.name] == true,
                        attachmentName = attachmentNames[field.name],
                        editable = editable && !field.readOnly,
                        onValueChange = { next ->
                            values = values + (field.name to next)
                        },
                        onCheckedChange = { next ->
                            checked = checked + (field.name to next)
                        },
                        onPickAttachment = onPickAttachment,
                    )
                }
            }
        }
        if (reviewing) item("od.apply.review") {
            ListGroup(
                "Review before submitting",
                footer = "This is sent to the ERP exactly as shown, once. " +
                    "If the result can't be confirmed, check your OD records " +
                    "in the ERP before submitting again.",
            ) {
                schema.fields
                    .filter { it.kind != OdFieldKind.Unsupported }
                    .forEach { field ->
                        GroupItem(
                            field.displayLabel,
                            "od.apply.review.${field.name}",
                            supporting = reviewValue(field, values, checked, attachmentNames),
                        )
                    }
            }
        }
        item("od.apply.submit") {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm),
                verticalArrangement = Arrangement.spacedBy(Space.sm),
            ) {
                when (state) {
                    OdApplySubmitState.DemoDisabled -> Button(
                        onPress = null,
                        modifier = Modifier.fillMaxWidth().testTag("od.apply.submit"),
                    ) { Text(OD_DEMO_SUBMIT_LABEL) }
                    OdApplySubmitState.Submitting -> Button(
                        onPress = null,
                        modifier = Modifier.fillMaxWidth().testTag("od.apply.submit"),
                    ) { Text("Submitting…") }
                    is OdApplySubmitState.BlockedUnknownRequired -> Button(
                        onPress = null,
                        modifier = Modifier.fillMaxWidth().testTag("od.apply.submit"),
                    ) { Text("Submit blocked — unsupported field") }
                    is OdApplySubmitState.MissingRequired -> {
                        Text(
                            "Still needed: ${state.fields.joinToString(", ")}",
                            style = MaterialTheme.typography.bodySmall,
                            color = tones.warning.onSubtle,
                            modifier = Modifier.testTag("od.apply.missing"),
                        )
                        Button(
                            onPress = null,
                            modifier = Modifier.fillMaxWidth().testTag("od.apply.submit"),
                        ) { Text(schema.submitLabel ?: "Submit") }
                    }
                    OdApplySubmitState.Ready -> if (reviewing) {
                        Button(
                            onPress = { onSubmit(values, checked) },
                            modifier = Modifier.fillMaxWidth().testTag("od.apply.confirm"),
                        ) { Text("Confirm and submit") }
                        Button(
                            onPress = { reviewing = false },
                            modifier = Modifier.fillMaxWidth().testTag("od.apply.back"),
                        ) { Text("Back to editing") }
                    } else {
                        Button(
                            onPress = { reviewing = true },
                            modifier = Modifier.fillMaxWidth().testTag("od.apply.submit"),
                        ) { Text(schema.submitLabel ?: "Submit") }
                    }
                }
            }
        }
    }
}

private fun reviewValue(
    field: OdFormFieldSchema,
    values: Map<String, String>,
    checked: Map<String, Boolean>,
    attachmentNames: Map<String, String>,
): String = when (field.kind) {
    OdFieldKind.Checkbox -> if (checked[field.name] == true) "Yes" else "No"
    OdFieldKind.File -> attachmentNames[field.name] ?: "No attachment"
    OdFieldKind.Select, OdFieldKind.Radio -> {
        val chosen = values[field.name] ?: field.prefilled
        field.options.firstOrNull { it.value == chosen }?.label
            ?: chosen?.takeIf { it.isNotBlank() }
            ?: "Not chosen"
    }
    else -> (values[field.name] ?: field.prefilled)?.takeIf { it.isNotBlank() } ?: "—"
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun OdApplyFieldRow(
    field: OdFormFieldSchema,
    value: String,
    checked: Boolean,
    attachmentName: String?,
    editable: Boolean,
    onValueChange: (String) -> Unit,
    onCheckedChange: (Boolean) -> Unit,
    onPickAttachment: ((fieldName: String) -> Unit)?,
) {
    val label = field.displayLabel + if (field.required) " *" else ""
    when (field.kind) {
        OdFieldKind.Unsupported -> GroupItem(
            label,
            "od.apply.field.${field.name}",
            Lucide.TriangleAlert,
            supporting = "This field isn't supported in the app yet",
            enabled = false,
        )
        OdFieldKind.Checkbox -> GroupItem(
            label,
            "od.apply.field.${field.name}",
            supporting = field.options.firstOrNull()?.label,
            trailing = {
                AppSwitch(
                    checked = checked,
                    onCheckedChange = if (editable) onCheckedChange else null,
                    enabled = editable,
                )
            },
        )
        OdFieldKind.File -> GroupItem(
            label,
            "od.apply.field.${field.name}",
            Lucide.Paperclip,
            supporting = attachmentName
                ?: if (onPickAttachment == null) {
                    "Attachment picker isn't wired yet"
                } else {
                    "No attachment chosen"
                },
            enabled = editable && onPickAttachment != null,
            onClick = if (editable && onPickAttachment != null) {
                { onPickAttachment(field.name) }
            } else {
                null
            },
        )
        OdFieldKind.Select, OdFieldKind.Radio,
        OdFieldKind.MultiSelect, OdFieldKind.CheckboxGroup -> {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm)
                    .testTag("od.apply.field.${field.name}"),
                verticalArrangement = Arrangement.spacedBy(Space.xs),
            ) {
                Text(label, style = MaterialTheme.typography.bodyMedium)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(Space.xs),
                    verticalArrangement = Arrangement.spacedBy(Space.xs),
                ) {
                    field.options
                        .filter { it.value.isNotEmpty() }
                        .forEach { option ->
                            ChoiceChip(
                                selected = value == option.value,
                                onClick = { if (editable) onValueChange(option.value) },
                                label = option.label,
                                enabled = editable,
                            )
                        }
                }
            }
        }
        else -> Column(
            Modifier.fillMaxWidth().padding(horizontal = Space.lg, vertical = Space.sm),
        ) {
            OutlinedTextField(
                value = value,
                onValueChange = { next ->
                    if (editable) {
                        onValueChange(
                            field.maxLength?.let { next.take(it) } ?: next,
                        )
                    }
                },
                modifier = Modifier.fillMaxWidth().testTag("od.apply.field.${field.name}"),
                enabled = editable,
                readOnly = field.readOnly,
                singleLine = field.kind != OdFieldKind.TextArea,
                minLines = if (field.kind == OdFieldKind.TextArea) 3 else 1,
                label = { Text(label) },
                placeholder = field.placeholder?.let { hint -> { Text(hint) } },
                keyboardOptions = KeyboardOptions(
                    keyboardType = when (field.kind) {
                        OdFieldKind.Number -> KeyboardType.Number
                        OdFieldKind.Email -> KeyboardType.Email
                        OdFieldKind.Tel -> KeyboardType.Phone
                        OdFieldKind.Url -> KeyboardType.Uri
                        else -> KeyboardType.Text
                    },
                ),
            )
            if (field.kind == OdFieldKind.Date || field.kind == OdFieldKind.DateTimeLocal) {
                Text(
                    "Use the date format the ERP form expects.",
                    style = MaterialTheme.typography.bodySmall,
                    color = AppTheme.tones.accentTone.onSubtle,
                    modifier = Modifier.padding(top = 4.dp),
                )
            }
        }
    }
}
