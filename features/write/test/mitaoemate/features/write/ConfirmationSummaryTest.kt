package mitaoemate.features.write

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ConfirmationSummaryTest {
    private fun summary() = ConfirmationSummaryModel(
        actionTitle = "Mock Action",
        lines = listOf(
            ConfirmationSummaryLine("Reason", "Mock reason"),
            ConfirmationSummaryLine("Remarks", ""),
        ),
        submitLabel = "Submit",
        notes = listOf("Printed ERP notice, verbatim."),
        hiddenFieldCount = 2,
    )

    @Test
    fun confirmFiresExactlyOnce() {
        val gate = ConfirmationGate()
        assertTrue(gate.show(summary()))
        assertTrue(gate.canConfirm)
        assertTrue(gate.confirm())
        // Double-tap / replayed event: no second submission.
        assertFalse(gate.confirm())
        assertEquals(ConfirmationPhase.Confirmed, gate.phase)
        assertFalse(gate.canConfirm)
        assertFalse(gate.mayRetryAutomatically)
    }

    @Test
    fun confirmBeforeShowAndAfterCancelSendsNothing() {
        val gate = ConfirmationGate()
        assertFalse(gate.confirm())
        assertTrue(gate.show(summary()))
        gate.cancel()
        assertEquals(ConfirmationPhase.Cancelled, gate.phase)
        assertNull(gate.summary)
        assertFalse(gate.confirm())
    }

    @Test
    fun cancelAfterConfirmDoesNotUndoTheOnePost() {
        val gate = ConfirmationGate()
        assertTrue(gate.show(summary()))
        assertTrue(gate.confirm())
        gate.cancel()
        assertEquals(ConfirmationPhase.Confirmed, gate.phase)
    }

    @Test
    fun aShownSummaryCannotBeReplacedOrRearmed() {
        val gate = ConfirmationGate()
        assertTrue(gate.show(summary()))
        // Editing means a new preparation and a new gate; the shown
        // payload is never swapped under the student's confirmation.
        assertFalse(gate.show(summary().copy(actionTitle = "Other Action")))
        assertEquals("Mock Action", gate.summary?.actionTitle)
        assertTrue(gate.confirm())
        assertFalse(gate.show(summary()))
    }

    @Test
    fun unshowableSummariesAreRefused() {
        for (bad in listOf(
            summary().copy(actionTitle = " "),
            summary().copy(lines = emptyList()),
            summary().copy(lines = listOf(ConfirmationSummaryLine("", "x"))),
            summary().copy(submitLabel = ""),
            summary().copy(hiddenFieldCount = -1),
        )) {
            val gate = ConfirmationGate()
            assertFalse(bad.isShowable)
            assertFalse(gate.show(bad))
            assertEquals(ConfirmationPhase.Idle, gate.phase)
            assertFalse(gate.confirm())
        }
    }

    @Test
    fun blankValuesRenderAsBlankNeverInvented() {
        assertEquals("—", ConfirmationSummaryLine("Remarks", "").displayValue)
        assertEquals("Mock reason", ConfirmationSummaryLine("Reason", "Mock reason").displayValue)
    }
}
