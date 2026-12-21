package mitaoemate.observability

import kotlin.test.Test
import kotlin.test.assertEquals

class FlowTest {
    @Test
    fun cookieIsTheIdsOwnBits() {
        // Injective over the 8-hex-digit id space: two live flows sharing a
        // name never merge into one Perfetto async section, which
        // id.hashCode() did not guarantee.
        assertEquals(0, flowCookie("00000000"))
        assertEquals(1, flowCookie("00000001"))
        assertEquals(Int.MAX_VALUE, flowCookie("7fffffff"))
        assertEquals(Int.MIN_VALUE, flowCookie("80000000"))
        assertEquals(-1, flowCookie("ffffffff"))
        val ids = listOf("00000000", "deadbeef", "01234567", "89abcdef", "ffffffff")
        assertEquals(ids.size, ids.map(::flowCookie).toSet().size)
    }
}
