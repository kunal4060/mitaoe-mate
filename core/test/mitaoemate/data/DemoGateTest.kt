package mitaoemate.data

import kotlin.test.Test
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class DemoGateTest {
    @Test
    fun `no account demo-only and real-only accounts pass`() {
        assertFalse(demoGateNeedsSignOut(listOf(null, null)))
        assertFalse(demoGateNeedsSignOut(listOf("DEMO2026", "DEMO2026")))
        assertFalse(demoGateNeedsSignOut(listOf("demo2026", null)))
        assertFalse(demoGateNeedsSignOut(listOf(null, "DEMO2026")))
        // The post-sign-out check reuses this predicate: a demo account left
        // behind once crossed state is cleared must not fail boot.
        assertFalse(demoGateNeedsSignOut(listOf("DEMO2026", null)))
        // Case-insensitive like the login itself: mixed case is still demo.
        assertFalse(demoGateNeedsSignOut(listOf("Demo2026", "dEmO2026")))
        // Real ERP login is enabled (manual captcha): a real account is
        // legitimate and is never signed out for being real — saved,
        // signed in, or both, in either slice.
        assertFalse(demoGateNeedsSignOut(listOf("STUDENT1", "STUDENT1")))
        assertFalse(demoGateNeedsSignOut(listOf("STUDENT1", null)))
        assertFalse(demoGateNeedsSignOut(listOf(null, "STUDENT1")))
        // The core upper-cases the typed username, so case alone is the
        // same real account, not two crossed ones.
        assertFalse(demoGateNeedsSignOut(listOf("student1", "STUDENT1")))
        // A near-miss demo spelling is simply a real account now, and a
        // fullwidth lookalike is not the demo username under any folding:
        // neither is labelled demo, and neither is signed out for it.
        assertFalse(demoGateNeedsSignOut(listOf("DEMO2027", null)))
        assertFalse(demoGateNeedsSignOut(listOf("\uFF24EMO2026", null)))
    }

    @Test
    fun `crossed demo and real namespaces need sign-out`() {
        // A saved demo account behind a real session (or the reverse) must
        // not short-circuit: the two namespaces never cross.
        assertTrue(demoGateNeedsSignOut(listOf("STUDENT1", "DEMO2026")))
        assertTrue(demoGateNeedsSignOut(listOf("DEMO2026", "STUDENT1")))
        assertTrue(demoGateNeedsSignOut(listOf("demo2026", "STUDENT1")))
        // Two different real accounts are crossed state too.
        assertTrue(demoGateNeedsSignOut(listOf("STUDENT1", "STUDENT2")))
    }

    @Test
    fun `malformed usernames fail closed`() {
        // No sign-in path here produces a blank or padded username (the
        // login screen trims, the core upper-cases): no trimming or
        // blank-as-absent loosening may let one through, demo or real.
        assertTrue(demoGateNeedsSignOut(listOf("", null)))
        assertTrue(demoGateNeedsSignOut(listOf("   ", null)))
        assertTrue(demoGateNeedsSignOut(listOf(" DEMO2026", null)))
        assertTrue(demoGateNeedsSignOut(listOf(null, "DEMO2026 ")))
        assertTrue(demoGateNeedsSignOut(listOf("DEMO2026\n", null)))
        assertTrue(demoGateNeedsSignOut(listOf(" STUDENT1", null)))
        assertTrue(demoGateNeedsSignOut(listOf(null, "STUDENT1 ")))
    }
}
