package mitaoemate.features.placement

import com.composables.icons.lucide.Award
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Placement drives, read-only: the ERP's Placement Scheduled list as
 * printed, with no apply action in the app. Data comes through
 * PlacementPage: the bridge record for a real account, the labelled
 * demo bundle only on the demo account.
 */
val placementFeature = Feature(
    id = "placement",
    label = "Placement",
    icon = Lucide.Award,
) { PlacementPage() }
