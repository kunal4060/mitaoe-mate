package mitaoemate

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class WidgetDemoLabelTest {
    @Test
    fun demoLabelLeadsSoEllipsisDropsTheTailFirst() {
        assertEquals("Demo · Now · 9:00 – 9:50 AM", widgetDemoLabel(demo = true, "Now · 9:00 – 9:50 AM"))
        assertEquals("Demo · Attendance", widgetDemoLabel(demo = true, "Attendance"))
    }

    @Test
    fun emptyHeadingStillSaysDemoData() {
        assertEquals("Demo data", widgetDemoLabel(demo = true, ""))
    }

    @Test
    fun realDataIsNeverLabelled() {
        assertEquals("Now · 9:00 – 9:50 AM", widgetDemoLabel(demo = false, "Now · 9:00 – 9:50 AM"))
        assertEquals("", widgetDemoLabel(demo = false, ""))
    }

    @Test
    fun onlyTheDemoUsernameReadsAsDemo() {
        assertTrue(isDemoUsername("DEMO2026"))
        assertTrue(isDemoUsername("demo2026"))
        assertFalse(isDemoUsername(null))
        assertFalse(isDemoUsername(""))
        assertFalse(isDemoUsername("DEMO2027"))
    }
}
