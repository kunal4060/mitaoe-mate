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
}
