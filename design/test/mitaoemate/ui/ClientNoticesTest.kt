package mitaoemate.ui

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

class ClientNoticesTest {
    @Test
    fun `a notice sheet only checks a scope that is actually paused`() {
        // Affected scopes are named whether or not a kill switch pauses them:
        // checking a never-paused scope read as "cleared" and closed the sheet.
        assertNull(noticeCheckScope(null, listOf("page:attendance")) { false })
        assertNull(noticeCheckScope(null, emptyList()) { true })
        assertEquals(
            "page:attendance",
            noticeCheckScope(null, listOf("page:marks", "page:attendance")) { it == "page:attendance" },
        )
        // A linked pause is the scope to watch, whatever else the notice names.
        assertEquals(
            "vtop_all",
            noticeCheckScope("vtop_all", listOf("page:attendance")) { false },
        )
    }
}
