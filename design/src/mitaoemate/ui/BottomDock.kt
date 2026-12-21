package mitaoemate.ui

import androidx.compose.runtime.*

/** What can sit in the bottom dock, highest priority first: one shows at a time, the rest wait. */
enum class DockTier { Toast, Update }

/**
 * Who holds the bottom dock: a toast wins; the app-update pill yields to it, and hides while
 * the screen itself already offers an update button.
 */
object BottomDockState {
    var toastVisible by mutableStateOf(false)
    private val updateOfferKeys = mutableStateListOf<String>()

    val screenOffersUpdate: Boolean get() = updateOfferKeys.isNotEmpty()

    fun registerUpdateOffer(key: String) {
        if (key !in updateOfferKeys) updateOfferKeys.add(key)
    }

    fun unregisterUpdateOffer(key: String) {
        updateOfferKeys.remove(key)
    }

    /** How many lower tiers are queued behind [tier], for a "+n" hint on it. */
    fun waitingBehind(tier: DockTier, hasUpdatePill: Boolean): Int = when (tier) {
        DockTier.Toast -> if (hasUpdatePill && !screenOffersUpdate) 1 else 0
        DockTier.Update -> 0
    }
}

/** Marks that this screen shows its own Update button while [active], so the dock pill steps aside. */
@Composable
fun TrackScreenUpdateOffer(key: String, active: Boolean) {
    DisposableEffect(key, active) {
        if (active) BottomDockState.registerUpdateOffer(key)
        onDispose { BottomDockState.unregisterUpdateOffer(key) }
    }
}
