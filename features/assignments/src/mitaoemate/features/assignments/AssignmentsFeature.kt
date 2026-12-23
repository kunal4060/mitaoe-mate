package mitaoemate.features.assignments

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.ClipboardList
import mitaoemate.ui.Feature

/**
 * Assignments (docs/SCREENS.md #23, Classes group): the dashboard
 * Assignments **count** only — recon verified the count widget
 * (real dashboard prints `Assignments 0`, 22 Dec 2026) and nothing
 * behind it, so there is no assignment list, subject, due date or
 * submission state here until a detail page is recon-verified.
 * Assignment Upload is a separate write surface
 * ([AssignmentUploadFlow] in this module, hub entry in
 * features/write); this screen never submits. Data comes through
 * AssignmentsPage: the bridge record for a real account, the
 * labelled demo bundle only on the demo account. Registered by
 * the shell in the "Classes" group (`shell/.../Features.kt`).
 */
val assignmentsFeature = Feature("assignments", "Assignments", Lucide.ClipboardList) { AssignmentsPage() }
