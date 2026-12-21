package mitaoemate

import com.composables.icons.lucide.LayoutGrid
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Settings
import com.composables.icons.lucide.SquareActivity
import com.composables.icons.lucide.Utensils
import mitaoemate.features.admitcard.admitCardFeature
import mitaoemate.features.attendance.attendanceFeature
import mitaoemate.features.biometric.biometricFeature
import mitaoemate.features.calendar.calendarFeature
import mitaoemate.features.coursepage.coursePageFeature
import mitaoemate.features.docs.docsFeature
import mitaoemate.features.docs.messFeature
import mitaoemate.features.exams.examsFeature
import mitaoemate.features.fees.feesFeature
import mitaoemate.features.grades.gradesFeature
import mitaoemate.features.marks.marksFeature
import mitaoemate.features.notices.noticesFeature
import mitaoemate.features.od.odFeature
import mitaoemate.features.outing.outingFeature
import mitaoemate.features.profile.profileFeature
import mitaoemate.features.timetable.timetableFeature
import mitaoemate.features.vtop.vtopFeature
import mitaoemate.features.wrapped.wrappedFeature
import mitaoemate.ui.Feature
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.MORE
import mitaoemate.ui.SETTINGS

val featureGroups: List<Pair<String, List<Feature>>> = listOf(
    "Classes" to listOf(timetableFeature, attendanceFeature, coursePageFeature),
    "Exams and results" to listOf(examsFeature, admitCardFeature, marksFeature, gradesFeature, odFeature),
    "Campus" to listOf(calendarFeature, noticesFeature, feesFeature, outingFeature, biometricFeature, messFeature),
    "Tools" to listOf(docsFeature, profileFeature, vtopFeature),
)

/**
 * Every feature, in the order More and Settings list them. The one place a feature is listed:
 * its id is its route, its settings key and its log src (`ui.<id>`). Wrapped is opened only by
 * its route (More's card), so it is in no group.
 */
val features: List<Feature> = featureGroups.flatMap { it.second } + wrappedFeature

val builtIns: List<Feature> = listOf(
    Feature(MORE, "More", Lucide.LayoutGrid) {},
    Feature(SETTINGS, "Settings", Lucide.Settings) {},
    Feature(INSPECTOR, "Inspector", Lucide.SquareActivity) {},
)

val tabChoices: List<Feature> = features.filterNot { it.fullScreen } +
    Feature(MessOrExams.ID, "Mess or exams", Lucide.Utensils) {} + builtIns.filter { it.id != INSPECTOR }

/** Need a real ERP session or the server: hidden for the demo account ([AppStore.view.account.demo]). */
val notInDemo = setOf(vtopFeature.id)

fun available(f: Feature): Boolean = !(AppStore.view.account.demo && f.id in notInDemo)

fun featureById(id: String): Feature? = if (id == MessOrExams.ID) MessOrExams.feature else (features + builtIns).firstOrNull { it.id == id }
