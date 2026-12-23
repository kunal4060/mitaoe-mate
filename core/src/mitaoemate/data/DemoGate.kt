package mitaoemate.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.IO
import kotlinx.coroutines.withContext
import mitaoemate.core.Core
import mitaoemate.observability.flow

/** The demo account's username (mmate-core/src/demo.rs); a reserved identity, never an ERP one. */
internal const val DEMO_USERNAME = "DEMO2026"

/**
 * True when the restored identities ([usernames]: the saved account and the signed-in user,
 * either of which may be absent) must be signed out at boot because they cross namespaces or
 * are malformed. Real ERP login is enabled (manual captcha), so a real account is legitimate
 * and is never signed out for being real, and the demo account stays the labelled demo. What
 * must never stand is a mix — a saved demo account behind a real session or the reverse, so
 * neither identity may short-circuit the other — two different real accounts, or a blank /
 * padded username no sign-in path here could have produced (the login screen trims, the core
 * upper-cases): those are corrupt or crossed state, and boot fails closed on them.
 */
internal fun demoGateNeedsSignOut(usernames: List<String?>): Boolean {
    val named = usernames.filterNotNull()
    if (named.any { it.isBlank() || it != it.trim() }) return true
    val demo = named.any { it.equals(DEMO_USERNAME, ignoreCase = true) }
    val real = named.filterNot { it.equals(DEMO_USERNAME, ignoreCase = true) }
    if (demo && real.isNotEmpty()) return true
    return real.distinctBy { it.uppercase() }.size > 1
}

/**
 * Boot gate for the demo/real namespace split. A restored real account stays signed in (the
 * student signed in through the manual-captcha flow; the core never replays its password
 * without that step), and a restored demo account stays the labelled demo. Only crossed or
 * malformed restored state ([demoGateNeedsSignOut]) is signed out, before anything can
 * observe or fetch as the wrong identity.
 *
 * Callers must run this on a freshly constructed [Core] *before* publishing it — before
 * `AppStore.follow` (Rust's first shell push carries the restored account, docs and forwarding
 * state), before `setEvents`, and before completing the `AppCore.await()` deferred — so no Kotlin
 * path can observe or reach a crossed account. The platform `open()` functions do this; the check in
 * `CoreHolder.boot` then re-runs as a no-op second line.
 *
 * Fail closed: Rust's `signOut` returns `Unit` and swallows its own step failures
 * (mmate-ffi `catch_async_unit`, mmate-core `traced`/`traced_sync`), so a throw is not the signal
 * — the postcondition is. If crossed state is still saved or signed in after sign-out, this
 * throws, boot fails, and the core is never published, rather than running with that state
 * still restored. The postcondition is the gate predicate itself, not "both null": a demo
 * account (or the one real account) left saved/signed in after the crossed state was cleared
 * satisfies the split and must not fail boot.
 *
 * The name is kept from the demo-only era so its callers (AppCore and the platform open()
 * functions) need no change; it no longer enforces demo-only.
 */
internal suspend fun Core.enforceDemoOnlyAtBoot() {
    flow("login.demo_only") { id ->
        withContext(Dispatchers.IO) {
            val before = listOf(savedAccount(id)?.username, signedInUser(id))
            if (demoGateNeedsSignOut(before)) {
                logInfoSafely("ui.login", "crossed demo/real account state at boot: signing out", id)
                signOut(id, false)
                val after = listOf(savedAccount(id)?.username, signedInUser(id))
                check(!demoGateNeedsSignOut(after)) {
                    "crossed demo/real account state still restored after sign-out"
                }
            }
        }
    }
}
