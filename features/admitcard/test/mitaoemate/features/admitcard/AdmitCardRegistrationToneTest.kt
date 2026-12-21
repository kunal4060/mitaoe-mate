package mitaoemate.features.admitcard

import kotlin.test.Test
import kotlin.test.assertEquals

class AdmitCardRegistrationToneTest {
    @Test
    fun registeredIsSuccess() {
        assertEquals(RegistrationTone.Success, registrationTone("REGISTERED"))
        assertEquals(RegistrationTone.Success, registrationTone(" registered "))
        assertEquals(RegistrationTone.Success, registrationTone("Registration Confirmed"))
    }

    @Test
    fun pendingIsWarning() {
        assertEquals(RegistrationTone.Warning, registrationTone("PENDING"))
        assertEquals(RegistrationTone.Warning, registrationTone("Registration Pending"))
        assertEquals(RegistrationTone.Warning, registrationTone("pending_approval"))
    }

    @Test
    fun notRegisteredAndErrorsAreDanger() {
        // Must not fall through to the "REGISTERED" success match.
        assertEquals(RegistrationTone.Danger, registrationTone("NOT REGISTERED"))
        assertEquals(RegistrationTone.Danger, registrationTone("Not-Registered"))
        assertEquals(RegistrationTone.Danger, registrationTone("REJECTED"))
        assertEquals(RegistrationTone.Danger, registrationTone("ERROR"))
    }

    @Test
    fun negatedApprovedAndConfirmedAreDanger() {
        // Must not fall through to the "APPROVED"/"CONFIRMED" success match.
        assertEquals(RegistrationTone.Danger, registrationTone("NOT APPROVED"))
        assertEquals(RegistrationTone.Danger, registrationTone("UNAPPROVED"))
        assertEquals(RegistrationTone.Danger, registrationTone("DISAPPROVED"))
        assertEquals(RegistrationTone.Danger, registrationTone("NOT CONFIRMED"))
        // Positive forms still succeed.
        assertEquals(RegistrationTone.Success, registrationTone("APPROVED"))
        assertEquals(RegistrationTone.Success, registrationTone("CONFIRMED"))
    }

    @Test
    fun unknownIsNeutral() {
        assertEquals(RegistrationTone.Neutral, registrationTone(""))
        assertEquals(RegistrationTone.Neutral, registrationTone("—"))
        assertEquals(RegistrationTone.Neutral, registrationTone("SOMETHING ELSE"))
    }
}
