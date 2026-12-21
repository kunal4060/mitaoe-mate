package mitaoemate.ui

import androidx.compose.runtime.*
import mitaoemate.data.LocalPageVisible

/** What can sit in the bottom dock, highest priority first: one shows at a time, the rest wait. */
enum class DockTier { Toast, Update }

/**
 * Who holds the bottom dock: a toast wins; the app-update pill yields to it, and hides while
 * the screen itself already offers an update button.
 */
object BottomDockState {
    var toastVisible by mutableStateOf(false)

    // Refcounted by key: the same offer can be tracked by two composed screens at once
    // (e.g. a paused banner under its status sheet), and one of them leaving must not
    // unregister the other's offer and let the pill reappear over it.
    private val updateOfferKeys = mutableStateMapOf<String, Int>()

    val screenOffersUpdate: Boolean get() = updateOfferKeys.isNotEmpty()

    fun registerUpdateOffer(key: String) {
        updateOfferKeys[key] = (updateOfferKeys[key] ?: 0) + 1
    }

    fun unregisterUpdateOffer(key: String) {
        val count = updateOfferKeys[key] ?: return
        if (count <= 1) updateOfferKeys.remove(key) else updateOfferKeys[key] = count - 1
    }

    /** How many lower tiers are queued behind [tier], for a "+n" hint on it. */
    fun waitingBehind(tier: DockTier, hasUpdatePill: Boolean): Int = when (tier) {
        DockTier.Toast -> if (hasUpdatePill && !screenOffersUpdate) 1 else 0
        DockTier.Update -> 0
    }
}

/**
 * Marks that this screen shows its own Update button while [active], so the dock pill steps aside.
 * Only while the screen is the visible one: warm neighbour tabs and pages covered by a pushed
 * screen stay composed, and their off-screen Update button must not suppress the pill on the
 * screen the student is actually looking at. Sheets sit outside the shell's page locals, where
 * [LocalPageVisible] defaults to visible, as they should.
 */
@Composable
fun TrackScreenUpdateOffer(key: String, active: Boolean) {
    val offering = active && LocalPageVisible.current
    DisposableEffect(key, offering) {
        if (offering) BottomDockState.registerUpdateOffer(key)
        // Only unregister what this instance registered: an inactive tracker disposing
        // must not steal a same-key active tracker's registration.
        onDispose { if (offering) BottomDockState.unregisterUpdateOffer(key) }
    }
}
