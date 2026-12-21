package mitaoemate.features.timetable

import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val timetableFeature = Feature(
    id = "timetable",
    label = "Timetable",
    icon = Lucide.CalendarDays,
    actions = { TimetableViewToggleButton() },
    pdf = ::timetablePdf,
) { TimetableScreen() }
