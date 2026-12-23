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
        assertTrue(isDemoUsername("Demo2026"))
        // Padded, as everywhere else demo identity is judged (GradesPdf,
        // profile DemoDataLabel): a padded demo username is still the demo
        // account and must keep its label, not read as a real student.
        assertTrue(isDemoUsername(" DEMO2026 "))
        assertFalse(isDemoUsername(null))
        assertFalse(isDemoUsername(""))
        assertFalse(isDemoUsername("DEMO2027"))
    }

    @Test
    fun namedOwnerDecidesTheWidgetLabel() {
        // The bracketed owner names whose cache was loaded: a demo owner
        // keeps its label whatever the shell says, and a real owner is
        // never labelled on a stale Demo standing or shell username.
        assertTrue(widgetDemoAccount(owner = " demo2026 ", accountUsername = "2026CS101", demoStanding = false))
        assertFalse(widgetDemoAccount(owner = "2026CS101", accountUsername = "DEMO2026", demoStanding = true))
    }

    @Test
    fun accountUsernameDecidesWhenNoOwnerIsNamed() {
        assertTrue(widgetDemoAccount(owner = null, accountUsername = " Demo2026 ", demoStanding = false))
        assertTrue(widgetDemoAccount(owner = "  ", accountUsername = "DEMO2026", demoStanding = false))
        assertFalse(widgetDemoAccount(owner = null, accountUsername = "2026CS101", demoStanding = true))
    }

    @Test
    fun standingDecidesOnlyWhenNobodyIsNamed() {
        assertTrue(widgetDemoAccount(owner = null, accountUsername = null, demoStanding = true))
        assertTrue(widgetDemoAccount(owner = "", accountUsername = " ", demoStanding = true))
        assertFalse(widgetDemoAccount(owner = null, accountUsername = null, demoStanding = false))
    }
}
