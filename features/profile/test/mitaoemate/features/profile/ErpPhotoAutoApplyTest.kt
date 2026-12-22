package mitaoemate.features.profile

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class ErpPhotoAutoApplyTest {
    // Invented base64 only: no real student's photo is ever recorded.
    private val photo = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAP"
    private val fingerprint = erpPhotoFingerprint(photo)!!

    private fun decision(
        username: String? = "student1",
        demo: Boolean = false,
        fingerprint: Long? = this.fingerprint,
        hasAvatar: Boolean = false,
        alreadyAttempted: Boolean = false,
    ) = erpPhotoAutoApplyDecision(username, demo, fingerprint, hasAvatar, alreadyAttempted)

    @Test
    fun syncedPhotoAppliesForSignedInStudent() {
        assertEquals(ErpPhotoAutoApplyDecision.Apply, decision())
    }

    @Test
    fun absentPhotoKeepsPlaceholder() {
        // Until the real photo element is confirmed, sync delivers no
        // bytes: placeholder, never a guessed or chrome image.
        assertEquals(ErpPhotoAutoApplyDecision.Placeholder, decision(fingerprint = null))
        assertNull(erpPhotoFingerprint(null))
        assertNull(erpPhotoFingerprint(""))
        assertNull(erpPhotoFingerprint("  \n\t "))
    }

    @Test
    fun demoRefusesEvenWithPhoto() {
        assertEquals(ErpPhotoAutoApplyDecision.RefusedDemo, decision(demo = true))
        // The demo username refuses even if the standing flag lags it.
        assertEquals(ErpPhotoAutoApplyDecision.RefusedDemo, decision(username = "DEMO2026"))
        assertEquals(ErpPhotoAutoApplyDecision.RefusedDemo, decision(username = "demo2026"))
        // Padding does not mint a non-demo identity either.
        assertEquals(ErpPhotoAutoApplyDecision.RefusedDemo, decision(username = " DEMO2026 "))
        // Refusal wins over the placeholder too: demo never touches a photo.
        assertEquals(ErpPhotoAutoApplyDecision.RefusedDemo, decision(demo = true, fingerprint = null))
    }

    @Test
    fun signedOutRefuses() {
        assertEquals(ErpPhotoAutoApplyDecision.RefusedSignedOut, decision(username = null))
        assertEquals(ErpPhotoAutoApplyDecision.RefusedSignedOut, decision(username = ""))
        assertEquals(ErpPhotoAutoApplyDecision.RefusedSignedOut, decision(username = "  "))
    }

    @Test
    fun existingAvatarIsNeverOverwritten() {
        assertEquals(ErpPhotoAutoApplyDecision.AvatarAlreadySet, decision(hasAvatar = true))
    }

    @Test
    fun samePhotoIsAttemptedOncePerProcess() {
        assertEquals(ErpPhotoAutoApplyDecision.AlreadyAttempted, decision(alreadyAttempted = true))
        val gate = ErpPhotoAutoApplyGate()
        assertFalse(gate.alreadyAttempted("student1", fingerprint))
        gate.markAttempted("student1", fingerprint)
        assertTrue(gate.alreadyAttempted("student1", fingerprint))
        // Username case does not mint a second attempt; another student or
        // another photo is a different attempt.
        assertTrue(gate.alreadyAttempted("STUDENT1", fingerprint))
        assertTrue(gate.alreadyAttempted(" student1 ", fingerprint))
        assertFalse(gate.alreadyAttempted("student2", fingerprint))
        assertFalse(gate.alreadyAttempted("student1", fingerprint + 1))
    }

    @Test
    fun fingerprintIgnoresWrappingButNotContent() {
        assertEquals(fingerprint, erpPhotoFingerprint("  $photo\n"))
        assertEquals(fingerprint, erpPhotoFingerprint(photo.chunked(8).joinToString("\n")))
        assertNotEquals(fingerprint, erpPhotoFingerprint(photo + "A"))
        assertNotEquals(fingerprint, erpPhotoFingerprint("/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAA"))
    }

    @Test
    fun hugePhotoFingerprintIsBoundedButStillDistinct() {
        // Composition hashes this: a max-size photo must not be hashed
        // char-by-char, but head/tail/length still tell photos apart.
        val huge = "A".repeat(2_000_000)
        assertEquals(erpPhotoFingerprint(huge), erpPhotoFingerprint(huge))
        assertNotEquals(erpPhotoFingerprint(huge), erpPhotoFingerprint(huge + "B"))
        assertNotEquals(erpPhotoFingerprint(huge), erpPhotoFingerprint("B" + huge.drop(1)))
        assertNotEquals(erpPhotoFingerprint(huge), erpPhotoFingerprint(huge.dropLast(1) + "B"))
    }

    @Test
    fun signOutTeardownForgetsAttemptSoNextSignInAppliesAgain() {
        val gate = ErpPhotoAutoApplyGate()
        assertFalse(gate.observeAccount("student1", demo = false))
        gate.markAttempted("student1", fingerprint)
        // Same account observed again: no teardown, attempt stands (a
        // removed photo is not re-applied by the next sync this process).
        assertFalse(gate.observeAccount("student1", demo = false))
        assertTrue(gate.alreadyAttempted("student1", fingerprint))
        // Sign-out tears down; the same student signing back in (avatar
        // path cleared by Rust teardown) may apply again.
        assertTrue(gate.observeAccount(null, demo = false))
        assertFalse(gate.alreadyAttempted("student1", fingerprint))
        assertFalse(gate.observeAccount("student1", demo = false))
        assertEquals(
            ErpPhotoAutoApplyDecision.Apply,
            decision(alreadyAttempted = gate.alreadyAttempted("student1", fingerprint)),
        )
    }

    @Test
    fun demoAndAccountSwitchTearDownPreviousStudent() {
        val gate = ErpPhotoAutoApplyGate()
        gate.observeAccount("student1", demo = false)
        gate.markAttempted("student1", fingerprint)
        // Demo preview over the saved student: previous attempt forgotten,
        // and leaving demo does not resurrect it.
        assertTrue(gate.observeAccount("DEMO2026", demo = true))
        assertFalse(gate.alreadyAttempted("student1", fingerprint))
        assertFalse(gate.observeAccount("DEMO2026", demo = true))
        assertFalse(gate.observeAccount("student1", demo = false))

        // Direct switch to another student tears the first one down and
        // leaves the second student's own attempts alone.
        gate.markAttempted("student1", fingerprint)
        gate.markAttempted("student2", fingerprint)
        assertTrue(gate.observeAccount("student2", demo = false))
        assertFalse(gate.alreadyAttempted("student1", fingerprint))
        assertTrue(gate.alreadyAttempted("student2", fingerprint))
    }
}
