package mitaoemate.features.coursepage

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class RegistrationWriteSeamTest {
    @Test
    fun writesShipDarkAndDemoCanNeverSubmit() {
        assertFalse(REGISTRATION_WRITE_ENABLED)
        // Even with the flag hypothetically on, demo never submits.
        assertFalse(
            registrationSubmitOffer(
                RegistrationFormStateUi.Open,
                selectionCount = 1,
                demoAccount = true,
                writeEnabled = true,
            ),
        )
        // Flag off: a real account with an open form still gets no submit.
        assertFalse(
            registrationSubmitOffer(
                RegistrationFormStateUi.Open,
                selectionCount = 1,
                demoAccount = false,
            ),
        )
    }

    @Test
    fun alreadyRegisteredAndClosedOfferNoSubmitAtAll() {
        for (state in listOf(RegistrationFormStateUi.AlreadyRegistered, RegistrationFormStateUi.Closed)) {
            assertFalse(
                registrationSubmitOffer(state, selectionCount = 3, demoAccount = false, writeEnabled = true),
                "$state must never offer submit",
            )
        }
        assertEquals(
            "Already registered in the ERP — nothing to submit.",
            registrationUnavailableReason(RegistrationFormStateUi.AlreadyRegistered, demoAccount = false, writeEnabled = true),
        )
        assertEquals(
            "Registration is not open in the ERP right now.",
            registrationUnavailableReason(RegistrationFormStateUi.Closed, demoAccount = false, writeEnabled = true),
        )
    }

    @Test
    fun servedStateReasonBeatsTheFeatureFlag() {
        // Flag off (the shipped state) must not tell an already-registered or
        // closed-form student to go register in the portal.
        assertEquals(
            "Already registered in the ERP — nothing to submit.",
            registrationUnavailableReason(RegistrationFormStateUi.AlreadyRegistered, demoAccount = false),
        )
        assertEquals(
            "Registration is not open in the ERP right now.",
            registrationUnavailableReason(RegistrationFormStateUi.Closed, demoAccount = false),
        )
        assertEquals(
            "Registration from the app is not switched on yet. Use the ERP portal.",
            registrationUnavailableReason(RegistrationFormStateUi.Open, demoAccount = false),
        )
    }

    @Test
    fun openFormWithSelectionIsTheOnlyOffer() {
        assertTrue(
            registrationSubmitOffer(
                RegistrationFormStateUi.Open,
                selectionCount = 1,
                demoAccount = false,
                writeEnabled = true,
            ),
        )
        assertFalse(
            registrationSubmitOffer(
                RegistrationFormStateUi.Open,
                selectionCount = 0,
                demoAccount = false,
                writeEnabled = true,
            ),
        )
        assertNull(
            registrationUnavailableReason(RegistrationFormStateUi.Open, demoAccount = false, writeEnabled = true),
        )
    }

    @Test
    fun negativeSelectionAndDemoReasonNeverOfferSubmit() {
        // A corrupt/negative count is not a selection.
        assertFalse(
            registrationSubmitOffer(
                RegistrationFormStateUi.Open,
                selectionCount = -1,
                demoAccount = false,
                writeEnabled = true,
            ),
        )
        assertEquals(
            "Registration is not available on the demo account.",
            registrationUnavailableReason(RegistrationFormStateUi.Open, demoAccount = true, writeEnabled = true),
        )
    }

    @Test
    fun unknownOutcomeWarningSaysStopAndNeverRetry() {
        assertTrue(REGISTRATION_UNKNOWN_OUTCOME_WARNING.startsWith("STOP — do not submit again."))
        assertTrue(REGISTRATION_UNKNOWN_OUTCOME_WARNING.contains("Course Registered"))
    }

    @Test
    fun menuLabelsAreTheRealServedLabels() {
        assertEquals("Student Elective Registration", RegistrationKindUi.Elective.menuLabel)
        assertEquals("Student Course Registration", RegistrationKindUi.Course.menuLabel)
    }
}
