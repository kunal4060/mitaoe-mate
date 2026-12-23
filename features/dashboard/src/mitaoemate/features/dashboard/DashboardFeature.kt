package mitaoemate.features.dashboard

import com.composables.icons.lucide.House
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * Dashboard. docs/SCREENS.md plans the dashboard as a strip at the top
 * of More (Institute Details line, attendance overall %, assignments
 * count, latest announcement/notification), not as a tile; this
 * feature and its screen exist anyway so the whole `ErpDashboard`
 * record has one read-only surface, and shell registration (route-only
 * behind the strip vs a tile) is decided there, not here. Data comes
 * through DashboardPage: the bridge record for a real account, the
 * labelled demo bundle only on the demo account.
 */
val dashboardFeature = Feature("dashboard", "Dashboard", Lucide.House) { DashboardPage() }
