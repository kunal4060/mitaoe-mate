package mitaoemate.features.settings

import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username

/** The demo account's username (mmate-core/src/demo.rs), a reserved identity, never an ERP one. */
internal const val DEMO_USERNAME = "DEMO2026"

/**
 * One demo judgement for every Settings surface (header chip, account row,
 * sign-out copy, Rust host flag, sync/semester hints), matching AccountScreen:
 * demo by identity as well as standing — during sign-in/out the account can
 * name DEMO2026 before its standing flips to Demo — but any real identity
 * wins over both, so a stale Demo standing (or the other slice still naming
 * DEMO2026) never labels a real account "Demo account". Identities are
 * trimmed before judging (a padded " DEMO2026 " is still the demo, not a
 * real identity that wins over Demo standing); blank identities are
 * transition noise and judge nothing. Standing alone (no identity named yet)
 * still counts, so the demo keeps its label before the username lands.
 */
internal fun isDemoAccount(standingDemo: Boolean, identities: List<String?>): Boolean {
    val named = identities.mapNotNull { it?.trim()?.takeIf(String::isNotEmpty) }
    if (named.any { !it.equals(DEMO_USERNAME, ignoreCase = true) }) return false
    return standingDemo || named.any { it.equals(DEMO_USERNAME, ignoreCase = true) }
}

/** [isDemoAccount] over the live account slice plus any extra identity the caller holds. */
internal fun isDemoAccount(vararg extraIdentities: String?): Boolean =
    isDemoAccount(
        AppStore.view.account.demo,
        listOf(AppStore.view.account.username) + extraIdentities.asList(),
    )
