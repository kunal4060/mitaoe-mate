package mitaoemate.features.admitcard

import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Admit card. docs/SCREENS.md places this as a detail inside Exams; it ships as its own
 * More tile so it can be opened without the Exams data layer, and the screen folds into
 * `examsFeature.detail` unchanged once that lands. Data comes through AdmitCardPage:
 * the bridge record for a real account, the labelled demo bundle only on the demo
 * account.
 */
val admitCardFeature = Feature("admit-card", "Admit card", Lucide.IdCard) { AdmitCardPage() }
