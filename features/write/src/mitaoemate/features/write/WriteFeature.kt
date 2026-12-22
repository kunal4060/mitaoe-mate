package mitaoemate.features.write

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PenLine
import mitaoemate.ui.Feature

/**
 * Hub entry for ERP write actions. Every action inside is
 * form-capture-pending and disabled (see [writeActionCatalog]);
 * payment actions are absent entirely. Shell/project wiring is a
 * separate step — this seam only defines the feature.
 */
val writeFeature = Feature(
    id = "write",
    label = WRITE_HUB_TITLE,
    icon = Lucide.PenLine,
) { WriteHubScreen() }
