package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class NavTest {
    @Test
    fun `duplicate saved tabs are deduped before the pager keys pages by them`() {
        assertEquals(listOf("more", "timetable"), displayNavTabs(listOf("more", "more", "timetable", "more")))
    }

    @Test
    fun `unknown or empty saved tabs fall back to the defaults`() {
        assertEquals(listOf("timetable", "attendance", "more"), displayNavTabs(emptyList()))
        assertEquals(listOf("timetable", "attendance", "more"), displayNavTabs(listOf("no-such-screen", "")))
    }

    @Test
    fun `sole root tab removed from the bar is an orphan, other roots are not`() {
        val tabs = listOf("attendance", "more")
        // Stood on Timetable, removed it in the Tabs editor, backed out to it.
        assertTrue(isOrphanTabRoot("timetable", stackSize = 1, tabs))
        // Still in the bar, still under a pushed screen, or not a tab choice at all.
        assertFalse(isOrphanTabRoot("more", stackSize = 1, tabs))
        assertFalse(isOrphanTabRoot("timetable", stackSize = 2, tabs))
        assertFalse(isOrphanTabRoot("inbox", stackSize = 1, tabs))
        assertFalse(isOrphanTabRoot(null, stackSize = 1, tabs))
    }
}
