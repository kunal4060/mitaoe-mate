package mitaoemate.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.observability.flow

/** The demo account's username (vmate-core/src/demo.rs); the only account allowed in this demo-only build. */
internal const val DEMO_USERNAME = "DEMO2026"

/**
 * True when any of [usernames] (the saved account and the signed-in user, either of which may be
 * absent) names an account other than the demo one. Both are checked: a saved non-demo account
 * behind a demo session (or the reverse) must still be signed out, so neither may short-circuit
 * the other.
 */
internal fun demoGateNeedsSignOut(usernames: List<String?>): Boolean =
    usernames.any { it != null && !it.equals(DEMO_USERNAME, ignoreCase = true) }

/**
 * P0-1 (docs/RED-TEAM-2.md): demo-only until the MasterSoft erp-client lands. A real account
 * restored from a previous build would otherwise stay signed in here, and any fetch/sync could
 * silently re-login with its saved password through the legacy VTOP client (captcha auto-solve
 * included).
 *
 * Callers must run this on a freshly constructed [Core] *before* publishing it — before
 * `AppStore.follow` (Rust's first shell push carries the restored account, docs and forwarding
 * state), before `setEvents`, and before completing the `AppCore.await()` deferred — so no Kotlin
 * path can observe or reach that account. The platform `open()` functions do this; the check in
 * `CoreHolder.boot` then re-runs as a no-op second line.
 *
 * Fail closed: Rust's `signOut` returns `Unit` and swallows its own step failures
 * (vmate-ffi `catch_async_unit`, vmate-core `traced`/`traced_sync`), so a throw is not the signal
 * — the postcondition is. If a non-demo account is still saved or signed in after sign-out, this
 * throws, boot fails, and the core is never published, rather than running with that account
 * still restored. The postcondition is the gate predicate itself, not "both null": a demo
 * account left saved/signed in after the non-demo one was cleared satisfies demo-only and
 * must not fail boot.
 */
internal suspend fun Core.enforceDemoOnlyAtBoot() {
    flow("login.demo_only") { id ->
        withContext(Dispatchers.IO) {
            val before = listOf(savedAccount(id)?.username, signedInUser(id))
            if (demoGateNeedsSignOut(before)) {
                logInfoSafely("ui.login", "demo-only build: signing out restored non-demo account", id)
                signOut(id, false)
                val after = listOf(savedAccount(id)?.username, signedInUser(id))
                check(!demoGateNeedsSignOut(after)) {
                    "demo-only build: non-demo account still restored after sign-out"
                }
            }
        }
    }
}
