package mitaoemate.features.assignments

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AssignmentUploadSeamTest {
    private fun summary() = AssignmentUploadSummary(
        choices = listOf("Subject" to "Mock Subject One", "Assignment" to "Assignment 1"),
        fileName = "mock-assignment.pdf",
        fileBytes = 1024,
        printedNotes = listOf("Maximum file size should not exceed 5 MB"),
        printedConstraintsFound = true,
        effectiveMaxBytes = 5 * 1024 * 1024,
    )

    @Test
    fun demoAccountNeverPreparesOrConfirms() {
        val flow = AssignmentUploadFlow()
        assertFalse(flow.prepare(summary(), demoAccount = true))
        assertEquals(AssignmentUploadPhase.DisabledDemo, flow.phase)
        assertFalse(flow.canConfirm)
        assertFalse(flow.confirm())
    }

    @Test
    fun confirmFiresExactlyOnce() {
        val flow = AssignmentUploadFlow()
        assertTrue(flow.prepare(summary(), demoAccount = false))
        assertTrue(flow.canConfirm)
        assertTrue(flow.confirm())
        // Double-tap / replayed event: no second submission.
        assertFalse(flow.confirm())
        assertEquals(AssignmentUploadPhase.Submitting, flow.phase)
        flow.onOutcome(AssignmentUploadOutcome.Confirmed)
        assertEquals(AssignmentUploadPhase.Done, flow.phase)
        assertFalse(flow.confirm())
        assertFalse(flow.mayRetryAutomatically)
        assertFalse(flow.mayPrepareAgain)
    }

    @Test
    fun unconfirmedOutcomeGoesToAssignmentMarksNeverRetry() {
        val flow = AssignmentUploadFlow()
        assertTrue(flow.prepare(summary(), demoAccount = false))
        assertTrue(flow.confirm())
        flow.onOutcome(AssignmentUploadOutcome.Unconfirmed)
        assertFalse(flow.mayPrepareAgain)
        assertFalse(flow.mayRetryAutomatically)
        assertTrue(flow.outcomeMessage()!!.contains("Assignment Marks"))
    }

    @Test
    fun onlyNotSentAndRejectedMayPrepareAgain() {
        for ((outcome, again) in listOf(
            AssignmentUploadOutcome.NotSent to true,
            AssignmentUploadOutcome.RejectedByErp to true,
            AssignmentUploadOutcome.AlreadySubmitted to false,
            AssignmentUploadOutcome.Confirmed to false,
            AssignmentUploadOutcome.Unconfirmed to false,
        )) {
            val flow = AssignmentUploadFlow()
            assertTrue(flow.prepare(summary(), demoAccount = false))
            assertTrue(flow.confirm())
            flow.onOutcome(outcome)
            assertEquals(again, flow.mayPrepareAgain, "$outcome")
        }
    }

    @Test
    fun cancelBeforeConfirmSendsNothingAndOutcomeBeforeSubmitIsIgnored() {
        val flow = AssignmentUploadFlow()
        assertNull(flow.outcomeMessage())
        flow.onOutcome(AssignmentUploadOutcome.Confirmed)
        assertEquals(AssignmentUploadPhase.Idle, flow.phase)
        assertTrue(flow.prepare(summary(), demoAccount = false))
        flow.cancel()
        assertEquals(AssignmentUploadPhase.Idle, flow.phase)
        assertFalse(flow.confirm())
    }

    @Test
    fun selfContradictingSummaryNeverPrepares() {
        for (bad in listOf(
            summary().copy(fileBytes = 0),
            summary().copy(fileBytes = -1),
            summary().copy(fileBytes = 5 * 1024 * 1024 + 1),
            summary().copy(effectiveMaxBytes = 0),
            summary().copy(fileName = " "),
            // No choices (or a blank one) would confirm blind: the
            // student never sees which assignment the file goes to.
            summary().copy(choices = emptyList()),
            summary().copy(choices = listOf("Subject" to " ")),
            summary().copy(choices = listOf(" " to "Assignment 1")),
        )) {
            val flow = AssignmentUploadFlow()
            assertFalse(flow.prepare(bad, demoAccount = false), "$bad")
            assertEquals(AssignmentUploadPhase.Idle, flow.phase)
            assertFalse(flow.confirm())
            // A corrected preparation is still accepted afterwards.
            assertTrue(flow.prepare(summary(), demoAccount = false))
        }
    }
}
