package mitaoemate.features.od

import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

/**
 * OD records + detail. Data comes through OdPage/OdDetailPage: the
 * bridge record for a real account, the labelled demo bundle only on
 * the demo account. Applying stays disabled (OD_APPLY_ENABLED).
 */
val odFeature = Feature(
    id = "od",
    label = "OD",
    icon = Lucide.CalendarCheck,
    detail = { item -> OdDetailPage(item) },
) { OdPage() }
