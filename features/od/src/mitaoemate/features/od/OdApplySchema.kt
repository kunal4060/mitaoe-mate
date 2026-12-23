package mitaoemate.features.od

/**
 * OD Apply form schema as discovered from the served ERP form
 * (Rust: `erp-client/src/od_apply.rs`). The form was captured whole
 * from the real ERP on 22 Dec 2026 (docs/WRITE-FORM-CAPTURE-22DEC.md):
 * Session (dropdown, current session preset), OD / Leave Type
 * (Normal OD | Special OD), OD Leave Type (Seek Leave |
 * Event/Sports | Family Function/Rituals), OD Event (dropdown,
 * options empty), From Date / To Date (dd/mm/yyyy), Reason (text),
 * Upload Document (file, not required); Submit | Cancel, no record
 * table. Nothing here hardcodes that list: the screen renders
 * whatever schema discovery returns and values map back by the
 * discovered field name only, so a changed ERP form is served
 * verbatim. The captured shape is pinned by a fixture test
 * (OdApplyFormTest.capturedFormIsBlockedByEmptyOdEventOptions): with
 * OD Event required and option-less, submit stays
 * BlockedUnknownRequired naming it — the honest state until the ERP
 * serves options. Real submit additionally stays behind
 * [OD_APPLY_ENABLED] (off) until Kunal's test order.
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
            if (!required) return false
            // Mirrors the Rust rule exactly: read-only exempts only a
            // field the app can faithfully re-send as served. An
            // unsupported (e.g. captcha/payment) or option-less
            // required field blocks even read-only — e.g. OD Event
            // served disabled with empty options must still block
            // loudly, never reach Ready and fail only at submit.
            return when (kind) {
                OdFieldKind.Unsupported -> true
                OdFieldKind.Select, OdFieldKind.MultiSelect, OdFieldKind.Radio ->
                    options.all { it.value.isEmpty() } ||
                        (label.isNullOrBlank() && !readOnly)
                // All-empty option values render no chips, so the field
                // could never be filled: unknown, not merely missing.
                // (Fail-closed divergence from the Rust mirror, which
                // only checks options.isEmpty() here.)
                OdFieldKind.CheckboxGroup ->
                    options.all { it.value.isEmpty() } ||
                        (label.isNullOrBlank() && !readOnly)
                else -> label.isNullOrBlank() && !readOnly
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
        get() =
            // A schema with no fields at all is a discovery failure
            // (the Rust discovery refuses it as a layout error), not a
            // form that is Ready to submit empty: block loudly.
            if (fields.isEmpty()) {
                listOf("the form fields")
            } else {
                fields.filter { it.isUnknownRequired }.map { it.displayLabel }
            }

    val hasAttachment: Boolean get() = fields.any { it.kind == OdFieldKind.File }
}

/**
 * Attachment picks that count: a blank picked name is no pick. Without
 * this, a host reporting "" for a cancelled/failed pick would satisfy
 * a required document field and submit with nothing attached.
 */
internal fun pickedAttachmentNames(names: Map<String, String>): Map<String, String> =
    names.filterValues { it.isNotBlank() }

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
                // An explicit unchecked state wins over the served
                // prefill: unchecking a prefilled required checkbox
                // must block again, not stay Ready on the prefill.
                OdFieldKind.Checkbox ->
                    if (field.name in checked) {
                        checked[field.name] != true
                    } else {
                        field.prefilled == null
                    }
                OdFieldKind.File -> field.name !in attachments
                // A choice counts only if it is still one of the served
                // options: a stale prefilled value the form no longer
                // offers would pass here, show no chip selected, and
                // only fail in the Rust submit validation. An explicit
                // blank entry is the student clearing the field, so it
                // overrides any prefilled choices.
                OdFieldKind.Select, OdFieldKind.Radio -> {
                    val chosen = values[field.name] ?: field.prefilled
                    chosen.isNullOrBlank() ||
                        field.options.none { it.value == chosen }
                }
                OdFieldKind.MultiSelect, OdFieldKind.CheckboxGroup -> {
                    val choices = if (field.name in values) {
                        listOfNotNull(values[field.name]?.takeIf { it.isNotBlank() })
                    } else {
                        field.prefilledChoices
                    }
                    choices.isEmpty() ||
                        choices.any { choice -> field.options.none { it.value == choice } }
                }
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
