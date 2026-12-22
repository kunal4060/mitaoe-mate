package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DemoGateTest {
    @Test
    fun `no account and demo-only accounts pass`() {
        assertFalse(demoGateNeedsSignOut(listOf(null, null)))
        assertFalse(demoGateNeedsSignOut(listOf("DEMO2026", "DEMO2026")))
        assertFalse(demoGateNeedsSignOut(listOf("demo2026", null)))
        assertFalse(demoGateNeedsSignOut(listOf(null, "DEMO2026")))
        // The post-sign-out check reuses this predicate: a demo account left
        // behind once the non-demo one is cleared must not fail boot.
        assertFalse(demoGateNeedsSignOut(listOf("DEMO2026", null)))
        // Case-insensitive like the login itself: mixed case is still demo.
        assertFalse(demoGateNeedsSignOut(listOf("Demo2026", "dEmO2026")))
    }

    @Test
    fun `either slice naming a non-demo account needs sign-out`() {
        assertTrue(demoGateNeedsSignOut(listOf("STUDENT1", "STUDENT1")))
        // A saved non-demo account behind a demo session must not short-circuit.
        assertTrue(demoGateNeedsSignOut(listOf("STUDENT1", "DEMO2026")))
        assertTrue(demoGateNeedsSignOut(listOf("DEMO2026", "STUDENT1")))
        assertTrue(demoGateNeedsSignOut(listOf(null, "STUDENT1")))
        // Fail closed on spellings that are not exactly the demo username:
        // no trimming or blank-as-absent loosening may let one through.
        assertTrue(demoGateNeedsSignOut(listOf("", null)))
        assertTrue(demoGateNeedsSignOut(listOf(" DEMO2026", null)))
        assertTrue(demoGateNeedsSignOut(listOf(null, "DEMO2026 ")))
        assertTrue(demoGateNeedsSignOut(listOf("DEMO2026\n", null)))
        // Fullwidth lookalikes are not the demo username under any folding.
        assertTrue(demoGateNeedsSignOut(listOf("\uFF24EMO2026", null)))
        // A near-miss year is a different account, not the demo one.
        assertTrue(demoGateNeedsSignOut(listOf("DEMO2027", null)))
    }
}
