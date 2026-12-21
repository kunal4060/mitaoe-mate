package mitaoemate.features.od

import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val odFeature = Feature(
    id = "od",
    label = "OD",
    icon = Lucide.CalendarCheck,
    detail = { item -> OdDetailScreen(item) },
) { OdScreen() }
