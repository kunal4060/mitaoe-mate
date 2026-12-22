package mitaoemate.features.write

import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import com.composables.icons.lucide.ArrowLeftRight
import com.composables.icons.lucide.Award
import com.composables.icons.lucide.BedDouble
import com.composables.icons.lucide.BookOpen
import com.composables.icons.lucide.CalendarCheck
import com.composables.icons.lucide.ClipboardList
import com.composables.icons.lucide.FileText
import com.composables.icons.lucide.Flag
import com.composables.icons.lucide.GraduationCap
import com.composables.icons.lucide.Info
import com.composables.icons.lucide.ListTodo
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.MessageCircle
import com.composables.icons.lucide.Paperclip
import com.composables.icons.lucide.PencilLine
import mitaoemate.ui.AppTheme
import mitaoemate.ui.Callout
import mitaoemate.ui.GroupItem
import mitaoemate.ui.ListGroup
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.StatusChip

/**
 * Write-action hub: the ERP submit actions this account's menu
 * actually carries, listed honestly while none can be used yet.
 *
 * Menu-visibility gating ([visibleWriteActions]): [menuPaths] is
 * the account's discovered ERP menu as full verbatim paths; an
 * action absent from it is hidden, never an assumed form, and
 * `null` (menu not discovered yet) lists nothing. Each listed row
 * is disabled with its capture state — captured, half-captured,
 * blank-bodied or capture-pending (docs/
 * WRITE-FORM-CAPTURE-22DEC.md) — so the app neither opens a
 * guessed form nor offers a submit that cannot work. Payment
 * actions are not listed at all (see [writeActionCatalog]):
 * payment never happens in the app. When an action's Rust/FFI
 * wiring lands, its row binds to that action's seam and the
 * shared confirmation-summary pattern; until then this screen
 * has no tap target, no form and no submit path.
 */
@Composable
fun WriteHubScreen(
    menuPaths: Collection<String>? = null,
    catalog: List<WriteAction> = writeActionCatalog,
) {
    val visible = visibleWriteActions(menuPaths, catalog)
    val tones = AppTheme.tones
    LazyColumn(
        Modifier.fillMaxSize().testTag("write.hub_list"),
        contentPadding = PaddingValues(
            bottom = LocalContentPadding.current.calculateBottomPadding() + Space.lg,
        ),
    ) {
        item("write.hub_intro") {
            Callout(
                icon = Lucide.Info,
                tone = tones.warning,
                text = "$WRITE_HUB_INTRO $WRITE_HUB_PAYMENT_NOTE",
                modifier = Modifier
                    .padding(horizontal = 16.dp, vertical = 8.dp)
                    .testTag("write.hub_intro"),
                title = "Form capture pending",
            )
        }
        if (visible.isEmpty()) {
            item("write.hub_menu_empty") {
                Callout(
                    icon = Lucide.Info,
                    tone = tones.warning,
                    text = WRITE_HUB_MENU_EMPTY_NOTE,
                    modifier = Modifier
                        .padding(horizontal = 16.dp, vertical = 8.dp)
                        .testTag("write.hub_menu_empty"),
                    title = WRITE_HUB_MENU_EMPTY_TITLE,
                )
            }
        }
        writeActionsByGroup(visible).forEach { (group, actions) ->
            item("write.group.${group.name}") {
                ListGroup(group.title) {
                    actions.forEach { action ->
                        GroupItem(
                            title = action.title,
                            tag = "write.action.${action.id}",
                            icon = writeActionIcon(action.id),
                            supporting = action.stateNote,
                            // Capture state pending/wiring pending:
                            // no open, no submit, demo or real alike.
                            enabled = action.canOpen,
                            onClick = null,
                            trailing = {
                                StatusChip(action.stateLabel, tones.warning)
                            },
                        )
                    }
                }
            }
        }
    }
}

/** Row icon per catalog id; unknown ids get the neutral document icon. */
private fun writeActionIcon(id: String): ImageVector = when (id) {
    "od-apply" -> Lucide.CalendarCheck
    "hostel-leave-apply" -> Lucide.BedDouble
    "feedback-submission", "student-course-feedback" -> Lucide.MessageCircle
    "grievance" -> Lucide.Flag
    "bonafide" -> Lucide.Award
    "document-upload" -> Lucide.FileText
    "assignment-upload" -> Lucide.Paperclip
    "scholarship-apply" -> Lucide.GraduationCap
    "scholarship-registration" -> Lucide.ClipboardList
    "branch-change" -> Lucide.ArrowLeftRight
    "elective-registration" -> Lucide.BookOpen
    "course-registration" -> Lucide.ListTodo
    "improvement-exam-registration" -> Lucide.PencilLine
    else -> Lucide.FileText
}
