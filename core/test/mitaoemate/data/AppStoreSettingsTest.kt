package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.SyncHealth

class AppStoreSettingsTest {
    @Test
    fun `identity change away from a real identity clears caches`() {
        // The A -> B -> A burst: each publish is judged against the previous
        // publish, so both legs clear even if the main queue never drained
        // between them (apply-time detection would see only A -> A).
        assertTrue(historyClearNeeded("STUDENT1", "SEM1", "STUDENT2", "SEM1"))
        assertTrue(historyClearNeeded("STUDENT2", "SEM1", "STUDENT1", "SEM1"))
        assertTrue(historyClearNeeded("STUDENT1", "SEM1", null, null))
        assertTrue(historyClearNeeded("STUDENT1", "SEM1", "STUDENT1", "SEM2"))
        assertTrue(historyClearNeeded(null, "SEM1", "STUDENT1", "SEM1"))
        // An empty-string user is a real (if odd) identity, not the placeholder:
        // leaving it must clear like any other change away from a real identity.
        assertTrue(historyClearNeeded("", null, null, null))
        assertTrue(historyClearNeeded(null, "SEM1", null, null))
    }

    @Test
    fun `first identity and unchanged identity clear nothing`() {
        assertFalse(historyClearNeeded(null, null, "STUDENT1", "SEM1"))
        assertFalse(historyClearNeeded(null, null, null, null))
        assertFalse(historyClearNeeded("STUDENT1", "SEM1", "STUDENT1", "SEM1"))
    }

    @Test
    fun `kotlin settings publish carries the derived sync slices`() {
        val initial = initialBootView()
        val paused = initial.copy(
            syncHealth = SyncHealth.Active(9u),
            syncPaused = "Paused: account",
        )
        val settings = initial.settings.copy(syncHealth = SyncHealth.Active(3u))
        val next = withSettings(paused, settings)
        assertEquals(settings, next.settings)
        assertEquals(SyncHealth.Active(3u), next.syncHealth)
        // Health back to Active must not leave a stale paused label behind.
        assertNull(next.syncPaused)
    }
}
