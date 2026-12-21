package mitaoemate

import com.composables.icons.lucide.LayoutGrid
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Settings
import com.composables.icons.lucide.SquareActivity
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.features.admitcard.admitCardFeature
import mitaoemate.features.attendance.attendanceFeature
import mitaoemate.features.calendar.calendarFeature
import mitaoemate.features.coursepage.coursePageFeature
import mitaoemate.features.docs.docsFeature
import mitaoemate.features.exams.examsFeature
import mitaoemate.features.fees.feesFeature
import mitaoemate.features.grades.gradesFeature
import mitaoemate.features.marks.marksFeature
import mitaoemate.features.notices.noticesFeature
import mitaoemate.features.od.odFeature
import mitaoemate.features.profile.profileFeature
import mitaoemate.features.timetable.timetableFeature
import mitaoemate.features.vtop.vtopFeature
import mitaoemate.features.wrapped.wrappedFeature
import mitaoemate.ui.Feature
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.MORE
import mitaoemate.ui.SETTINGS

/**
 * The MITAOE feature registry: every screen the ERP data can honestly fill, grouped the way
 * More lists them. A feature's id is its route, its settings key and its log src (`ui.<id>`).
 * Wrapped is opened only by its route (More's card), so it is in no group. There is no outing,
 * biometric-punch or mess-menu feature: the MasterSoft ERP has no such module for students.
 */
val featureGroups: List<Pair<String, List<Feature>>> = listOf(
    "Classes" to listOf(timetableFeature, attendanceFeature, coursePageFeature),
    "Exams and results" to listOf(examsFeature, admitCardFeature, marksFeature, gradesFeature, odFeature),
    "Campus" to listOf(calendarFeature, noticesFeature, feesFeature),
    "Tools" to listOf(docsFeature, profileFeature),
)

// vtopFeature (in-app ERP browser) is deliberately in NO group: it must not
// appear in More or in tabChoices (fullScreen already excludes it there)
// until real ERP login lands. It stays registered so its route resolves
// through the available() gate below (hidden for the demo account) instead
// of falling through to an ungated screen.
val features: List<Feature> = featureGroups.flatMap { it.second } + wrappedFeature + vtopFeature

val builtIns: List<Feature> = listOf(
    Feature(MORE, "More", Lucide.LayoutGrid) {},
    Feature(SETTINGS, "Settings", Lucide.Settings) {},
    Feature(INSPECTOR, "Inspector", Lucide.SquareActivity) {},
)

val tabChoices: List<Feature> = features.filterNot { it.fullScreen } + builtIns.filter { it.id != INSPECTOR }

/** Needs a real ERP session: hidden for the demo account ([AppStore.view.account.demo]). */
val notInDemo = setOf(vtopFeature.id)

fun available(f: Feature): Boolean = !(AppStore.view.account.demo && f.id in notInDemo)

fun featureById(id: String): Feature? = (features + builtIns).firstOrNull { it.id == id }
