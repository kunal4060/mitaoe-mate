package mitaoemate

import com.composables.icons.lucide.LayoutGrid
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.Settings
import com.composables.icons.lucide.SquareActivity
import mitaoemate.features.admitcard.admitCardFeature
import mitaoemate.features.assignments.assignmentsFeature
import mitaoemate.features.attendance.attendanceFeature
import mitaoemate.features.calendar.calendarFeature
import mitaoemate.features.courseregistered.courseRegisteredFeature
import mitaoemate.features.dashboard.dashboardFeature
import mitaoemate.features.docs.docsFeature
import mitaoemate.features.examregistration.examRegistrationFeature
import mitaoemate.features.exams.examsFeature
import mitaoemate.features.feedback.feedbackFeature
import mitaoemate.features.fees.feesFeature
import mitaoemate.features.grades.gradesFeature
import mitaoemate.features.grievance.grievanceFeature
import mitaoemate.features.marks.marksFeature
import mitaoemate.features.mentor.mentorFeature
import mitaoemate.features.notices.noticesFeature
import mitaoemate.features.od.odFeature
import mitaoemate.features.placement.placementFeature
import mitaoemate.features.profile.profileFeature
import mitaoemate.features.studentdetail.studentDetailFeature
import mitaoemate.features.timetable.timetableFeature
import mitaoemate.features.erp.erpFeature
import mitaoemate.features.wrapped.wrappedFeature
import mitaoemate.features.write.writeFeature
import mitaoemate.data.AppStore
import mitaoemate.data.demo
import mitaoemate.data.username
import mitaoemate.ui.DEVELOPER
import mitaoemate.ui.Feature
import mitaoemate.ui.INBOX
import mitaoemate.ui.INSPECTOR
import mitaoemate.ui.MORE
import mitaoemate.ui.SETTINGS

/**
 * The MITAOE feature registry: every screen the ERP data can honestly fill, grouped the way
 * More lists them. A feature's id is its route, its settings key and its log src (`ui.<id>`).
 * Wrapped is opened only by its route (More's card), so it is in no group.
 * Dashboard leads Classes: its widgets (today's TT, attendance, assignments)
 * are the class-day summary, and like every grouped tile it is pinnable and
 * available to demo and real accounts alike (it is not in [notInDemo]; the
 * screen itself labels demo data). There is no mess-menu feature: the
 * MasterSoft ERP has no such module for students.
 */
val featureGroups: List<Pair<String, List<Feature>>> = listOf(
    "Classes" to listOf(dashboardFeature, timetableFeature, attendanceFeature, assignmentsFeature, courseRegisteredFeature),
    "Exams and results" to listOf(examsFeature, admitCardFeature, examRegistrationFeature, marksFeature, gradesFeature, odFeature),
    "Campus" to listOf(calendarFeature, noticesFeature, feesFeature, placementFeature),
    // erpFeature (the in-app ERP browser) sits in Tools, but [available] below
    // offers it to a real signed-in account only: More filters this group by
    // available(), so the demo account never sees the tile. It is full-screen,
    // so tabChoices excludes it and it can never be pinned as a tab.
    "Tools" to listOf(docsFeature, profileFeature, writeFeature, erpFeature),
    "Support" to listOf(mentorFeature, grievanceFeature, feedbackFeature, studentDetailFeature),
)

// features/pyq is registered in project.yaml only: it is a deep-link seam
// with no screen/Feature yet (and linking permission unconfirmed), so it
// deliberately has no route or group here until a screen exists.

// erpFeature is registered through its Tools group above, so its route
// resolves through the available() gate below instead of falling through to
// an ungated screen. Opening it was reviewed on its own (W8): the session is
// the one Rust confirmed for the real account (web_session refuses demo and
// never replays a credential), and ErpPaymentGuard refuses every payment
// route — menu/search/recents by title and route, in-page clicks, submits
// and fetch/XHR by the injected scripts, navigations, POSTs, redirects,
// downloads and external hand-offs natively on both platforms — so a real
// account may open it and the demo account may not. It still cannot be
// opened from outside the app (see externallyOpenable).
// Dashboard registers through its Classes group above; only Wrapped is
// appended here, route-only behind More's card.
val features: List<Feature> = featureGroups.flatMap { it.second } + wrappedFeature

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
val notInDemo = setOf(erpFeature.id)

/**
 * [notInDemo] features (today only the ERP browser) are available to a real
 * signed-in account and to nobody else, judged by identity as well as
 * standing: during sign-in/out transitions one slice can name DEMO2026 (or
 * nobody) while the other already names the real student, and judging the
 * account slice alone hid the browser from that student (or, judged by
 * standing alone, opened it for the demo). Guarded multi-identity, trimmed:
 * a real identity named in either slice — [username] from the account,
 * [localUser] from the shell's LocalUser — wins over a DEMO2026 in the
 * other, and a padded DEMO2026 is still the demo account. The Demo standing
 * still vetoes: a demo preview (real username, Demo standing) is still
 * demo, so the browser stays hidden there even though a real identity is
 * named. Nobody named in either slice is signed out, never available. This
 * is the tile/route gate only — Rust's web_session refuses demo again
 * before any session is handed to the WebView, and the payment guard
 * refuses payment routes for real accounts too.
 */
internal fun notInDemoAvailable(username: String?, standingDemo: Boolean, localUser: String? = null): Boolean {
    if (standingDemo) return false
    return listOf(username, localUser)
        .mapNotNull { it?.trim()?.takeIf { name -> name.isNotEmpty() } }
        .any { !it.equals("DEMO2026", ignoreCase = true) }
}

/**
 * [notInDemoAvailable] against the live account, with the caller's
 * LocalUser slice where it has one (More's rows, the shell's route gate,
 * the nav tabs): composable callers pass `LocalUser.current`, so a
 * transition the account slice has not caught up with is still judged by
 * both identities. Non-composable callers (the [tabChoices] initialiser
 * below, the `navTabs` getter) have no LocalUser and judge the account
 * slice alone, as before.
 *
 * Declared above [tabChoices], which filters by it: top-level initialisers run in file
 * order, so calling this from an earlier initialiser would read [notInDemo] before it
 * exists. That first filter runs before any account is known, so it can only
 * ever exclude a [notInDemo] feature from tabChoices (the ERP browser is
 * full-screen and excluded there anyway); More and the shell's route gate
 * re-judge availability against the live account on every composition.
 */
fun available(f: Feature, localUser: String? = null): Boolean {
    if (f.id !in notInDemo) return true
    val account = AppStore.view.account
    return notInDemoAvailable(account.username, account.demo, localUser)
}

// Tab choices come from the groups, not the whole registry: Wrapped is
// registered in [features] for its route only (More's card, in no group),
// so it must not become pinnable by registration alone. Dashboard, grouped
// in Classes, is pinnable like the other grouped tiles. Unavailable
// features are not tab choices either: today the only one (the ERP
// browser) is also full-screen,
// but a future notInDemo screen must not become pinnable by being grouped alone.
val tabChoices: List<Feature> = featureGroups.flatMap { it.second }.filter { !it.fullScreen && available(it) } + builtIns.filter { it.id !in developerFeatureIds }

fun featureById(id: String): Feature? = (features + builtIns).firstOrNull { it.id == id }

/**
 * The exact screens a legitimate outside sender names today: the launcher shortcuts
 * (timetable/attendance/exams), the three widgets (the same three), the change
 * notifications (inbox, plus pageOf's attendance/notices),
 * the live-update notifications (timetable/exams) and the shared-file Docs
 * landing (docs, conditional on where the student still is). Nothing else sends the
 * "open" extra, so nothing else is allowlisted: the previous rule — every registered
 * non-developer, non-full-screen feature — also let any other app foreground Fees,
 * Profile, Admit card, OD, More and Settings, clearing the student's nav stack
 * whenever the named screen was one of their tabs. A new sender adds its id here, with
 * its test; it does not inherit the whole registry.
 */
private val externallyOpenableIds = setOf(
    INBOX, "timetable", "attendance", "exams", "notices", "docs",
)

/**
 * The allowlist for a screen opened from outside the app (the exported MainActivity's "open"
 * extra: launcher shortcuts, widgets and notifications, but equally any other app's explicit
 * intent, which cannot be told apart from our own PendingIntents). Only
 * [externallyOpenableIds] may be opened that way; developer screens such as the Inspector
 * are reached by internal navigation in a debuggable build, never from outside. The
 * developer/[notInDemo]/full-screen refusals stay as a second gate, so an id added to the
 * set above still cannot open the in-app ERP browser ([erpFeature]: listed in Tools for a
 * real account, but internal navigation only — no outside sender may foreground a
 * signed-in ERP session) or Wrapped if either is ever listed there by mistake.
 */
fun externallyOpenable(id: String): Boolean {
    if (id !in externallyOpenableIds) return false
    if (id in developerFeatureIds || id in notInDemo) return false
    if (id == INBOX) return true
    val feature = featureById(id) ?: return false
    return !feature.fullScreen
}
