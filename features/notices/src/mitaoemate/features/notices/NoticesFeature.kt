package mitaoemate.features.notices

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Megaphone
import mitaoemate.ui.Feature

val noticesFeature = Feature(
    id = "notices",
    label = "Notices",
    icon = Lucide.Megaphone,
    detail = { item -> NoticeDetailScreen(item) },
) { NoticesScreen() }
