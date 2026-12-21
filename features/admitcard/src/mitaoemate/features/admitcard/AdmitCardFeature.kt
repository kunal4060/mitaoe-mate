package mitaoemate.features.admitcard

import com.composables.icons.lucide.IdCard
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Admit card. docs/SCREENS.md places this as a detail inside Exams; it ships as its own
 * More tile for the mock review so it can be opened without the Exams data layer, and the
 * screen folds into `examsFeature.detail` unchanged once that lands.
 */
val admitCardFeature = Feature("admit-card", "Admit card", Lucide.IdCard) { AdmitCardScreen() }
