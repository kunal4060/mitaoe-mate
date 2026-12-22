package mitaoemate

import com.composables.icons.lucide.LayoutGrid
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Settings
import com.composables.icons.lucide.SquareActivity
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
import mitaoemate.features.write.writeFeature
import mitaoemate.ui.DEVELOPER
import mitaoemate.ui.Feature
import mitaoemate.ui.INBOX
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
    "Tools" to listOf(docsFeature, profileFeature, writeFeature),
)

// features/pyq is registered in project.yaml only: it is a deep-link seam
// with no screen/Feature yet (and linking permission unconfirmed), so it
// deliberately has no route or group here until a screen exists.

// vtopFeature (in-app ERP browser) is deliberately in NO group: it must not
// appear in More or in tabChoices (fullScreen already excludes it there)
// until real ERP login lands. It stays registered so its route resolves
// through the available() gate below (hidden for the demo account) instead
// of falling through to an ungated screen.
val features: List<Feature> = featureGroups.flatMap { it.second } + wrappedFeature + vtopFeature

/** Developer-only built-ins: internal navigation only, never a tab or an external open (below). */
val developerBuiltIns: List<Feature> = listOf(
    Feature(INSPECTOR, "Inspector", Lucide.SquareActivity) {},
)

val builtIns: List<Feature> = listOf(
    Feature(MORE, "More", Lucide.LayoutGrid) {},
    Feature(SETTINGS, "Settings", Lucide.Settings) {},
) + developerBuiltIns

/**
 * Every developer screen's id, registered feature or not ([DEVELOPER] is routed by the shell
 * directly). Inspector itself renders only behind DeveloperGate (debuggable builds), but that
 * gate does not stop another app foregrounding a debuggable build onto the log screen, so
 * these ids are also refused at the external-open boundary.
 */
val developerFeatureIds: Set<String> = developerBuiltIns.mapTo(mutableSetOf()) { it.id } + DEVELOPER

/** Needs a real ERP session: hidden for the demo account. */
val notInDemo = setOf(vtopFeature.id)

/**
 * Fail closed in this demo-only build: no legitimate non-demo session exists here (App
 * blocks one at the shell), so a [notInDemo] feature is unavailable whatever the account
 * slice momentarily says. Judging by standing alone let it open during sign-in/out
 * transitions — account already signed out, or naming DEMO2026 before its standing flips
 * to Demo — when `demo` reads false. Revisit with [externallyOpenable] when ERP login lands.
 *
 * Declared above [tabChoices], which filters by it: top-level initialisers run in file
 * order, so calling this from an earlier initialiser would read [notInDemo] before it
 * exists.
 */
fun available(f: Feature): Boolean = f.id !in notInDemo

// Unavailable features are not tab choices either: today the only one (the ERP browser)
// is also full-screen, but a future notInDemo screen must not become pinnable by being
// registered alone.
val tabChoices: List<Feature> = features.filter { !it.fullScreen && available(it) } + builtIns.filter { it.id !in developerFeatureIds }

fun featureById(id: String): Feature? = (features + builtIns).firstOrNull { it.id == id }

/**
 * The exact screens a legitimate outside sender names today: the launcher shortcuts
 * (timetable/attendance/exams), the three widgets (the same three), the change
 * notifications (inbox, plus pageOf's attendance/marks/timetable/exams/grades/coursepage/
 * calendar), the live-update notifications (timetable/exams) and the shared-file Docs
 * landing (docs, conditional on where the student still is). Nothing else sends the
 * "open" extra, so nothing else is allowlisted: the previous rule — every registered
 * non-developer, non-full-screen feature — also let any other app foreground Fees,
 * Profile, Admit card, Notices, OD, More and Settings, clearing the student's nav stack
 * whenever the named screen was one of their tabs. A new sender adds its id here, with
 * its test; it does not inherit the whole registry.
 */
private val externallyOpenableIds = setOf(
    INBOX, "timetable", "attendance", "exams", "marks", "grades", "coursepage", "calendar", "docs",
)

/**
 * The allowlist for a screen opened from outside the app (the exported MainActivity's "open"
 * extra: launcher shortcuts, widgets and notifications, but equally any other app's explicit
 * intent, which cannot be told apart from our own PendingIntents). Only
 * [externallyOpenableIds] may be opened that way; developer screens such as the Inspector
 * are reached by internal navigation in a debuggable build, never from outside. The
 * developer/[notInDemo]/full-screen refusals stay as a second gate, so an id added to the
 * set above still cannot open the hidden in-app ERP browser ([vtopFeature], in no group and
 * in [notInDemo] until real ERP login lands) or Wrapped if either is ever listed there by
 * mistake; revisit when ERP login makes the browser a listed feature.
 */
fun externallyOpenable(id: String): Boolean {
    if (id !in externallyOpenableIds) return false
    if (id in developerFeatureIds || id in notInDemo) return false
    if (id == INBOX) return true
    val feature = featureById(id) ?: return false
    return !feature.fullScreen
}
