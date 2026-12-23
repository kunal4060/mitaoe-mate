package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class InboxTest {
    @Test
    fun `a change arriving between the first fetch and mark-seen still shows as new`() {
        // MarkAllSeen is a blanket watermark: "landed" was recorded after the first
        // fetch but before the mark, so it is already counted seen. The re-fetch
        // shows it, and it must carry the new mark for this visit.
        assertEquals(
            setOf("new", "landed"),
            inboxFreshIds(
                unseen = setOf("new"),
                firstIds = setOf("old", "new"),
                shownIds = setOf("old", "new", "landed"),
            ),
        )
    }

    @Test
    fun `unseen ids with no row shown are not counted new`() {
        // Cleared/expired between the unseen fetch and the list fetch: counting
        // them could put more new than total in the summary.
        assertEquals(
            setOf("new"),
            inboxFreshIds(
                unseen = setOf("new", "gone"),
                firstIds = setOf("old", "new"),
                shownIds = setOf("old", "new"),
            ),
        )
        assertEquals(
            emptySet(),
            inboxFreshIds(unseen = emptySet(), firstIds = setOf("old"), shownIds = setOf("old")),
        )
    }

    @Test
    fun `the inbox visit is keyed to its owner, normalised`() {
        // Padding/case variants of one username are the same owner (no
        // mid-visit reset); a different student is a different key, so
        // the previous list/dialog can never act on their inbox. A
        // blank name is nobody, not a real account.
        assertEquals("demo2026", inboxOwnerKey(" DEMO2026 "))
        assertEquals(inboxOwnerKey("Student1"), inboxOwnerKey(" student1 "))
        assertEquals(null, inboxOwnerKey(null))
        assertEquals(null, inboxOwnerKey("   "))
    }

    @Test
    fun `a change arriving while the inbox is open reloads it once loaded`() {
        // The open list (empty state included) must not stay stale under a
        // rising badge; before the first load lands, that load accounts for it.
        assertTrue(inboxShouldReload(unseen = 1u, loaded = true))
        assertFalse(inboxShouldReload(unseen = 1u, loaded = false))
        assertFalse(inboxShouldReload(unseen = 0u, loaded = true))
    }
}
