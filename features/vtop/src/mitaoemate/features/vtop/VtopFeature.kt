package mitaoemate.features.vtop

import com.composables.icons.lucide.Globe
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val vtopFeature = Feature("vtop", "ERP", Lucide.Globe, fullScreen = true) { VtopScreen() }
