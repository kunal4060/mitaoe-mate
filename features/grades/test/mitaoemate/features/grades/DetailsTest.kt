package mitaoemate.features.grades

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals

class DetailsTest {
    @Test
    fun detailsKeyDoesNotCollideOnSlashesInIds() {
        // A plain "$semester/$courseId" key maps both pairs to "a/b/c",
        // showing one course's breakdown under another.
        assertNotEquals(detailsKey("a/b", "c"), detailsKey("a", "b/c"))
        assertEquals(detailsKey("AP2026271", "AP2026271000123"), detailsKey("AP2026271", "AP2026271000123"))
        assertNotEquals(detailsKey("", "x"), detailsKey("x", ""))
    }
}
