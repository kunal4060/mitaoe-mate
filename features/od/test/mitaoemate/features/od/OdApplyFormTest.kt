package mitaoemate.features.od

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class OdApplyFormTest {
    // Invented field names: the schema is discovered from the served
    // form, so the fixture names match no hardcoded list.
    private val schema = OdApplyFormSchema(
        formId = 1,
        fields = listOf(
            OdFormFieldSchema(
                name = "f_student",
                label = "Student Name",
                kind = OdFieldKind.Text,
                readOnly = true,
                prefilled = "Mock Student",
            ),
            OdFormFieldSchema(
                name = "f_from",
                label = "From Date",
                kind = OdFieldKind.Date,
                required = true,
            ),
            OdFormFieldSchema(
                name = "f_type",
                label = "OD Type",
                kind = OdFieldKind.Select,
                required = true,
                options = listOf(
                    OdFieldOption("", "Select"),
                    OdFieldOption("COMP", "Competition"),
                    OdFieldOption("WS", "Workshop"),
                ),
            ),
            OdFormFieldSchema(
                name = "f_reason",
                label = "Reason",
                kind = OdFieldKind.TextArea,
                required = true,
            ),
            OdFormFieldSchema(
                name = "f_proof",
                label = "Proof Document",
                kind = OdFieldKind.File,
            ),
        ),
        submitLabel = "Submit",
    )

    private val filled = mapOf(
        "f_from" to "2027-01-09",
        "f_type" to "COMP",
        "f_reason" to "Hackathon finals",
    )

    @Test
    fun demoModeDisablesSubmitWithLabel() {
        assertEquals(
            OdApplySubmitState.DemoDisabled,
            odApplySubmitState(schema, filled, demoMode = true),
        )
        assertTrue(OD_DEMO_SUBMIT_LABEL.contains("submit disabled"))
        // Demo wins even over a blocked form: the label explains why
        // nothing can be sent from this account at all.
        val blocked = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_colour",
                label = "Slot Colour",
                kind = OdFieldKind.Unsupported,
                required = true,
            ),
        )
        assertEquals(
            OdApplySubmitState.DemoDisabled,
            odApplySubmitState(blocked, filled, demoMode = true),
        )
    }

    @Test
    fun unknownRequiredFieldBlocksLoudly() {
        val blocked = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_colour",
                label = "Slot Colour",
                kind = OdFieldKind.Unsupported,
                required = true,
            ),
        )
        assertEquals(listOf("Slot Colour"), blocked.unknownRequiredFields)
        assertEquals(
            OdApplySubmitState.BlockedUnknownRequired(listOf("Slot Colour")),
            odApplySubmitState(blocked, filled, demoMode = false),
        )
        // A required dropdown with no usable options blocks too.
        val emptyDropdown = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_batch",
                label = "Batch",
                kind = OdFieldKind.Select,
                required = true,
                options = listOf(OdFieldOption("", "Select")),
            ),
        )
        assertEquals(listOf("Batch"), emptyDropdown.unknownRequiredFields)
    }

    @Test
    fun readOnlyDoesNotExemptUnsupportedOrOptionlessRequired() {
        // Mirrors the Rust gate: read-only exempts only a field the
        // app can re-send as served. OD Event served disabled with
        // empty options, or a read-only unsupported control, must
        // still block loudly instead of reaching Ready.
        val readOnlyEmptyEvent = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_event",
                label = "OD Event",
                kind = OdFieldKind.Select,
                required = true,
                readOnly = true,
                options = emptyList(),
            ),
        )
        assertEquals(listOf("OD Event"), readOnlyEmptyEvent.unknownRequiredFields)
        assertEquals(
            OdApplySubmitState.BlockedUnknownRequired(listOf("OD Event")),
            odApplySubmitState(readOnlyEmptyEvent, filled, demoMode = false),
        )
        val readOnlyUnsupported = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_captcha",
                label = "Captcha",
                kind = OdFieldKind.Unsupported,
                required = true,
                readOnly = true,
            ),
        )
        assertEquals(listOf("Captcha"), readOnlyUnsupported.unknownRequiredFields)
        // A read-only field the app can re-send as served (blank
        // label, plain text) does not block.
        val readOnlyText = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_session",
                label = null,
                kind = OdFieldKind.Text,
                required = true,
                readOnly = true,
                prefilled = "2026-27",
            ),
        )
        assertEquals(emptyList(), readOnlyText.unknownRequiredFields)
        // No fields at all is a discovery failure, never Ready to
        // submit an empty form.
        val empty = OdApplyFormSchema(formId = 2, fields = emptyList())
        assertEquals(listOf("the form fields"), empty.unknownRequiredFields)
        assertEquals(
            OdApplySubmitState.BlockedUnknownRequired(listOf("the form fields")),
            odApplySubmitState(empty, emptyMap(), demoMode = false),
        )
        // A blank picked attachment name is no pick.
        assertEquals(
            mapOf("f_proof" to "proof.pdf"),
            pickedAttachmentNames(mapOf("f_proof" to "proof.pdf", "f_other" to "  ")),
        )
    }

    @Test
    fun missingRequiredFieldsAreNamed() {
        assertEquals(
            OdApplySubmitState.MissingRequired(listOf("From Date", "OD Type", "Reason")),
            odApplySubmitState(schema, emptyMap(), demoMode = false),
        )
        // A required attachment keeps submit blocked until picked.
        val proofRequired = schema.copy(
            fields = schema.fields.map {
                if (it.name == "f_proof") it.copy(required = true) else it
            },
        )
        assertEquals(
            OdApplySubmitState.MissingRequired(listOf("Proof Document")),
            odApplySubmitState(proofRequired, filled, demoMode = false),
        )
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(
                proofRequired,
                filled,
                attachments = setOf("f_proof"),
                demoMode = false,
            ),
        )
    }

    @Test
    fun explicitUncheckAndStaleChoicesBlockAgain() {
        val withCheckbox = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_declare",
                label = "Declaration",
                kind = OdFieldKind.Checkbox,
                required = true,
                prefilled = "yes",
            ),
        )
        // Prefilled (served checked) counts while untouched...
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(withCheckbox, filled, demoMode = false),
        )
        // ...but the student unchecking it blocks again; the prefill
        // must not keep the form Ready.
        assertEquals(
            OdApplySubmitState.MissingRequired(listOf("Declaration")),
            odApplySubmitState(
                withCheckbox, filled,
                checked = mapOf("f_declare" to false), demoMode = false,
            ),
        )
        // A stale prefilled choice the form no longer offers is not
        // Ready: no chip would show selected and Rust would reject it.
        val stale = schema.copy(
            fields = schema.fields.map {
                if (it.name == "f_type") it.copy(prefilled = "GONE") else it
            },
        )
        assertEquals(
            OdApplySubmitState.MissingRequired(listOf("OD Type")),
            odApplySubmitState(stale, filled - "f_type", demoMode = false),
        )
        // Clearing a prefilled multi-choice (explicit blank) blocks;
        // untouched prefilled choices count only if still offered.
        val multi = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_days",
                label = "Days",
                kind = OdFieldKind.CheckboxGroup,
                required = true,
                prefilledChoices = listOf("MON"),
                options = listOf(OdFieldOption("MON", "Monday")),
            ),
        )
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(multi, filled, demoMode = false),
        )
        assertEquals(
            OdApplySubmitState.MissingRequired(listOf("Days")),
            odApplySubmitState(multi, filled + ("f_days" to ""), demoMode = false),
        )
        // A required checkbox group whose options all have empty
        // values renders no chips: unknown-required, not missing.
        val emptyGroup = schema.copy(
            fields = schema.fields + OdFormFieldSchema(
                name = "f_days",
                label = "Days",
                kind = OdFieldKind.CheckboxGroup,
                required = true,
                options = listOf(OdFieldOption("", "Select")),
            ),
        )
        assertEquals(listOf("Days"), emptyGroup.unknownRequiredFields)
    }

    @Test
    fun readyOnlyWhenFilledAndNotSubmitting() {
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(schema, filled, demoMode = false),
        )
        // While a submit is in flight the button cannot send again.
        assertEquals(
            OdApplySubmitState.Submitting,
            odApplySubmitState(schema, filled, demoMode = false, submitting = true),
        )
        // Prefilled served values count as filled.
        val prefilled = schema.copy(
            fields = schema.fields.map {
                when (it.name) {
                    "f_type" -> it.copy(prefilled = "WS")
                    else -> it
                }
            },
        )
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(
                prefilled,
                filled - "f_type",
                demoMode = false,
            ),
        )
    }

    @Test
    fun capturedFormIsBlockedByEmptyOdEventOptions() {
        // The real form as captured 22 Dec 2026
        // (docs/WRITE-FORM-CAPTURE-22DEC.md), labels/options verbatim.
        // Field names stay invented: discovery supplies the real ones.
        val captured = OdApplyFormSchema(
            formId = 22,
            fields = listOf(
                OdFormFieldSchema(
                    name = "f_session",
                    label = "Session",
                    kind = OdFieldKind.Select,
                    required = true,
                    prefilled = "2026-27",
                    options = listOf(OdFieldOption("2026-27", "2026-27")),
                ),
                OdFormFieldSchema(
                    name = "f_od_leave_type",
                    label = "OD / Leave Type",
                    kind = OdFieldKind.Select,
                    required = true,
                    options = listOf(
                        OdFieldOption("Normal OD", "Normal OD"),
                        OdFieldOption("Special OD", "Special OD"),
                    ),
                ),
                OdFormFieldSchema(
                    name = "f_leave_type",
                    label = "OD Leave Type",
                    kind = OdFieldKind.Select,
                    required = true,
                    options = listOf(
                        OdFieldOption("Seek Leave", "Seek Leave"),
                        OdFieldOption("Event/Sports", "Event/Sports"),
                        OdFieldOption(
                            "Family Function/Rituals",
                            "Family Function/Rituals",
                        ),
                    ),
                ),
                OdFormFieldSchema(
                    name = "f_od_event",
                    label = "OD Event",
                    kind = OdFieldKind.Select,
                    required = true,
                    // Captured with empty options: required but
                    // unfillable, so submit blocks naming it.
                    options = emptyList(),
                ),
                OdFormFieldSchema(
                    name = "f_from",
                    label = "From Date",
                    kind = OdFieldKind.Date,
                    required = true,
                ),
                OdFormFieldSchema(
                    name = "f_to",
                    label = "To Date",
                    kind = OdFieldKind.Date,
                    required = true,
                ),
                OdFormFieldSchema(
                    name = "f_reason",
                    label = "Reason",
                    kind = OdFieldKind.Text,
                    required = true,
                ),
                OdFormFieldSchema(
                    name = "f_upload",
                    label = "Upload Document",
                    kind = OdFieldKind.File,
                ),
            ),
            submitLabel = "Submit",
        )
        val filledCaptured = mapOf(
            "f_od_leave_type" to "Normal OD",
            "f_leave_type" to "Event/Sports",
            "f_from" to "09/01/2027",
            "f_to" to "09/01/2027",
            "f_reason" to "Android development workshop",
        )
        // Everything fillable is filled, yet OD Event blocks loudly.
        assertEquals(
            OdApplySubmitState.BlockedUnknownRequired(listOf("OD Event")),
            odApplySubmitState(captured, filledCaptured, demoMode = false),
        )
        // Demo never submits, blocked form or not.
        assertEquals(
            OdApplySubmitState.DemoDisabled,
            odApplySubmitState(captured, filledCaptured, demoMode = true),
        )
        // Once the ERP serves OD Event options, the same filled form
        // is Ready for the review/confirm step (still behind
        // OD_APPLY_ENABLED at the entry, and the FFI gateway).
        val withEventOptions = captured.copy(
            fields = captured.fields.map {
                if (it.name == "f_od_event") {
                    it.copy(options = listOf(OdFieldOption("WS", "Workshop")))
                } else {
                    it
                }
            },
        )
        assertEquals(
            OdApplySubmitState.Ready,
            odApplySubmitState(
                withEventOptions,
                filledCaptured + ("f_od_event" to "WS"),
                demoMode = false,
            ),
        )
    }
}
