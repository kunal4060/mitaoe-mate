package mitaoemate.features.fees

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Wallet
import mitaoemate.ui.Feature

/**
 * Fees are read-only display + due-date reminders (Kunal, 21 Dec 2026; docs/SCREENS.md #18).
 * There is no pay button, pay link or payment WebView here or anywhere in the app; the ERP
 * Online Payment pages are out of scope and are never navigated to.
 */
val feesFeature = Feature("fees", "Fees", Lucide.Wallet) { FeesScreen() }
