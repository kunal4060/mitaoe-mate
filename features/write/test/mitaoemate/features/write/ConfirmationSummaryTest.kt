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
    fun onlyTheArmedSummaryCanBeConfirmed() {
        val gate = ConfirmationGate()
        val armed = summary()
        assertTrue(gate.show(armed))
        assertTrue(gate.canConfirmFor(armed))
        // A different payload than the one armed — e.g. a dialog
        // displaying a summary its gate never armed — must not be
        // confirmable: the student confirms what they saw, or nothing.
        assertFalse(gate.canConfirmFor(summary().copy(actionTitle = "Other Action")))
        assertFalse(
            gate.canConfirmFor(
                summary().copy(lines = listOf(ConfirmationSummaryLine("Reason", "Other"))),
            ),
        )
        assertTrue(gate.confirm())
        assertFalse(gate.canConfirmFor(armed))
    }

    @Test
    fun cancelBeforeShowIsTerminal() {
        val gate = ConfirmationGate()
        gate.cancel()
        assertEquals(ConfirmationPhase.Cancelled, gate.phase)
        // A gate dismissed during preparation must not arm afterwards.
        assertFalse(gate.show(summary()))
        assertFalse(gate.confirm())
    }

    @Test
    fun blankValuesRenderAsBlankNeverInvented() {
        assertEquals("—", ConfirmationSummaryLine("Remarks", "").displayValue)
        assertEquals("Mock reason", ConfirmationSummaryLine("Reason", "Mock reason").displayValue)
    }

    @Test
    fun paymentSummariesAreNeverShowable() {
        // Payment is unrepresentable: the shared confirmation pattern
        // must refuse to become its confirmation step.
        for (bad in listOf(
            summary().copy(actionTitle = "Online Payment"),
            summary().copy(actionTitle = "Apply for Exam Fees"),
            summary().copy(submitLabel = "Pay Now"),
        )) {
            assertFalse(bad.isShowable)
            assertFalse(ConfirmationGate().show(bad))
        }
        // The guard must not swallow a real catalog action (Feedback
        // carries the fee carve-out).
        for (action in writeActionCatalog) {
            assertFalse(isExcludedPaymentLabel(action.title), action.id)
            assertFalse(isExcludedPaymentLabel(action.menuLabel), action.id)
        }
    }

    @Test
    fun confirmForWrongSummaryDoesNotConsumeTheOneConfirmation() {
        val gate = ConfirmationGate()
        val armed = summary()
        assertTrue(gate.show(armed))
        assertFalse(gate.confirmFor(summary().copy(actionTitle = "Other Action")))
        assertEquals(ConfirmationPhase.Showing, gate.phase)
        assertTrue(gate.confirmFor(armed))
        assertFalse(gate.confirmFor(armed))
    }
}

class WriteActionHubSafetyTest {
    @Test
    fun catalogIsTheFourteenOrderedActionsWithNoPayment() {
        assertEquals(14, writeActionCatalog.size)
        assertTrue(writeActionCatalog.none { it.canOpen || it.canSubmit })
    }

    @Test
    fun paymentLabelMatcherFailsClosed() {
        assertTrue(isExcludedPaymentLabel("Online Payment"))
        assertTrue(isExcludedPaymentLabel("onlinepayment"))
        assertTrue(isExcludedPaymentLabel("PayNow"))
        // A homoglyph letter must not slip a payment label past the
        // stem checks by vanishing in normalisation.
        assertTrue(isExcludedPaymentLabel("Online P\u0430yment"))
        assertFalse(isExcludedPaymentLabel("Feedback Submission"))
        assertFalse(isExcludedPaymentLabel("OD Apply by Student"))
    }

    @Test
    fun menuGateFailsClosed() {
        // No discovered menu (demo, signed out, loading): nothing listed.
        assertTrue(visibleWriteActions(null).isEmpty())
        assertTrue(visibleWriteActions(emptyList()).isEmpty())
        // A bare generic label never matches, so grievance's
        // "Transaction" cannot leak in from another section.
        assertTrue(visibleWriteActions(listOf("Transaction")).isEmpty())
        val grievance = visibleWriteActions(
            listOf("Administration > Grievance Redressal > Transaction"),
        )
        assertEquals(listOf("grievance"), grievance.map { it.id })
        // A non-breaking space inside a discovered label still matches.
        val hostel = visibleWriteActions(
            listOf("Academic > Student Related > Hostel\u00A0Leave Apply"),
        )
        assertEquals(listOf("hostel-leave-apply"), hostel.map { it.id })
    }

    @Test
    fun paymentEntryInCallerCatalogStaysUnlistable() {
        val payment = WriteAction(
            id = "online-payment",
            title = "Online Payment",
            menuLabel = "Online Payment",
            menuPath = "Academic > Student Related",
            group = WriteActionGroup.Applications,
        )
        val menu = listOf("Academic > Student Related > Online Payment")
        assertTrue(visibleWriteActions(menu, listOf(payment)).isEmpty())
        assertTrue(writeActionsByGroup(listOf(payment)).isEmpty())
    }
}
