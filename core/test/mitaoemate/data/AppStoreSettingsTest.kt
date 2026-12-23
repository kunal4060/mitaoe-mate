package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.SyncHealth

class AppStoreSettingsTest {
    @Test
    fun `user change away from a real identity clears caches`() {
        // The A -> B -> A burst: each publish is judged against the previous
        // publish, so both legs clear even if the main queue never drained
        // between them (apply-time detection would see only A -> A).
        assertTrue(historyClearNeeded("STUDENT1", "STUDENT2"))
        assertTrue(historyClearNeeded("STUDENT2", "STUDENT1"))
        assertTrue(historyClearNeeded("STUDENT1", null))
        // An empty-string user is a real (if odd) identity, not the placeholder:
        // leaving it must clear like any other change away from a real identity.
        assertTrue(historyClearNeeded("", null))
        assertTrue(historyClearNeeded("", "STUDENT1"))
    }

    @Test
    fun `first identity and unchanged user clear nothing`() {
        assertFalse(historyClearNeeded(null, "STUDENT1"))
        assertFalse(historyClearNeeded(null, null))
        // Same user: no clear, whatever the semester label did — the label
        // is not an input, so learning/picking/changing it cannot clear.
        assertFalse(historyClearNeeded("STUDENT1", "STUDENT1"))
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
