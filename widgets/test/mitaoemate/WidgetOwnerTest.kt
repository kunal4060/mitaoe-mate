package mitaoemate

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WidgetOwnerTest {
    private fun owner(username: String?): Result<String?> = Result.success(username)

    @Test
    fun sameOwnerAcrossTheLoadIsStable() {
        assertTrue(widgetOwnerStable(owner("student1"), owner("student1")))
        // Identity is judged trimmed and case-insensitive everywhere else.
        assertTrue(widgetOwnerStable(owner(" Student1 "), owner("student1")))
        assertTrue(widgetOwnerStable(owner(WIDGET_DEMO_USERNAME), owner("demo2026")))
    }

    @Test
    fun signedOutOnBothSidesIsStable() {
        // The core gate already answered that load with no data; blank
        // reads as nobody, like null.
        assertTrue(widgetOwnerStable(owner(null), owner(null)))
        assertTrue(widgetOwnerStable(owner(""), owner(null)))
    }

    @Test
    fun anyAccountMoveDropsTheSnapshot() {
        // Sign-out mid-load: the previous owner's rows never render.
        assertFalse(widgetOwnerStable(owner("student1"), owner(null)))
        // Sign-in mid-load: demo data never lands under a real (or no)
        // label, and a real student's data never under the demo label.
        assertFalse(widgetOwnerStable(owner(null), owner(WIDGET_DEMO_USERNAME)))
        assertFalse(widgetOwnerStable(owner(WIDGET_DEMO_USERNAME), owner("student1")))
        assertFalse(widgetOwnerStable(owner("student1"), owner(WIDGET_DEMO_USERNAME)))
        // Student switch: one student's snapshot is not the next one's.
        assertFalse(widgetOwnerStable(owner("student1"), owner("student2")))
    }

    @Test
    fun aFailedOwnerReadVerifiesNothing() {
        val failed = Result.failure<String?>(IllegalStateException("owner read failed"))
        assertFalse(widgetOwnerStable(failed, owner("student1")))
        assertFalse(widgetOwnerStable(owner("student1"), failed))
        assertFalse(widgetOwnerStable(failed, failed))
    }
}
