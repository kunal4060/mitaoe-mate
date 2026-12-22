package mitaoemate.features.erp

import com.composables.icons.lucide.Globe
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val erpFeature = Feature("erp", "ERP", Lucide.Globe, fullScreen = true) { ErpScreen() }
