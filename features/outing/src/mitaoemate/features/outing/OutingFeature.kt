package mitaoemate.features.outing

import com.composables.icons.lucide.DoorOpen
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val outingFeature = Feature("outing", "Outing", Lucide.DoorOpen, detail = { item -> PassScreen(item) }) { OutingScreen() }
