package mitaoemate.features.write

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PenLine
import mitaoemate.ui.Feature

/**
 * Hub entry for ERP write actions. Actions inside are
 * menu-gated and disabled in their capture state (see
 * [writeActionCatalog] / [visibleWriteActions]); payment actions
 * are absent entirely. Shell/project wiring (including feeding
 * the discovered menu paths in) is a separate step — until then
 * the hub lists nothing rather than assume an account's menu.
 */
val writeFeature = Feature(
    id = "write",
    label = WRITE_HUB_TITLE,
    icon = Lucide.PenLine,
) { WriteHubScreen() }
