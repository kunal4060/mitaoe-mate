package mitaoemate.features.notices

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class NoticesGateTest {
    @Test
    fun demoNoticesAreGatedToDemoAccount() {
        assertTrue(demoNotices.all { it.isDemo })
        assertEquals(demoNotices, demoNotices.visibleNotices(demoAccount = true))
        assertTrue(demoNotices.visibleNotices(demoAccount = false).isEmpty())
        // Demo bundle is bridge-shaped: 9 notices, 3 app-side unread, 2 attachments.
        assertEquals(9, demoNotices.size)
        assertEquals(3, demoNotices.count { it.unread })
        assertEquals(2, demoNotices.count { it.attachment != null })
        val real = demoNotices.first().copy(id = "real", isDemo = false)
        assertEquals(listOf(real), (demoNotices + real).visibleNotices(demoAccount = false))
    }
}
