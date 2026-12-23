package mitaoemate.features.write

import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.PenLine
import mitaoemate.ui.Feature

/**
 * Hub entry for ERP write actions, bound to one account's
 * discovered ERP menu ([menuPaths]: full verbatim menu paths, see
 * [visibleWriteActions]). The shell feeds the discovered menu in
 * through here; an action absent from that menu is hidden, never
 * an assumed form, and `null` (menu not discovered yet — demo,
 * signed out, still loading) lists nothing.
 *
 * Every listed row stays disabled: real submit is off until
 * Kunal's order, whatever the capture state (OD form captured,
 * Feedback half-captured, Grievance blank-bodied —
 * docs/WRITE-FORM-CAPTURE-22DEC.md). Payment actions are absent
 * entirely; payment never happens in the app.
 */
fun writeHubFeature(menuPaths: Collection<String>?): Feature = Feature(
    id = "write",
    label = WRITE_HUB_TITLE,
    icon = Lucide.PenLine,
) { WriteHubScreen(menuPaths) }

/**
 * The hub with no discovered menu yet: lists nothing rather than
 * assume an account's menu. The shell replaces this with
 * [writeHubFeature] once it feeds the discovered menu paths in.
 */
val writeFeature: Feature = writeHubFeature(menuPaths = null)
