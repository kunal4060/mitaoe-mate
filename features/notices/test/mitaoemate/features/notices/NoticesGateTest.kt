package mitaoemate.features.notices

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class NoticesGateTest {
    @Test
    fun demoNoticesAreGatedToDemoAccount() {
        assertTrue(mockNotices.all { it.isDemo })
        assertEquals(mockNotices, mockNotices.visibleNotices(demoAccount = true))
        assertTrue(mockNotices.visibleNotices(demoAccount = false).isEmpty())
        val real = mockNotices.first().copy(id = "real", isDemo = false)
        assertEquals(listOf(real), (mockNotices + real).visibleNotices(demoAccount = false))
    }
}
