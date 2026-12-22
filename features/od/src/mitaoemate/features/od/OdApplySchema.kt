package mitaoemate.features.od

/**
 * OD Apply form schema as discovered from the served ERP form
 * (Rust: `erp-client/src/od_apply.rs`). The real form's fields were
 * never captured, so nothing here names a field: the screen renders
 * whatever schema discovery returns, and values map back by the
 * discovered field name only. Capture checklist:
 * docs/OD-APPLY-CAPTURE-CHECKLIST.md.
 */

/** Control kind of one discovered field, mirroring the Rust schema. */
enum class OdFieldKind {
    Text,
    Date,
    Time,
    DateTimeLocal,
    Number,
    Email,
    Tel,
    Url,
    TextArea,
    Select,
    MultiSelect,
    Radio,
    Checkbox,
    CheckboxGroup,
    File,
    Unsupported,
}

/** One served option: [value] is what ERP receives, [label] what the student sees. */
data class OdFieldOption(
    val value: String,
    val label: String,
)

/** One editable field of the discovered form, as served. */
data class OdFormFieldSchema(
    val name: String,
    val label: String?,
    val kind: OdFieldKind,
    val required: Boolean = false,
    val readOnly: Boolean = false,
    val prefilled: String? = null,
    val prefilledChoices: List<String> = emptyList(),
    val options: List<OdFieldOption> = emptyList(),
    val accept: String? = null,
    val maxLength: Int? = null,
    val placeholder: String? = null,
) {
    /** What the student sees for this field. */
    val displayLabel: String get() = label?.takeIf { it.isNotBlank() } ?: name

    /**
     * A required field the app cannot faithfully render or map.
     * Mirrors the Rust rule: its presence blocks submission loudly,
     * because the form is asking for something the app does not
     * understand yet and submitting around it could file a wrong
     * application.
     */
    val isUnknownRequired: Boolean
        get() {
            if (!required || readOnly) return false
            return when (kind) {
                OdFieldKind.Unsupported -> true
                OdFieldKind.Select, OdFieldKind.MultiSelect, OdFieldKind.Radio ->
                    options.all { it.value.isEmpty() } || label.isNullOrBlank()
                OdFieldKind.CheckboxGroup -> options.isEmpty() || label.isNullOrBlank()
                else -> label.isNullOrBlank()
            }
        }
}

/** The discovered OD form the screen renders. [formId] binds confirmation to this fetch. */
data class OdApplyFormSchema(
    val formId: Long,
    val fields: List<OdFormFieldSchema>,
    val submitLabel: String? = null,
) {
    val unknownRequiredFields: List<String>
        get() = fields.filter { it.isUnknownRequired }.map { it.displayLabel }

    val hasAttachment: Boolean get() = fields.any { it.kind == OdFieldKind.File }
}

/** Demo mode never submits; the disabled button says so in these words. */
internal const val OD_DEMO_SUBMIT_LABEL = "Demo mode — submit disabled"

/** Why the OD submit button is in the state it is in. */
sealed interface OdApplySubmitState {
    /** Demo account: the form renders, submit is disabled and labelled. */
    data object DemoDisabled : OdApplySubmitState

    /** A submit is already in flight; a second tap cannot send again. */
    data object Submitting : OdApplySubmitState

    /** Required fields the app does not understand yet; submit blocked loudly. */
    data class BlockedUnknownRequired(val fields: List<String>) : OdApplySubmitState

    /** Required fields still empty; named so the student can fix them. */
    data class MissingRequired(val fields: List<String>) : OdApplySubmitState

    /** Everything required is filled; the review/confirm step may open. */
    data object Ready : OdApplySubmitState
}

/**
 * Submit state for [schema] with the student's current [values]
 * (discovered field name to entered text/choice; checkbox state in
 * [checked], attachment presence in [attachments]). Pure and
 * fail-closed in the same order the Rust submit path refuses:
 * demo, in-flight, unknown-required, missing-required, ready.
 */
internal fun odApplySubmitState(
    schema: OdApplyFormSchema,
    values: Map<String, String>,
    checked: Map<String, Boolean> = emptyMap(),
    attachments: Set<String> = emptySet(),
    demoMode: Boolean,
    submitting: Boolean = false,
): OdApplySubmitState {
    if (demoMode) return OdApplySubmitState.DemoDisabled
    if (submitting) return OdApplySubmitState.Submitting
    val unknown = schema.unknownRequiredFields
    if (unknown.isNotEmpty()) return OdApplySubmitState.BlockedUnknownRequired(unknown)
    val missing = schema.fields
        .filter { it.required && !it.readOnly }
        .filter { field ->
            when (field.kind) {
                OdFieldKind.Checkbox -> checked[field.name] != true &&
                    field.prefilled == null
                OdFieldKind.File -> field.name !in attachments
                OdFieldKind.MultiSelect, OdFieldKind.CheckboxGroup ->
                    values[field.name].isNullOrBlank() && field.prefilledChoices.isEmpty()
                else -> (values[field.name] ?: field.prefilled).isNullOrBlank()
            }
        }
        .map { it.displayLabel }
    return if (missing.isEmpty()) {
        OdApplySubmitState.Ready
    } else {
        OdApplySubmitState.MissingRequired(missing)
    }
}
