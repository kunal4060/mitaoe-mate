package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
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

    @Test
    fun `cold start lands on the configured first tab only while untouched`() {
        val tabs = listOf("attendance", "timetable", "more")
        // Fresh nav rooted on the pre-load default first tab.
        assertEquals("attendance", coldStartFirstTab("timetable", rootId = "timetable", stackSize = 1, tabs))
        // Already on the first tab, a restored stack (no pending root), a
        // push or an open request in between: never yanked.
        assertNull(coldStartFirstTab("attendance", rootId = "attendance", stackSize = 1, tabs))
        assertNull(coldStartFirstTab(null, rootId = "timetable", stackSize = 1, tabs))
        assertNull(coldStartFirstTab("timetable", rootId = "timetable", stackSize = 2, tabs))
        assertNull(coldStartFirstTab("timetable", rootId = "more", stackSize = 1, tabs))
        assertNull(coldStartFirstTab("timetable", rootId = "timetable", stackSize = 1, tabs = emptyList()))
    }
}
