package mitaoemate.features.calendar

import com.composables.icons.lucide.CalendarDays
import com.composables.icons.lucide.Lucide
import mitaoemate.ui.Feature

val calendarFeature = Feature("calendar", "Calendar", Lucide.CalendarDays) { CalendarScreen() }
