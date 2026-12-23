package mitaoemate.features.grievance

import com.composables.icons.lucide.Flag
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Grievance history, read-only: the ERP's Grievance Redressal
 * history as printed, through GrievancePage — the bridge record
 * for a real account, the labelled demo bundle only on the demo
 * account. Filing a grievance is a write action and deliberately
 * has no path, button or form here.
 */
val grievanceFeature = Feature(id = "grievance", label = "Grievance", icon = Lucide.Flag) {
    GrievancePage()
}
