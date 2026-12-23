package mitaoemate.features.mentor

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import com.composables.icons.lucide.Lucide
import com.composables.icons.lucide.User
import mitaoemate.observability.StateRegistry
import mitaoemate.ui.EmptyView
import mitaoemate.ui.LocalContentPadding
import mitaoemate.ui.Space
import mitaoemate.ui.UpdatedFooter

/**
 * Mentor, the bridge record rendered as printed ([MentorRecord]):
 * the mentor's name when the ERP plainly labels one, then each
 * Mentor-Mentee section as a titled block of label/value rows in
 * printed order, on the Profile screen's section pattern
 * (`ProfileScreen.kt`). [data] comes from MentorPage: the bridge
 * record over the page watch for a real account, the labelled demo
 * bundle only on the explicit demo account. Absent stays absent: an
 * unprinted name draws no hero, blank sections and blank fields
 * draw no row, and a section with a printed title but no printed
 * fields still shows its title with an honest no-fields row rather
 * than vanishing.
 *
 * Read-only: no messaging, cabin-hours, contact, share or export
 * action is offered — nothing here assumes the ERP prints any of
 * those — and nothing but presence and counts is reported to the
 * state registry, never a name, title, label or value.
 */
@Composable
internal fun MentorScreen(data: MentorRecord, isDemo: Boolean) {
    // Presence and counts only: never the mentor's name or a value.
    LaunchedEffect(data) {
        StateRegistry.report(
            "ui.mentor",
            mapOf(
                "mentor_name" to !data.mentorName.isNullOrBlank(),
                "sections" to data.sections.size,
                "fields" to data.sections.sumOf { it.fields.size },
            ),
        )
    }
    val mentorName = data.mentorName?.takeIf { it.isNotBlank() }
    val sections = data.sections.filter { section ->
        section.title.isNotBlank() ||
            section.fields.any { it.label.isNotBlank() || it.value.isNotBlank() }
    }
    Column(Modifier.fillMaxSize()) {
        if (isDemo) {
            DemoDataLabel(
                Modifier.padding(start = Space.sm, end = Space.sm, top = Space.xs, bottom = Space.xs),
            )
        }
        if (mentorName == null && sections.isEmpty()) {
            EmptyView(
                Lucide.User,
                "No mentor yet",
                Modifier.testTag("mentor.empty"),
                message = if (isDemo) {
                    "This is the demo account — a fictional mentor would appear here."
                } else {
                    "Your mentor from ERP will appear here once one is assigned."
                },
            )
            return@Column
        }
        LazyColumn(
            Modifier.fillMaxSize().testTag("mentor.list"),
            contentPadding = PaddingValues(
                start = Space.sm,
                end = Space.sm,
                top = Space.xs,
                bottom = LocalContentPadding.current.calculateBottomPadding() + Space.xl,
            ),
        ) {
            if (mentorName != null) {
                item("mentor.name") {
                    Segmented(Modifier.testTag("mentor.name")) {
                        Segment {
                            Text(
                                "Mentor",
                                style = MaterialTheme.typography.labelMedium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            Text(mentorName, style = MaterialTheme.typography.titleMediumEmphasized)
                        }
                    }
                }
            }
            sections.forEachIndexed { index, section ->
                // Index included: two blocks can share a printed
                // title, and duplicate keys would make them clash.
                item("section.$index") {
                    if (section.title.isNotBlank()) {
                        SectionTitle(section.title)
                    }
                    val fields = section.fields.filter {
                        it.label.isNotBlank() || it.value.isNotBlank()
                    }
                    Segmented {
                        if (fields.isEmpty()) {
                            Segment {
                                Text(
                                    "No fields printed in ERP",
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        fields.forEach { field ->
                            Segment {
                                if (field.label.isNotBlank()) {
                                    Text(
                                        field.label,
                                        style = MaterialTheme.typography.labelMedium,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                                if (field.value.isNotBlank()) {
                                    Text(field.value, style = MaterialTheme.typography.bodyMedium)
                                }
                            }
                        }
                    }
                }
            }
            item("updated") { UpdatedFooter() }
        }
    }
}
